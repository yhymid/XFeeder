//! Makes an update (`update.rs`): fetches the program of a release, or the
//! source of Beta and compiles it, tries the new program out, and lets it
//! take over. A process of its own, `xfeeder update`: the dashboard starts
//! one and reads in `updates/job.json` how far it is.
//!
//! Until the very last step nothing changes for what runs. Each step that
//! fails says which one it was (`Kind`), and the page what can be done.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::process::Command;

use super::news::{self, News};
use super::{Branch, Build, INSTALLED, Program, Role, Updates};

const MB: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// What is there?
    #[default]
    Look,
    Fetch,
    /// Rust's compiler is fetched, when there is none.
    Tools,
    Compile,
    /// The new program is tried out.
    Try,
    Done,
}

/// What went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// GitHub did not answer, or something else than expected.
    Github,
    /// There is no release for this computer, or only one without updates.
    Nothing,
    /// Too little room on the disk.
    Disk,
    Fetch,
    /// What came is not what was announced.
    Damaged,
    /// No compiler for C, which only root can install.
    C,
    /// Rust's compiler could not be fetched.
    Rust,
    Compile,
    /// Too little memory for the compiler.
    Memory,
    /// The new program does not run here.
    Program,
    /// The new program does not take the `config.json` that there is.
    Config,
    /// `updates/` cannot be written.
    Write,
    /// Another update is being made.
    Busy,
    /// Somebody stopped it.
    Stopped,
    /// Updates are off here.
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub kind: Kind,
    pub detail: String,
}

impl Problem {
    fn new(kind: Kind, detail: impl ToString) -> Self {
        Self {
            kind,
            detail: detail.to_string(),
        }
    }
}

/// `updates/job.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub branch: Branch,
    pub build: Build,
    pub step: Step,
    /// Bytes that came or parts that are compiled, and of how many.
    pub done: u64,
    pub of: u64,
    /// When it began, and when it ended (ms).
    pub began: i64,
    pub ended: i64,
    /// The leader of its processes.
    pub pid: u32,
    /// The way back, not an update.
    pub back: bool,
    pub problem: Option<Problem>,
}

impl Updates {
    /// The last update, or the one that is being made (`busy`).
    pub fn job(&self) -> Option<Job> {
        self.read("job.json")
    }

    pub fn forget_job(&self) {
        self.remove("job.json");
    }

    /// Notes that the update ended because somebody wanted it to.
    pub fn was_stopped(&self) {
        if let Some(mut job) = self.job()
            && job.step != Step::Done
            && job.problem.is_none()
        {
            job.problem = Some(Problem::new(Kind::Stopped, ""));
            let _ = self.write("job.json", &job);
        }
    }

    /// Ends an update that is being made.
    pub fn stop(&self) {
        if self.busy()
            && let Some(job) = self.job()
            && job.pid > 1
        {
            unsafe {
                libc::kill(-(job.pid as i32), libc::SIGTERM);
            }
        }
    }
}

/// Writes down how far it is, and says it on the terminal.
struct Teller {
    updates: Updates,
    job: Mutex<(Job, Instant)>,
}

impl Teller {
    fn change(&self, now: bool, how: impl FnOnce(&mut Job)) {
        const AT_MOST: Duration = Duration::from_millis(500);
        let mut job = self.job.lock().expect("lock");
        how(&mut job.0);
        if now || job.1.elapsed() >= AT_MOST {
            job.1 = Instant::now();
            let _ = self.updates.create();
            let text = serde_json::to_vec(&job.0).unwrap_or_default();
            // (Nobody has to wait for the disk for this.)
            let path = self.updates.dir.join("job.json");
            let _ = crate::state::replace(&path, 0o600, false, |file| file.write_all(&text));
        }
    }

    fn step(&self, step: Step, said: &str) {
        crate::out!("{said}");
        self.change(true, |job| {
            job.step = step;
            (job.done, job.of) = (0, 0);
        });
    }

    fn count(&self, done: u64, of: u64) {
        self.change(false, |job| (job.done, job.of) = (done, of));
    }
}

/// Free bytes where the folder is.
fn free(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut said: libc::statvfs = unsafe { std::mem::zeroed() };
    let got = unsafe { libc::statvfs(path.as_ptr(), &raw mut said) } == 0;
    got.then(|| said.f_bavail as u64 * said.f_frsize as u64)
}

