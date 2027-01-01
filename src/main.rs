//! XFeeder — RSS/Atom/JSON/YouTube/Discord feed relay to Discord webhooks
//! (Components V2) and Telegram, with an optional web dashboard.

// `println!` panics when the output is gone: `out!` and `err!` (diag.rs).
#![warn(clippy::print_stdout, clippy::print_stderr)]

mod about;
mod achievements;
mod adaptive;
mod addresses;
mod adult;
mod ahead;
mod alarms;
mod alive;
mod amd;
mod app;
mod aurora;
mod bargain;
mod beginning;
mod blizzard;
mod bluesky;
mod breaks;
#[cfg(test)]
mod broken_tests;
mod buttons;
mod byline;
mod calendar;
mod clearance;
mod config;
mod config_check;
mod contents;
mod dashboard;
mod dates;
mod deal;
mod deliver;
mod diag;
mod diagnostics;
mod digest_at;
mod discussion;
#[cfg(test)]
mod docs_tests;
mod ea_news;
mod epic_news;
mod essence;
mod excerpt;
mod feed;
mod feed_store;
mod filter;
mod find_feed;
mod fold;
mod formula;
mod forum;
mod free_games;
mod full_text;
mod gamepass;
mod gaps;
mod github_api;
mod gog;
mod held;
mod helpcenter;
mod histories;
mod hooks;
mod hoyoverse;
mod html_list;
mod http;
mod image_proxy;
mod in_flight;
mod js;
mod json_list;
mod kuro;
mod ld;
mod mail;
mod markdown;
mod md_changelog;
mod mojang;
mod moved;
mod nvidia;
mod og_image;
mod on_time;
mod once;
mod opml;
mod osu;
mod overwatch;
mod page_links;
mod page_list;
mod pages;
mod parsers;
mod pics_live;
mod ping;
mod plaync;
mod poe2;
mod preview;
mod price;
#[cfg(test)]
mod profile_tests;
mod quiet;
mod refrain;
mod registries;
#[cfg(test)]
mod render_tests;
mod replace;
mod requests;
mod rerender;
mod riot;
mod rockstar;
mod rsshub;
mod run_on;
mod runeterra;
mod scrapling;
mod sender;
mod sent;
mod service_status;
mod shared;
mod short_lines;
mod solver;
mod state;
mod steam_calendar;
mod steam_changes;
mod steam_events;
mod steam_free;
mod steam_lists;
mod steam_merge;
mod steam_net;
mod steam_new;
mod steam_pics;
mod steam_tables;
mod steam_tokens;
mod steam_wishlist;
mod stopper;
mod subject;
mod tag;
mod telegram_channel;
mod telemetry;
mod template;
mod text;
mod things;
mod trouble;
mod twitch;
mod typed;
mod ubisoft_news;
mod unity;
mod unzip;
mod update;
mod video;
mod whole;
mod wordpress;
mod words;
mod workshop;
mod wrapped;
mod xmltree;
mod youtube;
mod zones;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "Usage: xfeeder [run] [options]
       xfeeder dashboard [--data-dir DIR]
       xfeeder health [--config PATH]   whether the worker of this config.json gets on (exit code 0 or 1)
       xfeeder preview <URL>... [--profile NAME] [--bench N]   (see xfeeder preview --help)
       xfeeder rerender [--channel NAME] [--hours N] [--apply]   rebuild sent Discord posts in the current layout
       xfeeder steam-tokens [APPID]...   access tokens of games that Steam hides, from the Steam client here
       xfeeder update [main|beta|back] [--check] [--data-dir DIR]   the newest release, or the newest Beta compiled here

Worker options:
  --dry-run       Simulate deliveries without persisting cache changes.
  --once          Run one pass over all channels and exit.
  --check-config  Validate config and print summary without starting the queue.
  --debug-expert  Print detailed diagnostics with secrets redacted.
  --config PATH   Use a custom config.json path (default ./config.json).
  --cache PATH    Use a custom cache.json path (default ./cache.json).
  --version       Print the version.
  --help          Show this help.

