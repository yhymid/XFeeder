//! XFeeder updates itself: the page "Update" of the dashboard, and
//! `xfeeder update`.
//!
//! There are two branches. **Main** is the program of the newest release on
//! GitHub. **Beta** is the source of the newest commit that passed its tests,
//! compiled on this computer.
//!
//! A new program goes into `updates/` next to `config.json`, never over the
//! one that is installed. That one keeps the first word at every start: when
//! `updates/current.json` names a program, it lets it take over the process
//! (`hand_over`). So an update needs no right to write where XFeeder is
//! installed, and no systemctl; and a program that does not get through its
//! first two minutes is given up after three starts, also one that cannot
//! even begin.
//!
//! What runs notices that another program is due (`attend`), ends as it does
//! on a signal, and starts again as the same process. When the new program
//! got through, the installed one is replaced by it where that can be done
//! (`settle`). Somebody who installs another program by hand wins over all of
//! this: `current.json` says which one it was made for.

pub mod make;
pub mod news;

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Where the installed program is, for the one that it lets take over.
pub const INSTALLED: &str = "XFEEDER_INSTALLED";
/// The socket of the dashboard, for the program that it goes on as: who knocks
/// in between waits there.
pub const LISTENS: &str = "XFEEDER_LISTENS";
/// The dashboard had a worker of its own, which is to run again.
pub const HAD_WORKER: &str = "XFEEDER_HAD_WORKER";
/// `off`: no updates from the dashboard, and the installed program is the one
/// that runs. `docker`: as `off`, and the page says how an image is updated.
pub const SWITCH: &str = "XFEEDER_UPDATES";

/// A new program got through when it has run for so long.
const THROUGH: Duration = Duration::from_secs(120);
/// So many starts a new program has for that.
const STARTS: u32 = 3;
/// How often a running program looks whether another one is due.
const LOOK: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Branch {
    #[default]
    Main,
    Beta,
}

impl Branch {
    pub fn named(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "main" => Some(Self::Main),
            "beta" => Some(Self::Beta),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Main => "Main",
            Self::Beta => "Beta",
        }
    }

    /// As `xfeeder update` takes it.
    pub fn command(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Beta => "beta",
        }
    }

    /// `Settings.UpdateBranch`.
    pub fn chosen(root: &Value) -> Self {
        let settings = crate::js::get(root, "Settings");
        let name = crate::js::get(settings, "UpdateBranch").as_str();
        name.and_then(Self::named).unwrap_or_default()
    }
}

/// What runs of an installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Worker,
    Dashboard,
}

/// What people call a program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Build {
    pub version: String,
    /// The first seven characters; empty when nobody knows.
    pub commit: String,
    /// Where it came from, when an update brought it.
    pub branch: Option<Branch>,
}

impl Build {
    /// The program that runs, without its branch.
    pub fn own() -> Self {
        let commit = env!("XFEEDER_GIT_COMMIT");
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            commit: match commit {
                "unknown" => String::new(),
                commit => commit.into(),
            },
            branch: None,
        }
    }

    /// Whether it is the same program, as far as the two say.
    pub fn is(&self, other: &Self) -> bool {
        let unknown = self.commit.is_empty() || other.commit.is_empty();
        self.version == other.version && (self.commit == other.commit || unknown)
    }

    /// Whether both are made from the same commit.
    pub fn is_made_as(&self, other: &Self) -> bool {
        self.commit == other.commit && !self.commit.is_empty()
    }

    /// `3.3.0 (1a2b3c4)`.
    pub fn shown(&self) -> String {
        match self.commit.is_empty() {
            true => self.version.clone(),
            false => format!("{} ({})", self.version, self.commit),
        }
    }

    /// The name of its folder.
    fn folder(&self) -> String {
        let part = |text: &str| text.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "");
        // (`0` for a version that nobody knows: `clean` takes names that begin
        // with a digit for programs.)
        let version = Some(part(&self.version)).filter(|version| !version.is_empty());
        let version = version.unwrap_or_else(|| "0".into());
        match part(&self.commit).as_str() {
            "" => version,
            commit => format!("{version}-{commit}"),
        }
    }
}