/// Memory that a program could have now, swap included.
fn memory() -> Option<u64> {
    let said = std::fs::read_to_string("/proc/meminfo").ok()?;
    let of = |name: &str| {
        let line = said.lines().find_map(|line| line.strip_prefix(name))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    };
    Some(of("MemAvailable")? + of("SwapFree").unwrap_or(0))
}

/// For a program that only says its version.
const QUICK: Duration = Duration::from_secs(20);

/// Runs a program to its end, at most `limit`: whether it ended well, and
/// what it said.
fn run(
    program: &Path,
    args: &[&std::ffi::OsStr],
    at: &Path,
    limit: Duration,
) -> Option<(bool, String)> {
    use std::process::Stdio;
    let mut child = std::process::Command::new(program)
        .args(args)
        .current_dir(at)
        // (This very program, if it is one of XFeeder: it lets no other one
        // take over then.)
        .env(INSTALLED, program)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let pipes = (child.stdout.take(), child.stderr.take());
    let heard = std::thread::spawn(move || {
        use std::io::Read as _;
        let mut said = String::new();
        if let Some(pipe) = pipes.1 {
            let _ = pipe.take(1 << 20).read_to_string(&mut said);
        }
        if let Some(pipe) = pipes.0 {
            let _ = pipe.take(1 << 20).read_to_string(&mut said);
        }
        said
    });
    let began = Instant::now();
    let well = loop {
        match child.try_wait().ok()? {
            Some(status) => break status.success(),
            None if began.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    Some((well, heard.join().ok()?))
}

/// The version that a program says it has.
pub fn version_of(program: &Path) -> Option<String> {
    let at = program.parent()?;
    let (well, said) = run(program, &["--version".as_ref()], at, QUICK)?;
    let version = said.trim().strip_prefix("xfeeder ")?.trim();
    well.then(|| version.to_string())
}

/// Whether the new program runs here, and takes the config that there is.
fn try_out(program: &Path, version: &str, data: &Path) -> Result<(), Problem> {
    match version_of(program) {
        Some(said) if said == version => {}
        Some(said) => {
            let detail = format!("it says it is {said}, not {version}");
            return Err(Problem::new(Kind::Program, detail));
        }
        None => {
            let detail = "it does not start on this computer";
            return Err(Problem::new(Kind::Program, detail));
        }
    }
    let config = data.join("config.json");
    if !config.exists() {
        return Ok(());
    }
    let args = [
        "--check-config",
        "--config",
        "config.json",
        "--cache",
        "cache.json",
    ];
    let args = args.map(AsRef::as_ref);
    let fine = |program: &Path| run(program, &args, data, Duration::from_secs(60));
    match fine(program) {
        Some((true, _)) => Ok(()),
        // A config that is wrong now as well says nothing about the update.
        said => match std::env::current_exe().ok().and_then(|own| fine(&own)) {
            Some((true, _)) => {
                let said = said.map_or(String::new(), |(_, said)| said);
                let detail: String = said.trim().chars().take(600).collect();
                Err(Problem::new(Kind::Config, detail))
            }
            _ => Ok(()),
        },
    }
}

/// A program of the system, by its name.
fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
}

/// The command that installs a compiler for C on this system.
pub fn how_to_get_c() -> &'static str {
    const WAYS: [(&str, &str); 5] = [
        ("apt-get", "sudo apt install build-essential"),
        ("pacman", "sudo pacman -S base-devel"),
        ("dnf", "sudo dnf install gcc"),
        ("zypper", "sudo zypper install gcc"),
        ("apk", "sudo apk add build-base"),
    ];
    let here = WAYS.iter().find(|(manager, _)| find(manager).is_some());
    here.unwrap_or(&WAYS[0]).1
}

/// A value of `[package]` in a Cargo.toml.
fn of_package(manifest: &str, key: &str) -> Option<String> {
    let package = manifest.split("[package]").nth(1)?;
    let lines = package.lines().skip(1);
    lines
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
        })
}

/// Rust's compiler, and what it has to find in its environment.
struct Tools {
    cargo: PathBuf,
    env: Vec<(&'static str, OsString)>,
}

impl Tools {
    /// "cargo 1.88.0 (873a06493 2026-05-10)"
    fn said(&self) -> Option<String> {
        let mut command = std::process::Command::new(&self.cargo);
        command.arg("--version").envs(self.env.iter().cloned());
        let said = command.output().ok().filter(|said| said.status.success())?;
        String::from_utf8(said.stdout).ok()
    }