Dashboard (XFEEDER_DASHBOARD_HOST, XFEEDER_DASHBOARD_PORT, XFEEDER_DASHBOARD_PASSWORD,
XFEEDER_DASHBOARD_PUBLIC_ORIGIN, XFEEDER_DASHBOARD_BASE_PATH=/xfeeder/dashboard below a path of
another site, XFEEDER_DASHBOARD_WORKER_CONTROL=off when the worker runs as its own service or
container, XFEEDER_DASHBOARD_LAYOUT=classic for the pages before 3.2):
  --data-dir DIR  Directory with config.json, .env and cache.json (default .).";

struct Options {
    config: PathBuf,
    cache: PathBuf,
    dry_run: bool,
    once: bool,
    check: bool,
    expert: bool,
    diagnostics: bool,
}

/// Process environment first, then `.env` next to the config (like dotenv).
fn env_flag(env: &config::Env, name: &str) -> bool {
    env.get(name).is_some_and(|v| v == "1")
}

pub async fn shutdown_signal() -> &'static str {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    let mut int = signal(SignalKind::interrupt()).expect("SIGINT handler");
    tokio::select! {
        _ = term.recv() => "SIGTERM",
        _ = int.recv() => "SIGINT",
    }
}

/// How many threads do the work: two, so that a large page holds up nobody.
/// Each keeps tables for the patterns it used (3 MB with 278 feeds).
fn threads(asked: Option<String>) -> usize {
    let asked = asked.and_then(|n| n.trim().parse().ok());
    asked.filter(|n| (1..=16).contains(n)).unwrap_or(2)
}

