use super::*;
use serde_json::json;

/// An installation with a program "old" and the folder of an update.
fn installation(name: &str) -> (PathBuf, Updates) {
    let root = std::env::temp_dir().join(format!("xfeeder-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("bin/XFeeder"), "old").unwrap();
    let updates = Updates {
        dir: root.join("data/updates"),
        installed: root.join("bin/XFeeder"),
    };
    (root, updates)
}

fn build(version: &str) -> Build {
    Build {
        version: version.into(),
        commit: "1a2b3c4".into(),
        branch: Some(Branch::Beta),
    }
}

impl Updates {
    /// A program with this text, taken in and switched to.
    fn bring(&self, version: &str, text: &str, waits: &[Role]) -> Program {
        self.create().unwrap();
        let fresh = self.dir.join("fresh");
        std::fs::write(&fresh, text).unwrap();
        let program = self.add(&build(version), &fresh).unwrap();
        self.switch(program.clone(), waits.to_vec()).unwrap();
        program
    }

    fn sha(&self) -> String {
        sha256(&self.installed).unwrap()
    }

    /// What the installed program lets run as a role, by its text.
    fn runs(&self, role: Role) -> String {
        let program = self.next(role, &self.sha());
        let path = program.map_or(self.installed.clone(), |program| self.file(&program));
        std::fs::read_to_string(path).unwrap()
    }
}

const WORKER: Role = Role::Worker;
const DASHBOARD: Role = Role::Dashboard;

#[test]
fn a_new_program_runs_and_then_it_is_installed() {
    let (root, updates) = installation("good");
    assert_eq!(updates.runs(WORKER), "old");
    let new = updates.bring("3.3.0", "new", &[WORKER, DASHBOARD]);
    assert_eq!(new.file, "3.3.0-1a2b3c4/XFeeder");
    assert_eq!(updates.due().unwrap(), new.sha256);
    assert_eq!(
        (updates.runs(WORKER), updates.runs(DASHBOARD)),
        ("new".into(), "new".into())
    );
    // One of them got through; the other one has to as well.
    updates.got_through(WORKER, &new.sha256);
    assert_eq!(std::fs::read(&updates.installed).unwrap(), b"old");
    assert!(updates.is_tried(&new.build) && !updates.is_tried(&build("3.2.0")));
    updates.got_through(DASHBOARD, &new.sha256);
    assert_eq!(std::fs::read(&updates.installed).unwrap(), b"new");
    assert!(!updates.is_tried(&new.build));
    // Nothing is left to hand over, and nothing to begin again for.
    assert_eq!(updates.next(WORKER, &updates.sha()), None);
    assert_eq!(updates.due().unwrap(), new.sha256);
    // The way back is there, and leads to the same place again.
    let old = updates.way_back().expect("a way back");
    assert_eq!(std::fs::read(updates.file(&old)).unwrap(), b"old");
    updates.switch(old.clone(), vec![WORKER]).unwrap();
    assert_eq!(updates.runs(WORKER), "old");
    updates.got_through(WORKER, &old.sha256);
    assert_eq!(std::fs::read(&updates.installed).unwrap(), b"old");
    assert_eq!(updates.way_back(), Some(new));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_program_that_does_not_get_on_is_given_up() {
    let (root, updates) = installation("bad");
    let bad = updates.bring("3.3.0", "bad", &[WORKER]);
    for _ in 0..STARTS {
        assert_eq!(updates.runs(WORKER), "bad");
    }
    assert_eq!(updates.failed(), None);
    assert_eq!(updates.runs(WORKER), "old");
    let failed = updates.failed().expect("it is told");
    assert_eq!((failed.build, failed.role), (bad.build, WORKER));
    assert_eq!(updates.current(), None);
    // The dashboard, which still runs the bad one, has to begin again.
    assert_ne!(updates.due().unwrap(), bad.sha256);
    // A start that somebody ended counts for nothing.
    let good = updates.bring("3.4.0", "good", &[WORKER]);
    assert_eq!(updates.failed(), None);
    for _ in 0..3 * STARTS {
        assert_eq!(updates.runs(WORKER), "good");
        updates.ended(WORKER, &good.sha256);
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// Where the installed program cannot be replaced, each update takes over from
/// the one before it, and a bad one gives way to that one.
#[test]
fn updates_follow_each_other_where_nothing_can_be_installed() {
    use std::os::unix::fs::PermissionsExt as _;
    let (root, updates) = installation("fixed");
    let bin = root.join("bin");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o555)).unwrap();
    let writes = std::fs::write(bin.join("probe"), "").is_ok();
    let first = updates.bring("3.3.0", "first", &[WORKER]);
    assert_eq!(updates.runs(WORKER), "first");
    if !writes {
        // (Root writes everywhere.)
        updates.got_through(WORKER, &first.sha256);
        assert_eq!(std::fs::read(&updates.installed).unwrap(), b"old");
    }
    updates.bring("3.4.0", "second", &[WORKER]);
    for _ in 0..STARTS {
        assert_eq!(updates.runs(WORKER), "second");
    }
    assert_eq!(updates.runs(WORKER), "first");
    // And from there to the installed one, if it has to be.
    for _ in 1..STARTS {
        assert_eq!(updates.runs(WORKER), "first");
    }
    assert_eq!(updates.runs(WORKER), "old");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn who_installs_by_hand_wins() {
    let (root, updates) = installation("hand");
    updates.bring("3.3.0", "new", &[WORKER]);
    assert_eq!(updates.runs(WORKER), "new");
    std::fs::write(&updates.installed, "by hand").unwrap();
    assert_eq!(updates.runs(WORKER), "by hand");
    assert_eq!(updates.due().unwrap(), updates.sha());
    assert_eq!(updates.way_back(), None);
    // The next update starts from there.
    updates.bring("3.5.0", "newer", &[WORKER]);
    assert_eq!(updates.runs(WORKER), "newer");
    let before = updates.way_back().expect("a way back");
    assert_eq!(std::fs::read(updates.file(&before)).unwrap(), b"by hand");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn only_what_nobody_else_could_write_is_run() {
    use std::os::unix::fs::PermissionsExt as _;
    let (root, updates) = installation("trust");
    let program = updates.bring("3.3.0", "new", &[WORKER]);
    assert!(updates.current().is_some());
    let open = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for path in [
        updates.dir.clone(),
        updates.dir.join("current.json"),
        updates.file(&program),
        updates.file(&program).parent().unwrap().to_path_buf(),
    ] {
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        open(&path, mode | 0o002);
        assert_eq!(updates.current(), None, "{}", path.display());
        open(&path, mode);
        assert!(updates.current().is_some());
    }
    // A path that leads out of the folder is none.
    let mut current = updates.current().unwrap();
    current.now.file = "../../bin/XFeeder".into();
    updates.write("current.json", &current).unwrap();
    assert_eq!(updates.current(), None);
    std::fs::write(updates.dir.join("current.json"), "{").unwrap();
    assert_eq!(updates.runs(WORKER), "old");
    std::fs::remove_dir_all(&root).unwrap();
}

/// Asked in a process of its own: this program once more, from a file that it
/// takes away while it runs.
#[test]
fn a_program_without_its_file_finds_itself() {
    const ASKED: &str = "XFEEDER_TEST_WITHOUT_FILE";
    let here = std::env::current_exe().unwrap();
    if std::env::var_os(ASKED).is_some() {
        std::fs::remove_file(&here).unwrap();
        assert!(!std::env::current_exe().unwrap().exists());
        let again = std::process::Command::new(running().unwrap())
            .arg("--list")
            .output();
        assert!(again.unwrap().status.success());
        return;
    }
    let (root, updates) = installation("without-file");
    std::fs::remove_file(&updates.installed).unwrap();
    std::fs::hard_link(&here, &updates.installed)
        .or_else(|_| std::fs::copy(&here, &updates.installed).map(drop))
        .unwrap();
    let asked = std::process::Command::new(&updates.installed)
        .env(ASKED, "1")
        .args([
            "--exact",
            "update::tests::a_program_without_its_file_finds_itself",
        ])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&asked.stdout);
    assert!(said.contains("1 passed"), "{said}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn old_programs_go() {
    let (root, updates) = installation("clean");
    for (version, text) in [("3.3.0", "a"), ("3.4.0", "b"), ("3.5.0", "c")] {
        let program = updates.bring(version, text, &[]);
        updates.got_through(WORKER, &program.sha256);
    }
    std::fs::create_dir_all(updates.dir.join("target")).unwrap();
    let mut left: Vec<String> = std::fs::read_dir(&updates.dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["3.4.0-1a2b3c4", "3.5.0-1a2b3c4", "target"]);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn one_update_at_a_time() {
    let (root, updates) = installation("lock");
    assert!(!updates.busy());
    let lock = updates.lock().unwrap().expect("free");
    assert!(updates.busy() && updates.lock().unwrap().is_none());
    drop(lock);
    assert!(!updates.busy());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn which_starts_hand_over() {
    let part = |args: &str| {
        let args: Vec<String> = args.split_whitespace().map(str::to_string).collect();
        part(&args).map(|(data, role)| (data.to_string_lossy().into_owned(), role))
    };
    let here = std::env::current_dir().unwrap();
    let here = here.to_string_lossy().into_owned();
    assert_eq!(part(""), Some((here.clone(), Some(WORKER))));
    assert_eq!(part("run --once"), Some((here, Some(WORKER))));
    let data = || "/var/lib/xfeeder".to_string();
    assert_eq!(
        part("--config /var/lib/xfeeder/config.json --cache x"),
        Some((data(), Some(WORKER)))
    );
    assert_eq!(
        part("dashboard --data-dir /var/lib/xfeeder"),
        Some((data(), Some(DASHBOARD)))
    );
    // Commands are done by what runs, and say nothing about it.
    for command in [
        "--check-config --config /var/lib/xfeeder/config.json",
        "run --dry-run --config /var/lib/xfeeder/config.json",
        "preview https://a.example/feed --config /var/lib/xfeeder/config.json",
        "rerender --config /var/lib/xfeeder/config.json",
        "update beta --data-dir /var/lib/xfeeder",
    ] {
        assert_eq!(part(command), Some((data(), None)), "{command}");
    }
    for not in ["update back --data-dir /var/lib/xfeeder", "health"] {
        assert_eq!(part(not), None, "{not}");
    }
}

#[test]
fn the_branch_of_the_settings() {
    let chosen = |name: Value| Branch::chosen(&json!({ "Settings": { "UpdateBranch": name } }));
    assert_eq!(chosen(json!("Beta")), Branch::Beta);
    assert_eq!(chosen(json!("beta ")), Branch::Beta);
    assert_eq!(chosen(json!("Main")), Branch::Main);
    assert_eq!(chosen(Value::Null), Branch::Main);
}