    fn is_enough(&self, needed: [u64; 3]) -> bool {
        let said = self.said();
        let version = said.and_then(|said| news::version(said.split_whitespace().nth(1)?));
        version.is_some_and(|version| version >= needed)
    }

    /// The system's, or the one that an earlier update fetched.
    fn find(updates: &Updates, needed: [u64; 3]) -> Option<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let home = home.map(|home| home.join(".cargo"));
        let of_home = home.as_ref().map(|home| home.join("bin/cargo"));
        let system = [find("cargo"), of_home.filter(|cargo| cargo.is_file())];
        // The packages go where this user has others already, if that can be
        // written, and else to `updates/` with everything else of this.
        let packages = std::env::var_os("CARGO_HOME").map(PathBuf::from).or(home);
        let used = packages.is_some_and(|folder| {
            let probe = folder.join(format!(".xfeeder-{}", std::process::id()));
            let writes = folder.join("registry").is_dir() && std::fs::write(&probe, "").is_ok();
            let _ = std::fs::remove_file(&probe);
            writes
        });
        let env = match used {
            true => Vec::new(),
            false => vec![("CARGO_HOME", updates.dir.join("cargo").into())],
        };
        let mut all = system.into_iter().flatten().map(|cargo| Self {
            cargo,
            env: env.clone(),
        });
        all.find(|tools| tools.is_enough(needed))
            .or_else(|| Some(Self::own(updates)).filter(|tools| tools.is_enough(needed)))
    }

    /// The one in `updates/rust`.
    fn own(updates: &Updates) -> Self {
        let folder = updates.dir.join("rust");
        let programs = folder.join("cargo/bin");
        let mut path = vec![programs.clone()];
        path.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        Self {
            cargo: programs.join("cargo"),
            env: vec![
                ("RUSTUP_HOME", folder.join("rustup").into()),
                ("CARGO_HOME", folder.join("cargo").into()),
                ("PATH", std::env::join_paths(path).unwrap_or_default()),
            ],
        }
    }

    /// Fetches it with rustup, Rust's own installer, for XFeeder alone.
    async fn fetch(
        updates: &Updates,
        needed: [u64; 3],
        proxy: &[(&str, String)],
        teller: &Teller,
    ) -> Result<Self, Problem> {
        use std::os::unix::fs::PermissionsExt as _;
        teller.step(Step::Tools, "Fetching Rust's compiler (once)...");
        let wrong = |what: &dyn std::fmt::Display| Problem::new(Kind::Rust, what);
        // As rustup's own script asks. (A loader of musl in /lib says nothing:
        // Debian's musl-tools put one there.)
        let args = ["--version".as_ref()];
        let ldd = find("ldd").and_then(|ldd| run(&ldd, &args, Path::new("/"), QUICK));
        let libc = match ldd {
            Some((_, said)) if said.contains("musl") => "musl",
            _ => "gnu",
        };
        let from = format!(
            "https://static.rust-lang.org/rustup/dist/{}-unknown-linux-{libc}/rustup-init",
            std::env::consts::ARCH
        );
        let nobody = |_, _| {};
        let sum = crate::http::download(&format!("{from}.sha256"), 4096, nobody).await;
        let sum = sum.map_err(|error| wrong(&error))?;
        let installer = crate::http::download(&from, 64 << 20, |done, of| {
            teller.count(done, of.unwrap_or(0));
        });
        let installer = installer.await.map_err(|error| wrong(&error))?;
        let said = String::from_utf8_lossy(&sum);
        if said.split_whitespace().next() != Some(&hash(&installer)) {
            return Err(Problem::new(Kind::Damaged, "rustup-init"));
        }
        let folder = updates.dir.join("rust");
        let program = folder.join("rustup-init");
        // (What is there is too old, or does not run.)
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&program, installer))
            .and_then(|()| {
                std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))
            })
            .map_err(|error| Problem::new(Kind::Write, error))?;
        let own = Self::own(updates);
        let mut command = Command::new(&program);
        command
            .args(["-y", "--no-modify-path", "--profile", "minimal"])
            .args(["--default-toolchain", "stable"])
            .envs(own.env.iter().cloned())
            .env("RUSTUP_INIT_SKIP_PATH_CHECK", "yes")
            .envs(proxy.iter().map(|(name, value)| (name, value)));
        let (well, said) = follow(command, updates, |_| {})
            .await
            .map_err(|error| wrong(&error))?;
        let _ = std::fs::remove_file(&program);
        match well {
            true if own.is_enough(needed) => Ok(own),
            true => Err(wrong(&"it does not run on this computer")),
            false => Err(wrong(&said)),
        }
    }
}