/// A program in `updates/`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// Below `updates/`: `3.3.0-1a2b3c4/xfeeder`.
    pub file: String,
    pub sha256: String,
    pub build: Build,
}

/// `updates/current.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Current {
    pub now: Program,
    /// The installed program that lets it take over, by its SHA-256.
    pub instead_of: String,
    /// What ran before, for the way back.
    pub before: Option<Program>,
    /// What was running, and has to get through with the new program.
    pub waits: Vec<Role>,
}

/// How often a new program was started for a role (`updates/tries-*.json`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Tries {
    sha256: String,
    starts: u32,
    through: bool,
}

/// A program that was given up (`updates/failed.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failed {
    pub build: Build,
    pub role: Role,
    /// What the system said when it could not start at all.
    pub why: Option<String>,
}

/// `updates/` of an installation.
#[derive(Clone, Debug)]
pub struct Updates {
    dir: PathBuf,
    /// The installed program.
    installed: PathBuf,
}

/// The installed program, once `hand_over` has looked.
static PLACE: OnceLock<PathBuf> = OnceLock::new();
/// This process begins again, with the program that is due then.
static AGAIN: AtomicBool = AtomicBool::new(false);
/// What the program before this one left to it, and what this one leaves to
/// the next one: variables of its environment.
static BEFORE: OnceLock<Vec<(&str, String)>> = OnceLock::new();
static NEXT: Mutex<Vec<(&str, String)>> = Mutex::new(Vec::new());

/// Where the installed program is.
pub fn installed() -> PathBuf {
    let here = || std::env::current_exe().unwrap_or_else(|_| PathBuf::from("xfeeder"));
    PLACE.get_or_init(here).clone()
}

pub fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 256 * 1024];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex::encode(hash.finalize())),
            length => hash.update(&part[..length]),
        }
    }
}

/// The program that runs, to read it or to start it once more; also when its
/// file is another one by now. (`current_exe` is "/opt/xfeeder/xfeeder
/// (deleted)" then, which leads nowhere.)
pub fn running() -> std::io::Result<PathBuf> {
    let own = Path::new("/proc/self/exe");
    match own.exists() {
        true => Ok(own.to_path_buf()),
        false => std::env::current_exe(),
    }
}

fn own_sha256() -> std::io::Result<String> {
    sha256(&running()?)
}

/// Whether nobody but this user (and root) can have put the file there.
fn trusted(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let us = unsafe { libc::geteuid() };
    std::fs::metadata(path)
        .is_ok_and(|file| (file.uid() == us || file.uid() == 0) && file.mode() & 0o022 == 0)
}

impl Updates {
    /// Of the installation with this folder of data.
    pub fn of(data: &Path) -> Self {
        Self {
            dir: crate::config::absolute(data).join("updates"),
            installed: installed(),
        }
    }

    /// A program's file.
    pub fn file(&self, program: &Program) -> PathBuf {
        self.dir.join(&program.file)
    }