/// glibc has a heap for every thread, and after the first large piece that is
/// given back it cuts the next ones out of them, where what lies above keeps
/// them from the system. Feeds are such pieces: the worker held 107 MB where
/// the release, made with musl, holds 54. With one heap, and everything from
/// 128 KB straight from the system, it holds 62, for 4 % more CPU time.
/// (`docs/rust-notes/memory.md`)
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_memory_back() {
    const LIMIT: libc::c_int = 128 << 10;
    // glibc's own variables have the last word.
    if std::env::var_os("GLIBC_TUNABLES").is_some() {
        return;
    }
    for (name, setting, value) in [
        ("MALLOC_ARENA_MAX", libc::M_ARENA_MAX, 1),
        ("MALLOC_MMAP_THRESHOLD_", libc::M_MMAP_THRESHOLD, LIMIT),
        ("MALLOC_TRIM_THRESHOLD_", libc::M_TRIM_THRESHOLD, LIMIT),
    ] {
        if std::env::var_os(name).is_none() {
            unsafe { libc::mallopt(setting, value) };
        }
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn give_memory_back() {}

fn main() -> ExitCode {
    give_memory_back();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Commands with a `--help` of their own.
    let preview = matches!(
        args.first().map(String::as_str),
        Some("preview" | "rerender" | "steam-tokens")
    );
    if !preview && args.iter().any(|a| a == "--help" || a == "-h") {
        crate::out!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        crate::out!("xfeeder {VERSION}");
        return ExitCode::SUCCESS;
    }
    if args.first().map(String::as_str) == Some("health") {
        let config = match args.get(1..).unwrap_or_default() {
            [] => "./config.json",
            [flag, path] if flag == "--config" => path,
            _ => {
                crate::err!("Usage: xfeeder health [--config PATH]");
                return ExitCode::from(2);
            }
        };
        return match alive::health(std::path::Path::new(config)) {
            Ok(line) => {
                crate::out!("{line}");
                ExitCode::SUCCESS
            }
            Err(problem) => {
                crate::out!("{problem}");
                ExitCode::FAILURE
            }
        };
    }
    if args.first().map(String::as_str) == Some("steam-tokens") {
        return steam_tokens::run(&args[1..]);
    }
    update::hand_over(&args);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads(std::env::var("XFEEDER_THREADS").ok()))
        .enable_all()
        .build()
        .expect("tokio runtime");
    if preview {
        let command = args.remove(0);
        if command == "rerender" {
            return runtime.block_on(rerender::run(args));
        }
        return runtime.block_on(preview::run(args));
    }
    if args.first().map(String::as_str) == Some("update") {
        args.remove(0);
        return runtime.block_on(run_update(args));
    }
    if args.first().map(String::as_str) == Some("dashboard") {
        args.remove(0);
        return again_or(runtime.block_on(run_dashboard(args)));
    }
    if args.first().map(String::as_str) == Some("run") {
        args.remove(0);
    }
    let mut options = Options {
        config: PathBuf::from("./config.json"),
        cache: PathBuf::from("./cache.json"),
        dry_run: false,
        once: false,
        check: false,
        expert: false,
        diagnostics: false,
    };
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--dry-run" => options.dry_run = true,
            "--once" => options.once = true,
            "--check-config" => options.check = true,
            "--debug-expert" => options.expert = true,
            "--config" | "--cache" => match iter.next() {
                Some(value) if arg == "--config" => options.config = PathBuf::from(value),
                Some(value) => options.cache = PathBuf::from(value),
                None => {
                    crate::err!("{arg} requires a path");
                    return ExitCode::from(2);
                }
            },
            other => {
                crate::err!("Unknown argument: {other}\n\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let env = config::env_for(&options.config);
    options.dry_run |= env_flag(&env, "XFEEDER_DRY_RUN");
    options.once |= env_flag(&env, "XFEEDER_RUN_ONCE");
    options.expert |= env_flag(&env, "XFEEDER_DEBUG_EXPERT");
    options.diagnostics = env_flag(&env, "XFEEDER_DIAGNOSTICS");
    again_or(runtime.block_on(run_worker(options)))
}

/// The end of the program, unless it begins again as another one.
fn again_or(code: ExitCode) -> ExitCode {
    if !update::again() {
        return code;
    }
    let error = update::begin_again();
    crate::err!("[Update] cannot start again: {error}");
    ExitCode::FAILURE
}

/// `xfeeder update`: what the page "Update" of the dashboard does.
async fn run_update(args: Vec<String>) -> ExitCode {
    let mut order = update::make::Order::default();
    let (mut data, mut look) = (PathBuf::from("."), false);
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "main" | "beta" => order.branch = update::Branch::named(&arg),
            "back" => order.back = true,
            "--check" => look = true,
            // (By the dashboard, which goes on as the new program, too.)
            "--for-dashboard" => order.dashboard = true,
            "--data-dir" => match iter.next() {
                Some(folder) => data = PathBuf::from(folder),
                None => {
                    crate::err!("--data-dir requires a path");
                    return ExitCode::from(2);
                }
            },
            other => {
                crate::err!("Unknown argument: {other}\n\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let data = config::absolute(&data);
    let own = update::Build::own();
    if look {
        let config = config::load(&data.join("config.json")).ok();
        if let Some(config) = &config {
            app::apply_settings(config);
        }
        let chosen = config.map(|config| update::Branch::chosen(&config.root));
        let branch = order.branch.or(chosen).unwrap_or_default();
        return match update::news::look(branch, &own).await {
            Ok(news) => {
                crate::out!("This is {}. {}:", own.shown(), branch.name());
                match news.same {
                    true => crate::out!("the same."),
                    false => crate::out!("{}, {}", news.build.shown(), news.at),
                }
                for change in &news.changes {
                    crate::out!("- {change}");
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                crate::err!("[Update] {}", diag::sanitize_text(&error));
                ExitCode::FAILURE
            }
        };
    }
    match update::make::make(&data, &order).await {
        Ok(Some(build)) => {
            crate::out!(
                "XFeeder {} is there. What runs goes on with it within seconds; \
                 `xfeeder update back` takes it back.",
                build.shown()
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            crate::out!("XFeeder {} is the newest one.", own.shown());
            ExitCode::SUCCESS
        }
        Err(problem) => {
            let detail = diag::sanitize_text(&problem.detail);
            crate::err!(
                "[Update] {:?}: {detail}\nNothing has changed.",
                problem.kind
            );
            ExitCode::FAILURE
        }
    }
}

async fn run_dashboard(args: Vec<String>) -> ExitCode {
    let mut data_dir = PathBuf::from(".");
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match (arg.as_str(), iter.next()) {
            ("--data-dir", Some(dir)) => data_dir = PathBuf::from(dir),
            _ => {
                crate::err!("{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let data_dir = config::absolute(&data_dir);
    let data = data_dir.clone();
    let env = config::env_for(&data_dir.join("config.json"));
    let var = |name: &str| {
        env.get(name)
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let options = dashboard::Options {
        host: Some(var("XFEEDER_DASHBOARD_HOST"))
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "127.0.0.1".into()),
        port: var("XFEEDER_DASHBOARD_PORT").parse().unwrap_or(3000),
        data_dir,
        public_origin: var("XFEEDER_DASHBOARD_PUBLIC_ORIGIN"),
        base_path: var("XFEEDER_DASHBOARD_BASE_PATH"),
        password: var("XFEEDER_DASHBOARD_PASSWORD"),
        session_ttl_hours: var("XFEEDER_DASHBOARD_SESSION_TTL_HOURS").parse().ok(),
        worker_control: !matches!(
            var("XFEEDER_DASHBOARD_WORKER_CONTROL")
                .to_lowercase()
                .as_str(),
            "off" | "false" | "0" | "no"
        ),
        classic: var("XFEEDER_DASHBOARD_LAYOUT").eq_ignore_ascii_case("classic"),
    };
    let served = dashboard::serve(options).await;
    // (An address that is taken says nothing against a new program either.)
    update::ended(&data, update::Role::Dashboard, false);
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            crate::err!("[Dashboard] {}", diag::sanitize_text(&error));
            ExitCode::FAILURE
        }
    }
}

/// How long a worker waits for the lock of another one: one that was killed
/// may keep it for a moment, until the system has closed its files.
const LOCK_PATIENCE: Duration = Duration::from_secs(2);

/// Takes an exclusive `flock` on `<cache>.lock` for the life of the worker.
/// Works across processes and containers sharing the directory. A file
/// system without locks gives a warning, not a failure.
fn lock_cache(cache: &std::path::Path) -> Result<Option<std::fs::File>, String> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    let path = std::path::PathBuf::from(format!("{}.lock", cache.display()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let asked = std::time::Instant::now();
    let error = loop {
        // SAFETY: plain syscall on a descriptor owned by `file`.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(file));
        }
        let error = std::io::Error::last_os_error();
        let taken = error.raw_os_error() == Some(libc::EWOULDBLOCK);
        if !taken || asked.elapsed() >= LOCK_PATIENCE {
            break error;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    match error.raw_os_error() {
        Some(libc::EWOULDBLOCK) => Err(format!(
            "another XFeeder worker is already using {} (lock {}); stop it first",
            cache.display(),
            path.display()
        )),
        _ => {
            crate::err!(
                "[Startup Warning] cannot lock {}: {error}; not checking for a second worker",
                path.display()
            );
            Ok(None)
        }
    }
}

async fn run_worker(options: Options) -> ExitCode {
    diag::set_expert(options.expert);
    let queue = !options.once && !options.check;
    if queue {
        telemetry::enable();
    }
    let modes: Vec<&str> = [
        (options.dry_run, "dry-run"),
        (options.once, "once"),
        (options.check, "check-config"),
        (options.expert, "debug-expert"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    crate::out!(
        "XFeeder v{VERSION} started{}.",
        if modes.is_empty() {
            String::new()
        } else {
            format!(" ({})", modes.join(", "))
        }
    );

    if options.check {
        return match config::load(&options.config) {
            Ok(config) => {
                crate::out!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "channels": config.channels.len(),
                        "warnings": config::check(&options.config, &config),
                        "dryRun": options.dry_run,
                        "configPath": options.config,
                        "cachePath": options.cache,
                    }))
                    .unwrap_or_default()
                );
                ExitCode::SUCCESS
            }
            Err(error) => {
                crate::err!("[Startup Error] {}", diag::sanitize_text(&error));
                ExitCode::FAILURE
            }
        };
    }
    let data = config::absolute(&options.config);
    let data = data.parent().unwrap_or(&data).to_path_buf();
    // One worker per cache: a second one (another service, a dashboard Start
    // in a second container) would overwrite the first one's history.
    let _worker_lock = if options.dry_run {
        None
    } else {
        match lock_cache(&options.cache) {
            Ok(lock) => lock,
            Err(message) => {
                crate::err!("[Startup Error] {message}");
                update::ended(&data, update::Role::Worker, false);
                return ExitCode::FAILURE;
            }
        }
    };

    let app = match app::App::start(
        &options.config,
        &options.cache,
        options.dry_run,
        options.expert,
        queue,
    ) {
        Ok(app) => app,
        Err(error) => {
            crate::err!("[Startup Error] {}", diag::sanitize_text(&error));
            return ExitCode::FAILURE;
        }
    };
    if !options.dry_run && stopper::enabled(&app.config().root) {
        stopper::watch(&options.cache);
        app.leave_stoppers_alone(&options.cache);
    }
    let diagnostics_task = match diagnostics::Options::from_settings(
        app.config().settings(),
        &app.base,
        options.diagnostics,
    ) {
        Some(diag_options) => match diagnostics::init(diag_options) {
            Ok(()) => Some(tokio::spawn(async {
                let mut tick = tokio::time::interval(Duration::from_secs(60));
                loop {
                    tick.tick().await;
                    let _ = tokio::task::spawn_blocking(diagnostics::sample_process).await;
                }
            })),
            Err(error) => {
                crate::error!("Diagnostics", "Not started: {error}");
                None
            }
        },
        None => None,
    };
    diag::expert(
        "app.start",
        json!({ "dryRun": options.dry_run, "autostart": queue, "once": options.once }),
    );

    if options.once {
        let run = app.run_once();
        tokio::pin!(run);
        let result = tokio::select! {
            result = &mut run => result,
            signal = shutdown_signal() => {
                crate::out!("\n[Shutdown] {signal}: saving state and exiting...");
                app.begin_stop();
                // A post on its way gets the time to be answered; a second
                // signal ends the wait.
                let grace = Duration::from_millis(http::net().config().shutdown_grace_ms);
                tokio::select! {
                    result = &mut run => result,
                    _ = async {
                        tokio::select! {
                            () = tokio::time::sleep(grace) => {}
                            _ = shutdown_signal() => {}
                        }
                    } => {
                        app.cancel.cancel();
                        run.await
                    }
                }
            }
        };
        if !app.stopping() {
            deliver::settle_pictures().await;
        }
        scrapling::close().await;
        app.flush().await;
        if let Some(task) = &diagnostics_task {
            task.abort();
        }
        diag::expert(
            "app.shutdown",
            json!({ "dryRun": options.dry_run, "once": true }),
        );
        diagnostics::flush();
        return match result {
            Ok((checked, total)) => {
                crate::out!("[Once] Completed {checked}/{total} channels.");
                update::ended(&data, update::Role::Worker, true);
                ExitCode::SUCCESS
            }
            Err(error) => {
                crate::err!("[Startup Error] {error:?}");
                ExitCode::FAILURE
            }
        };
    }

    alive::round();
    let systemd = alive::Systemd::from_env().map(Arc::new);
    if let Some(systemd) = &systemd {
        systemd.say("READY=1");
        tokio::spawn(systemd.clone().run());
    }
    let publisher = Arc::new(telemetry::Publisher::new(
        options.config.clone(),
        hex::encode(rand::random::<[u8; 16]>()),
    ));
    let telemetry_task = {
        let app = app.clone();
        let publisher = publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tick.tick().await;
                if app.stopping() {
                    break;
                }
                app.refresh();
                let config = app.config();
                let minutes = state::feeds_save_minutes(&config.root);
                if let Err(error) = app.state.save_feeds_if_due(minutes).await {
                    crate::error!("Cache", "{error}");
                }
                let ready = !app.stopping() && app.state.usable() && !config.channels.is_empty();
                // `Settings.SkipUnchangedTelemetry` (on unless `false`).
                let skip = crate::js::get(
                    crate::js::get(&config.root, "Settings"),
                    "SkipUnchangedTelemetry",
                ) != &json!(false);
                drop(config);
                let publisher = publisher.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    sent::save_if_due();
                    publisher.publish(ready, false, skip)
                })
                .await;
            }
        })
    };
    let signal_task = {
        let app = app.clone();
        tokio::spawn(async move {
            let signal = shutdown_signal().await;
            crate::out!("\n[Shutdown] {signal}: saving state and exiting...");
            if let Some(systemd) = &systemd {
                systemd.say("STOPPING=1");
            }
            app.begin_stop();
            // A second signal forces immediate cancellation.
            let _ = shutdown_signal().await;
            app.cancel.cancel();
        })
    };

    if queue {
        tokio::spawn(pics_live::run(app.stop.clone()));
    }
    {
        let (app, data) = (app.clone(), data.clone());
        tokio::spawn(async move {
            update::attend(data, update::Role::Worker).await;
            crate::out!("\n[Update] Another program is to run: saving state and starting again...");
            update::set_again();
            app.begin_stop();
        });
    }
    app::run_queue(app.clone(), Duration::from_secs(30)).await;
    let unsafe_state = !app.state.usable();
    app.begin_stop();
    telemetry_task.abort();
    signal_task.abort();
    http::net().begin_shutdown();
    scrapling::close().await;
    app.flush().await;
    steam_pics::flush().await;
    diag::expert("app.shutdown", json!({ "dryRun": options.dry_run }));
    if let Some(task) = &diagnostics_task {
        task.abort();
    }
    diagnostics::flush();
    let _ = tokio::task::spawn_blocking(move || {
        publisher.publish(false, true, false);
        publisher.retire();
    })
    .await;
    update::ended(&data, update::Role::Worker, false);
    if unsafe_state {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Tests that set up the process-wide stores (`clearance`, `sent`) run one
/// at a time; `App::new` initializes both.
#[cfg(test)]
pub(crate) static GLOBAL_STORES: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod lock_tests {
    #[test]
    fn a_second_worker_on_the_same_cache_is_refused() {
        let dir = std::env::temp_dir().join(format!("xfeeder-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("cache.json");
        let first = super::lock_cache(&cache).unwrap();
        assert!(first.is_some());
        let second = super::lock_cache(&cache);
        assert!(
            second
                .as_ref()
                .is_err_and(|e| e.contains("another XFeeder worker")),
            "{second:?}"
        );
        // Free again while the next one waits for it.
        let ends = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(first);
        });
        assert!(super::lock_cache(&cache).unwrap().is_some());
        ends.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn threads_for_the_work() {
        for (asked, threads) in [(None, 2), (Some("1"), 1), (Some(" 4 "), 4)] {
            assert_eq!(super::threads(asked.map(String::from)), threads);
        }
        for odd in ["", "0", "-1", "many", "17"] {
            assert_eq!(super::threads(Some(odd.into())), 2, "{odd}");
        }
    }
}