fn hash(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// A line for people: the command of a compiler has ten thousand characters,
/// and what became of it stands at its end.
fn shortened(line: String) -> String {
    const HEAD: usize = 200;
    const TAIL: usize = 80;
    let count = line.chars().count();
    if count <= HEAD + TAIL {
        return line;
    }
    let head: String = line.chars().take(HEAD).collect();
    let tail: String = line.chars().skip(count - TAIL).collect();
    format!("{head} … {tail}")
}

/// Runs a program whose lines on stderr `heard` gets, and `updates/log.txt`.
/// Returns whether it ended well, and the lines that say why not.
async fn follow(
    mut command: Command,
    updates: &Updates,
    mut heard: impl FnMut(&str),
) -> std::io::Result<(bool, String)> {
    use std::process::Stdio;
    let mut log = std::fs::File::create(updates.dir.join("log.txt"))?;
    let mut child = command
        .env_remove(INSTALLED)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut last: VecDeque<String> = VecDeque::new();
    let mut wrong: Vec<String> = Vec::new();
    if let Some(pipe) = child.stderr.take() {
        let mut lines = BufReader::new(pipe).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let _ = writeln!(log, "{line}");
            heard(&line);
            let line = shortened(line);
            if wrong.len() < 12 && (!wrong.is_empty() || line.starts_with("error")) {
                wrong.push(line.clone());
            }
            last.push_back(line);
            if last.len() > 12 {
                last.pop_front();
            }
        }
    }
    let well = child.wait().await?.success();
    let said = match wrong.is_empty() {
        true => last.into_iter().collect::<Vec<_>>().join("\n"),
        false => wrong.join("\n"),
    };
    Ok((well, said))
}

/// What compiling needs, for XFeeder itself, the last part: it got through with
/// 1,300 MB and not with 1,200.
const MEMORY: u64 = 1_400 * MB;

/// How the program is compiled: with what there is of memory. Never as the
/// releases are, whose link-time optimisation takes longer and 1.8 GB. (Both
/// programs are faster than that of a release all the same, which has musl's
/// allocator: 530 feeds were read in 1.6 s, 2.2 s and, by the release, 2.4 s.)
fn profile(memory: Option<u64>) -> &'static [(&'static str, &'static str)] {
    match memory {
        // (The worker and the system want to grow as well.)
        Some(free) if free >= 2_500 * MB => &[("CARGO_PROFILE_RELEASE_LTO", "off")],
        // Half the time, and a quarter less memory.
        _ => &[
            ("CARGO_PROFILE_RELEASE_LTO", "off"),
            ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "1"),
            ("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "256"),
            ("CARGO_BUILD_JOBS", "2"),
        ],
    }
}

/// What an update to this branch cannot do without, and is missing here. Known
/// before anything is fetched, so the page says it instead of a button.
pub fn obstacle(updates: &Updates, branch: Branch) -> Option<Problem> {
    let beta = branch == Branch::Beta;
    let lacks = |free: Option<u64>, needed: u64| {
        let free = free.filter(|free| *free < needed)?;
        let of = |bytes: u64| bytes / MB;
        Some(format!(
            "{} MB are free, {} MB are needed",
            of(free),
            of(needed)
        ))
    };
    let needed = match (branch, updates.dir.join("target").is_dir()) {
        (Branch::Main, _) => 60 * MB,
        (Branch::Beta, true) => 300 * MB,
        (Branch::Beta, false) => 2_000 * MB,
    };
    let compiler = ["cc", "gcc", "clang"].into_iter().find_map(find);
    if beta && compiler.is_none() {
        return Some(Problem::new(Kind::C, "there is no cc"));
    }
    // (Of the folder above, when `updates/` is not there yet.)
    let place = updates.dir.ancestors().find(|folder| folder.is_dir());
    if let Some(detail) = lacks(place.and_then(free), needed) {
        return Some(Problem::new(Kind::Disk, detail));
    }
    let detail = lacks(memory().filter(|_| beta), MEMORY)?;
    Some(Problem::new(Kind::Memory, detail))
}