    fn create(&self) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        let mut made = std::fs::DirBuilder::new();
        made.recursive(true).mode(0o700).create(&self.dir)?;
        std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.dir.join(name)).ok()?).ok()
    }

    fn write(&self, name: &str, what: &impl Serialize) -> std::io::Result<()> {
        self.create()?;
        let text = serde_json::to_vec_pretty(what).map_err(std::io::Error::other)?;
        crate::state::write_atomic(&self.dir.join(name), &text, 0o600)
    }

    fn remove(&self, name: &str) {
        let _ = std::fs::remove_file(self.dir.join(name));
    }

    /// What an update left to be run. Only when nobody else could have
    /// written it, and the program is there.
    pub fn current(&self) -> Option<Current> {
        let current: Current = self.read("current.json")?;
        let program = self.file(&current.now);
        let plain = Path::new(&current.now.file)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
        let parts = [
            self.dir.as_path(),
            &self.dir.join("current.json"),
            program.parent()?,
            &program,
        ];
        (plain && parts.into_iter().all(trusted)).then_some(current)
    }

    pub fn failed(&self) -> Option<Failed> {
        self.read("failed.json")
    }

    /// The page has shown it.
    pub fn forget_failed(&self) {
        self.remove("failed.json");
    }

    fn tries_of(role: Role) -> &'static str {
        match role {
            Role::Worker => "tries-worker.json",
            Role::Dashboard => "tries-dashboard.json",
        }
    }

    fn tries(&self, role: Role, program: &Program) -> Tries {
        self.read(Self::tries_of(role))
            .filter(|tries: &Tries| tries.sha256 == program.sha256)
            .unwrap_or_else(|| Tries {
                sha256: program.sha256.clone(),
                ..Tries::default()
            })
    }

    /// What is to run instead of the installed program (by its SHA-256).
    fn instead_of(&self, installed: &str) -> Option<Current> {
        let current = self.current()?;
        let other = current.now.sha256 != installed;
        (other && current.instead_of == installed).then_some(current)
    }

    /// The program that the installed one (by its SHA-256) lets take over as
    /// `role`, if any. Counts the start; gives up on one that had enough.
    fn next(&self, role: Role, installed: &str) -> Option<Program> {
        loop {
            let current = self.instead_of(installed)?;
            let mut tries = self.tries(role, &current.now);
            if tries.through {
                return Some(current.now);
            }
            if tries.starts < STARTS {
                tries.starts += 1;
                if let Err(error) = self.write(Self::tries_of(role), &tries) {
                    // (Without a count it could fail for ever.)
                    crate::err!("[Update] cannot write below updates/: {error}");
                    return None;
                }
                return Some(current.now);
            }
            self.give_up(&current, role, None);
        }
    }

    /// Back to what ran before.
    fn give_up(&self, current: &Current, role: Role, why: Option<String>) {
        let failed = Failed {
            build: current.now.build.clone(),
            role,
            why,
        };
        crate::err!(
            "[Update] XFeeder {} does not get on: back to what ran before.",
            failed.build.shown()
        );
        let _ = self.write("failed.json", &failed);
        let before = current.before.clone();
        let before = before.filter(|before| before.sha256 != current.instead_of);
        let written = before.map(|now| {
            self.write(
                "current.json",
                &Current {
                    now,
                    before: None,
                    ..current.clone()
                },
            )
        });
        if !matches!(written, Some(Ok(()))) {
            self.remove("current.json");
        }
    }

    /// Whether this program has still to get through its first minutes, as the
    /// worker or as the dashboard.
    pub fn is_tried(&self, own: &Build) -> bool {
        self.current().is_some_and(|current| {
            let through = |role: &Role| self.tries(*role, &current.now).through;
            current.now.build.is(own) && !current.waits.iter().all(through)
        })
    }

    /// Whether this program is about to go on as another one.
    pub fn changes(&self) -> bool {
        let both = self
            .due()
            .and_then(|due| own_sha256().map(|own| (due, own)));
        both.is_ok_and(|(due, own)| due != own)
    }

    /// The SHA-256 of the program that is to run.
    fn due(&self) -> std::io::Result<String> {
        let installed = sha256(&self.installed)?;
        Ok(match self.current() {
            Some(current) if current.instead_of == installed => current.now.sha256,
            _ => installed,
        })
    }

    /// The program that ran before this one, when there is a way back to it.
    pub fn way_back(&self) -> Option<Program> {
        let current = self.current()?;
        let installed = sha256(&self.installed).ok()?;
        let counts = current.instead_of == installed || current.now.sha256 == installed;
        let before = current.before.filter(|_| counts)?;
        self.file(&before).is_file().then_some(before)
    }

    /// Lets `now` run from the next start on, which is soon: what runs looks
    /// for it (`attend`).
    pub fn switch(&self, now: Program, waits: Vec<Role>) -> std::io::Result<()> {
        let installed = sha256(&self.installed)?;
        let before = match self.current() {
            Some(current) if current.instead_of == installed || current.now.sha256 == installed => {
                current.now
            }
            _ => self.keep_installed()?,
        };
        for role in [Role::Worker, Role::Dashboard] {
            self.remove(Self::tries_of(role));
        }
        self.remove("failed.json");
        let current = Current {
            instead_of: installed,
            before: Some(before).filter(|before| before.sha256 != now.sha256),
            waits,
            now,
        };
        self.write("current.json", &current)?;
        self.clean();
        Ok(())
    }

    /// Keeps a copy of the installed program, for the way back.
    fn keep_installed(&self) -> std::io::Result<Program> {
        use std::os::unix::fs::MetadataExt as _;
        let place = &self.installed;
        let about = |path: &Path| std::fs::metadata(path).map(|file| (file.dev(), file.ino()));
        let build = match about(Path::new("/proc/self/exe")).ok() == about(place).ok() {
            true => Build::own(),
            false => Build {
                version: make::version_of(place).unwrap_or_default(),
                ..Build::default()
            },
        };
        self.add(&build, place)
    }

    /// Takes a program into `updates/`.
    pub fn add(&self, build: &Build, from: &Path) -> std::io::Result<Program> {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        self.create()?;
        // Called as the installed one is, for those who look for it by name.
        let name = self.installed.file_name().and_then(|name| name.to_str());
        let file = format!("{}/{}", build.folder(), name.unwrap_or("xfeeder"));
        let path = self.dir.join(&file);
        let folder = path.parent().unwrap_or(&self.dir);
        let mut made = std::fs::DirBuilder::new();
        made.recursive(true).mode(0o700).create(folder)?;
        let fresh = path.with_extension("new");
        std::fs::copy(from, &fresh)?;
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
        std::fs::File::open(&fresh)?.sync_all()?;
        std::fs::rename(&fresh, &path)?;
        Ok(Program {
            file,
            sha256: sha256(&path)?,
            build: build.clone(),
        })
    }

    /// Removes the programs that are neither the current one nor the one
    /// before it.
    fn clean(&self) {
        let current = self.current();
        let kept = current.iter().flat_map(|current| {
            let both = [Some(&current.now), current.before.as_ref()];
            both.into_iter().flatten()
        });
        let kept: Vec<&str> = kept
            .filter_map(|program| program.file.split('/').next())
            .collect();
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let program = name.starts_with(|c: char| c.is_ascii_digit());
            if program && !kept.contains(&name.as_ref()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    /// The program (by its SHA-256) got through its first minutes as `role`.
    fn got_through(&self, role: Role, own: &str) {
        let Some(current) = self.current().filter(|current| current.now.sha256 == own) else {
            return;
        };
        let mut tries = self.tries(role, &current.now);
        if !tries.through {
            tries.through = true;
            let _ = self.write(Self::tries_of(role), &tries);
        }
        let all = current
            .waits
            .iter()
            .all(|role| self.tries(*role, &current.now).through);
        if !all {
            return;
        }
        match self.settle(&current) {
            Ok(true) => crate::info!(
                "Update",
                "XFeeder {} is installed as {}",
                current.now.build.shown(),
                self.installed.display()
            ),
            Ok(false) => {}
            // It goes on taking over at every start.
            Err(error) => crate::info!(
                "Update",
                "XFeeder {} runs from updates/: {} cannot be written ({error})",
                current.now.build.shown(),
                self.installed.display()
            ),
        }
    }

    /// The program (by its SHA-256) ends because somebody wants it to: its
    /// start says nothing against it.
    fn ended(&self, role: Role, own: &str) {
        let Some(current) = self.current().filter(|current| current.now.sha256 == own) else {
            return;
        };
        let mut tries = self.tries(role, &current.now);
        if !tries.through && tries.starts > 0 {
            tries.starts -= 1;
            let _ = self.write(Self::tries_of(role), &tries);
        }
    }

    /// Puts the current program in the place of the installed one.
    fn settle(&self, current: &Current) -> std::io::Result<bool> {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let place = &self.installed;
        if sha256(place)? != current.instead_of || current.now.sha256 == current.instead_of {
            return Ok(false);
        }
        let old = std::fs::metadata(place)?;
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let fresh = place.with_file_name(format!(".{name}.new"));
        let put = || {
            std::fs::copy(self.file(&current.now), &fresh)?;
            let mode = std::fs::Permissions::from_mode(old.mode() & 0o7777);
            std::fs::set_permissions(&fresh, mode)?;
            // (Only root can, and only root has to.)
            let _ = std::os::unix::fs::chown(&fresh, Some(old.uid()), Some(old.gid()));
            std::fs::File::open(&fresh)?.sync_all()?;
            std::fs::rename(&fresh, place)
        };
        let done = put();
        if done.is_err() {
            let _ = std::fs::remove_file(&fresh);
        }
        done.map(|()| true)
    }

    /// Held by an update that is being made.
    fn lock(&self) -> std::io::Result<Option<std::fs::File>> {
        use std::os::fd::AsRawFd as _;
        self.create()?;
        let file = std::fs::File::create(self.dir.join("lock"))?;
        let got = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        Ok((got == 0).then_some(file))
    }

    /// Who is logged in to the dashboard, for the program that it goes on as:
    /// nobody has to log in again because of an update.
    pub fn leave_sessions(&self, sessions: &HashMap<String, u64>) {
        let left = (chrono::Utc::now().timestamp(), sessions);
        if !sessions.is_empty() {
            let _ = self.write("sessions.json", &left);
        }
    }

    /// Those of the program before, if it has only just ended.
    pub fn take_sessions(&self) -> Option<HashMap<String, u64>> {
        let left: (i64, HashMap<String, u64>) = self.read("sessions.json")?;
        self.remove("sessions.json");
        let age = chrono::Utc::now().timestamp() - left.0;
        (trusted(&self.dir) && (0..60).contains(&age)).then_some(left.1)
    }

    /// Whether an update is being made.
    pub fn busy(&self) -> bool {
        self.dir.join("lock").exists() && matches!(self.lock(), Ok(None))
    }
}

/// Whether updates are on (`XFEEDER_UPDATES`), and if not, what it says.
pub fn switched_off(data: &Path) -> Option<String> {
    let env = crate::config::env_for(&data.join("config.json"));
    let said = env.get(SWITCH)?.trim().to_ascii_lowercase();
    matches!(said.as_str(), "off" | "false" | "0" | "no" | "docker").then_some(said)
}

/// The folder of data of a start with these arguments, and the role that it
/// has: none for a command that is over soon. `None`: a command that the
/// installed program does itself.
fn part(args: &[String]) -> Option<(PathBuf, Option<Role>)> {
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(PathBuf::from)
    };
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let folder = || value("--data-dir").unwrap_or_else(|| PathBuf::from("."));
    let of_config = || {
        let config = value("--config").unwrap_or_else(|| PathBuf::from("./config.json"));
        Some(crate::config::absolute(&config).parent()?.to_path_buf())
    };
    match args.first().map(String::as_str) {
        Some("dashboard") => Some((folder(), Some(Role::Dashboard))),
        // The way back has to be there whatever became of the new program.
        Some("update") if has("back") => None,
        Some("update") => Some((folder(), None)),
        // (They write what the worker reads.)
        Some("preview" | "rerender") => Some((of_config()?, None)),
        Some(other) if other != "run" && !other.starts_with("--") => None,
        _ if has("--check-config") || has("--dry-run") => Some((of_config()?, None)),
        _ => Some((of_config()?, Some(Role::Worker))),
    }
}

/// At the very start, before there is a second thread: lets the program of an
/// update take over this process. Returns when this one is to run.
pub fn hand_over(args: &[String]) {
    // (Not for the programs that this one starts.)
    let take = |name: &str| {
        let value = std::env::var_os(name)?;
        unsafe { std::env::remove_var(name) };
        Some(value)
    };
    let left = [LISTENS, HAD_WORKER]
        .into_iter()
        .filter_map(|name| Some((name, take(name)?.into_string().ok()?)));
    let _ = BEFORE.set(left.collect());
    if let Some(installed) = take(INSTALLED) {
        let _ = PLACE.set(PathBuf::from(installed));
        return;
    }
    let Some((data, role)) = part(args) else {
        return;
    };
    let updates = Updates::of(&data);
    if !updates.dir.join("current.json").exists() || switched_off(&data).is_some() {
        return;
    }
    let Ok(installed) = own_sha256() else {
        return;
    };
    let Some(role) = role else {
        // As what runs, and if that cannot be, as the installed one.
        if let Some(current) = updates.instead_of(&installed) {
            become_program(&updates.file(&current.now));
        }
        return;
    };
    while let Some(program) = updates.next(role, &installed) {
        let error = become_program(&updates.file(&program));
        if let Some(current) = updates.current() {
            updates.give_up(&current, role, Some(error.to_string()));
        }
    }
}