/// Should memory run out after all, the system ends the compiler for it, and
/// never the worker.
fn first_to_go() {
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
}

/// Compiles the source; returns the program.
async fn compile(
    updates: &Updates,
    source: &Path,
    commit: &str,
    proxy: &[(&str, String)],
    teller: &Teller,
) -> Result<PathBuf, Problem> {
    let read = |name: &str| std::fs::read_to_string(source.join(name)).unwrap_or_default();
    let needed = of_package(&read("Cargo.toml"), "rust-version");
    let needed = needed.and_then(|version| news::version(&version));
    let needed = needed.unwrap_or([1, 88, 0]);
    let tools = match Tools::find(updates, needed) {
        Some(tools) => tools,
        None => Tools::fetch(updates, needed, proxy, teller).await?,
    };
    teller.step(Step::Compile, "Compiling. This takes some minutes...");
    first_to_go();
    let packages = read("Cargo.lock");
    // Some of them are for other systems.
    let parts = packages.matches("[[package]]").count() as u64 * 7 / 9;
    let target = updates.dir.join("target");
    let profile = profile(memory());
    let made_of = format!("{:?}\n{profile:?}\n{packages}", tools.said());
    if keep_if_useful(&target, &made_of) {
        // Only XFeeder itself is left, the last part.
        teller.change(true, |job| (job.done, job.of) = (1, 1));
    }
    // The worker and everything else go first.
    let mut command = match find("nice") {
        Some(nice) => {
            let mut command = Command::new(nice);
            command.args(["-n", "15"]).arg(&tools.cargo);
            command
        }
        None => Command::new(&tools.cargo),
    };
    command
        .args(["build", "--release", "--locked", "--bin", "xfeeder"])
        .current_dir(source)
        .envs(tools.env.iter().cloned())
        .envs(proxy.iter().map(|(name, value)| (name, value)))
        .envs(profile.iter().copied())
        .env("CARGO_TARGET_DIR", &target)
        .env("XFEEDER_GIT_COMMIT", commit)
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never");
    let mut done = 0;
    let heard = |line: &str| {
        let part = line.trim_start().strip_prefix("Compiling ");
        if part.is_some_and(|part| !part.starts_with("xfeeder ")) {
            done += 1;
            let of = parts.max(done);
            teller.change(done * 20 >= of * 19, |job| (job.done, job.of) = (done, of));
        }
    };
    let (well, said) = follow(command, updates, heard)
        .await
        .map_err(|error| Problem::new(Kind::Compile, error))?;
    if !well {
        let killed = said.contains("signal: 9") || said.contains("SIGKILL");
        let kind = match killed || said.contains("memory allocation") {
            true => Kind::Memory,
            false => Kind::Compile,
        };
        return Err(Problem::new(kind, said));
    }
    Ok(target.join("release/xfeeder"))
}

/// What an update compiled is there for the next one, which takes a minute
/// less with it. Not when the packages or the compiler (`of`) are others
/// since: nothing ever takes those of before away. Returns whether it stays.
fn keep_if_useful(target: &Path, of: &str) -> bool {
    let (note, of) = (target.join("made-of"), hash(of.as_bytes()));
    if std::fs::read_to_string(&note).is_ok_and(|said| said == of) {
        return true;
    }
    let _ = std::fs::remove_dir_all(target);
    let _ = std::fs::create_dir_all(target).and_then(|()| std::fs::write(&note, of));
    false
}

/// What is asked for, and by whom.
#[derive(Clone, Debug, Default)]
pub struct Order {
    /// `None`: as `Settings.UpdateBranch` says.
    pub branch: Option<Branch>,
    /// Back to what ran before.
    pub back: bool,
    /// The dashboard asks, which is to run the new program as well.
    pub dashboard: bool,
}