/// This process goes on as another program, with the same arguments. Returns
/// only when that cannot be.
fn become_program(program: &Path) -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    let mut args = std::env::args_os();
    let name = args.next().unwrap_or_else(|| OsString::from("xfeeder"));
    std::process::Command::new(program)
        .arg0(name)
        .args(args)
        .env(INSTALLED, installed())
        .envs(BEFORE.get().into_iter().flatten().cloned())
        .exec()
}

/// What the program before this one left to it.
pub fn left_by_before(name: &str) -> Option<&'static str> {
    let left = BEFORE.get()?.iter().find(|(known, _)| *known == name);
    left.map(|(_, value)| value.as_str())
}

/// Leaves something to the program that this process goes on as.
pub fn leave_to_next(name: &'static str, value: String) {
    NEXT.lock().expect("lock").push((name, value));
}

/// Whether this process is to begin again once it has ended its work.
pub fn again() -> bool {
    AGAIN.load(Ordering::Relaxed)
}

/// This process begins again when it has ended its work.
pub fn set_again() {
    AGAIN.store(true, Ordering::Relaxed);
}

/// Begins again, as the installed program, which lets the one that is due
/// take over. Returns only when that cannot be.
pub fn begin_again() -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    let mut args = std::env::args_os();
    let name = args.next().unwrap_or_else(|| OsString::from("xfeeder"));
    std::process::Command::new(installed())
        .arg0(name)
        .args(args)
        .envs(NEXT.lock().expect("lock").iter().cloned())
        .exec()
}