/// Makes the update. `None`: what there is runs already.
pub async fn make(data: &Path, order: &Order) -> Result<Option<Build>, Problem> {
    let updates = Updates::of(data);
    if let Some(off) = super::switched_off(data) {
        return Err(Problem::new(Kind::Off, format!("{}={off}", super::SWITCH)));
    }
    let _lock = match updates.lock() {
        Ok(Some(lock)) => lock,
        Ok(None) => return Err(Problem::new(Kind::Busy, "")),
        Err(error) => return Err(Problem::new(Kind::Write, error)),
    };
    let config = crate::config::load(&data.join("config.json")).ok();
    let mut proxy = Vec::new();
    let mut branch = order.branch.unwrap_or_default();
    if let Some(config) = &config {
        crate::app::apply_settings(config);
        branch = order.branch.unwrap_or_else(|| Branch::chosen(&config.root));
        for name in ["HTTPS_PROXY", "HTTP_PROXY"] {
            let set = |name: &str| std::env::var_os(name).is_some();
            if let Some(address) = config.proxy()
                && !set(name)
                && !set(&name.to_lowercase())
            {
                proxy.push((name, address));
            }
        }
    }
    let teller = Teller {
        updates: updates.clone(),
        job: Mutex::new((
            Job {
                branch,
                began: chrono::Utc::now().timestamp_millis(),
                pid: std::process::id(),
                back: order.back,
                ..Job::default()
            },
            Instant::now(),
        )),
    };
    let made = async {
        let program = match order.back {
            true => updates
                .way_back()
                .ok_or_else(|| Problem::new(Kind::Nothing, "nothing ran before"))?,
            false => match bring(&updates, branch, &proxy, &teller).await? {
                Some(program) => program,
                None => return Ok(None),
            },
        };
        teller.change(true, |job| job.build = program.build.clone());
        teller.step(Step::Try, "Trying the new program out...");
        if let Err(problem) = try_out(&updates.file(&program), &program.build.version, data) {
            updates.clean();
            return Err(problem);
        }
        let worker = crate::requests::worker_runs(&data.join("cache.json"));
        let waits = [
            worker.then_some(Role::Worker),
            order.dashboard.then_some(Role::Dashboard),
        ];
        let build = program.build.clone();
        updates
            .switch(program, waits.into_iter().flatten().collect())
            .map_err(|error| Problem::new(Kind::Write, error))?;
        if build.branch == Some(Branch::Main) {
            // A gigabyte or more that only Beta needs.
            for name in ["source", "target", "rust", "cargo"] {
                let _ = std::fs::remove_dir_all(updates.dir.join(name));
            }
        }
        Ok(Some(build))
    };
    let made: Result<Option<Build>, Problem> = made.await;
    teller.change(true, |job| {
        job.ended = chrono::Utc::now().timestamp_millis();
        match &made {
            Ok(build) => {
                job.build = build.clone().unwrap_or_else(Build::own);
                job.step = Step::Done;
            }
            Err(problem) => job.problem = Some(problem.clone()),
        }
    });
    made
}