/// While a program runs: notes that it got through its first minutes, and
/// returns when another one is due.
pub async fn attend(data: PathBuf, role: Role) {
    let updates = Updates::of(&data);
    if switched_off(&data).is_some() {
        return std::future::pending().await;
    }
    let Ok(Ok(own)) = tokio::task::spawn_blocking(own_sha256).await else {
        return std::future::pending().await;
    };
    let changed = |updates: &Updates| {
        let file = std::fs::metadata(updates.dir.join("current.json"));
        file.and_then(|file| file.modified()).ok()
    };
    let began = Instant::now();
    let mut through = false;
    let mut seen = None;
    loop {
        tokio::time::sleep(LOOK).await;
        let now = changed(&updates);
        let other = now != seen;
        seen = now;
        let soon = !through && began.elapsed() >= THROUGH;
        through |= soon;
        if !other && !soon {
            continue;
        }
        let (updates, own) = (updates.clone(), own.clone());
        let due = tokio::task::spawn_blocking(move || {
            if soon {
                updates.got_through(role, &own);
            }
            other && updates.due().is_ok_and(|due| due != own)
        });
        if due.await.unwrap_or(false) {
            return;
        }
    }
}

/// This process ends well: a run that is over (`done`), or one that somebody
/// ended.
pub fn ended(data: &Path, role: Role, done: bool) {
    let updates = Updates::of(data);
    if !updates.dir.join("current.json").exists() {
        return;
    }
    if let Ok(own) = own_sha256() {
        match done {
            true => updates.got_through(role, &own),
            false => updates.ended(role, &own),
        }
    }
}

#[cfg(test)]
mod tests;