/// Gets the program of a branch into `updates/`.
async fn bring(
    updates: &Updates,
    branch: Branch,
    proxy: &[(&str, String)],
    teller: &Teller,
) -> Result<Option<Program>, Problem> {
    teller.step(Step::Look, "Asking GitHub what there is...");
    let news = news::look(branch, &Build::own()).await;
    let news: News = news.map_err(|error| Problem::new(Kind::Github, error))?;
    teller.change(true, |job| job.build = news.build.clone());
    if news.same {
        return Ok(None);
    }
    if let Some(unfit) = news.unfit {
        return Err(Problem::new(
            Kind::Nothing,
            format!("{}: {unfit:?}", news.name),
        ));
    }
    // What ran before is still there.
    if let Some(before) = updates.way_back()
        && before.build.is_made_as(&news.build)
        && super::sha256(&updates.file(&before)).is_ok_and(|sum| sum == before.sha256)
    {
        return Ok(Some(before));
    }
    let writes = |error: std::io::Error| Problem::new(Kind::Write, error);
    updates.create().map_err(writes)?;
    if let Some(problem) = obstacle(updates, branch) {
        return Err(problem);
    }
    let what = match branch {
        Branch::Main => format!("Fetching XFeeder {}...", news.build.version),
        Branch::Beta => format!("Fetching the source of {}...", news.build.commit),
    };
    teller.step(Step::Fetch, &what);
    let file = crate::http::download(&news.file, 200 * MB, |done, of| {
        teller.count(done, of.unwrap_or(0));
    });
    let file = file
        .await
        .map_err(|error| Problem::new(Kind::Fetch, error))?;
    if let Some(sum) = &news.sha256
        && *sum != hash(&file)
    {
        return Err(Problem::new(Kind::Damaged, "its checksum is another one"));
    }
    let damaged = |error: String| Problem::new(Kind::Damaged, error);
    if branch == Branch::Main {
        let entries = crate::unzip::entries(&file).map_err(damaged)?;
        let program = entries.iter().find(|entry| entry.name == "XFeeder");
        let program = program.ok_or_else(|| damaged("there is no XFeeder in it".into()))?;
        let fresh = updates.dir.join("fresh");
        std::fs::write(&fresh, program.unpack().map_err(damaged)?).map_err(writes)?;
        let added = updates.add(&news.build, &fresh);
        let _ = std::fs::remove_file(&fresh);
        return added.map(Some).map_err(writes);
    }
    let source = updates.dir.join("source");
    let _ = std::fs::remove_dir_all(&source);
    crate::unzip::unpack_below(&file, &source, 200 * MB).map_err(damaged)?;
    let manifest = std::fs::read_to_string(source.join("Cargo.toml")).unwrap_or_default();
    let version = of_package(&manifest, "version")
        .ok_or_else(|| damaged("there is no version in its Cargo.toml".into()))?;
    let build = Build {
        version,
        ..news.build
    };
    teller.change(true, |job| job.build = build.clone());
    let program = compile(updates, &source, &build.commit, proxy, teller).await?;
    let added = updates.add(&build, &program).map_err(writes)?;
    let _ = std::fs::remove_dir_all(&source);
    Ok(Some(added))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_compiled_is_kept_while_it_is_useful() {
        let dir = std::env::temp_dir().join(format!("xf-target-{}", std::process::id()));
        let target = dir.join("target");
        let part = target.join("release/deps/part");
        let compiled = || {
            std::fs::create_dir_all(part.parent().unwrap()).unwrap();
            std::fs::write(&part, "").unwrap();
        };
        // (Nobody knows what this one was made of.)
        compiled();
        assert!(!keep_if_useful(&target, "cargo 1.88.0\nlock 1"));
        assert!(target.is_dir() && !part.exists());
        compiled();
        assert!(keep_if_useful(&target, "cargo 1.88.0\nlock 1"));
        assert!(part.exists());
        assert!(!keep_if_useful(&target, "cargo 1.89.0\nlock 1"));
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_of_a_source() {
        let text = "[package]\nname = \"xfeeder\"\nversion = \"3.3.0\"\nrust-version = \"1.88\"\n\n\
                    [dependencies]\nversion = \"9\"\nx = { version = \"1\" }\n";
        assert_eq!(of_package(text, "version").as_deref(), Some("3.3.0"));
        assert_eq!(of_package(text, "rust-version").as_deref(), Some("1.88"));
        assert_eq!(of_package(text, "x"), None);
        assert_eq!(of_package("version = \"1\"", "version"), None);
        // That of this very program.
        let own = include_str!("../../Cargo.toml");
        let version = of_package(own, "version");
        assert_eq!(version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn a_program_is_heard_and_not_waited_for_without_end() {
        let sh = find("sh").expect("a shell");
        let ask = |script: &str, limit: u64| {
            let args = ["-c".as_ref(), script.as_ref()];
            run(&sh, &args, Path::new("/"), Duration::from_millis(limit))
        };
        assert_eq!(
            ask("echo a; echo b >&2", 9_000),
            Some((true, "b\na\n".into()))
        );
        assert_eq!(ask("echo c; exit 3", 9_000), Some((false, "c\n".into())));
        let began = Instant::now();
        assert_eq!(ask("exec sleep 30", 200), Some((false, String::new())));
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_long_line_keeps_its_end() {
        let line = format!("rustc {} (signal: 9, SIGKILL: kill)", "-L ó".repeat(4_000));
        let short = shortened(line);
        assert!(short.chars().count() < 300 && short.starts_with("rustc -L"));
        assert!(short.ends_with("(signal: 9, SIGKILL: kill)"), "{short}");
        assert_eq!(shortened("error: x".into()), "error: x");
    }

    #[test]
    fn what_is_missing_is_known_before() {
        let updates = Updates::of(&std::env::temp_dir());
        // (Here there is room for a program of some megabytes.)
        assert_eq!(obstacle(&updates, Branch::Main), None);
        assert!(free(Path::new("/")).is_some_and(|free| free > 0));
        assert!(memory().is_some_and(|free| free > MB));
        assert_eq!(profile(Some(8_000 * MB)).len(), 1);
        for little in [None, Some(MEMORY)] {
            assert!(profile(little).contains(&("CARGO_PROFILE_RELEASE_OPT_LEVEL", "1")));
        }
    }
}
