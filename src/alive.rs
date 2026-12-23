//! Whether the worker gets on, told to systemd and to who asks
//! (`xfeeder health`, for Docker and monitors).
//!
//! A unit with `Type=notify` and `WatchdogSec=` (deploy/systemd) hears
//! `READY=1` once the worker has started, a line for `systemctl status`, and
//! `WATCHDOG=1` as long as it gets on. When that stays away, systemd starts
//! the service again. It stays away when no thread runs any more, when the
//! scheduler stands still, or when channels are being checked and for half an
//! hour nothing at all has happened: no request, no answer, no post.
//!
//! Without such a unit there is no `NOTIFY_SOCKET`, and nothing is said.
//! `xfeeder health` reads what the worker writes next to `config.json` every
//! few seconds (`telemetry.rs`), so it can run in the same container.
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::Value;

/// No check takes this long without a single event.
const STUCK_MS: u64 = 30 * 60_000;
/// The scheduler looks for due channels at least every 30 s.
const STILL_MS: u64 = 10 * 60_000;
/// How often the line for `systemctl status` is made anew, at least.
const EVERY: Duration = Duration::from_secs(30);

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// When something happened last, and when the scheduler went round last: in
/// milliseconds since `START`.
static LAST_EVENT: AtomicU64 = AtomicU64::new(0);
static LAST_ROUND: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    START.elapsed().as_millis() as u64
}

/// Something happened (`diag::expert`).
pub fn event(name: &str) {
    if !name.starts_with("queue.") {
        LAST_EVENT.store(now(), Ordering::Relaxed);
    }
}

/// The scheduler looks for due channels.
pub fn round() {
    LAST_ROUND.store(now(), Ordering::Relaxed);
}

/// What is wrong, when the worker does not get on.
fn stuck(now: u64, checking: u64, last_event: u64, last_round: u64) -> Option<String> {
    let minutes = |since: u64| now.saturating_sub(since) / 60_000;
    if now.saturating_sub(last_round) > STILL_MS {
        Some(format!(
            "the scheduler has stood still for {} min",
            minutes(last_round)
        ))
    } else if checking > 0 && now.saturating_sub(last_event) > STUCK_MS {
        Some(format!(
            "{checking} channels are being checked and nothing has happened for {} min",
            minutes(last_event)
        ))
    } else {
        None
    }
}

/// What is wrong with this worker now, if anything.
pub fn problem() -> Option<String> {
    let last = |at: &AtomicU64| at.load(Ordering::Relaxed);
    let (checking, _) = crate::telemetry::status();
    stuck(now(), checking, last(&LAST_EVENT), last(&LAST_ROUND))
}

/// How old the worker's last word may be; it writes every four seconds.
const SILENT_S: i64 = 60;

/// `xfeeder health`: how the worker of this `config.json` is, in a line.
pub fn health(config: &Path) -> Result<String, String> {
    let path = crate::telemetry::runtime_path(config);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("no worker runs (no {})", path.display()))?;
    let said: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let at = said["updatedAt"].as_str().unwrap_or("");
    let age = chrono::DateTime::parse_from_rfc3339(at)
        .map(|at| (chrono::Utc::now() - at.to_utc()).num_seconds())
        .map_err(|_| "the worker's file has no time".to_string())?;
    if age > SILENT_S {
        return Err(format!("the worker has said nothing for {age} s"));
    }
    if let Some(problem) = said["problem"].as_str() {
        return Err(problem.to_string());
    }
    if said["workerReady"] != serde_json::json!(true) {
        return Err("the worker is stopping, has no channels or cannot save its state".into());
    }
    let status = said["status"].as_str().unwrap_or("");
    Ok(format!("ok: {status}").trim_end_matches([':', ' ']).into())
}

pub struct Systemd {
    socket: UnixDatagram,
    to: SocketAddr,
    /// `WatchdogSec=`, when the unit has it.
    watchdog: Option<Duration>,
}

impl Systemd {
    /// When systemd wants to hear from this process.
    pub fn from_env() -> Option<Self> {
        let var = |name: &str| std::env::var(name).ok();
        let for_us = var("WATCHDOG_PID")
            .and_then(|pid| pid.parse().ok())
            .is_none_or(|pid: u32| pid == std::process::id());
        let watchdog = var("WATCHDOG_USEC")
            .and_then(|usec| usec.parse().ok())
            .filter(|&usec: &u64| usec > 0 && for_us)
            .map(Duration::from_micros);
        Self::to(&var("NOTIFY_SOCKET")?, watchdog)
    }

    fn to(address: &str, watchdog: Option<Duration>) -> Option<Self> {
        #[cfg(target_os = "linux")]
        let abstract_name = address.strip_prefix('@').and_then(|name| {
            use std::os::linux::net::SocketAddrExt;
            SocketAddr::from_abstract_name(name).ok()
        });
        #[cfg(not(target_os = "linux"))]
        let abstract_name = None;
        let to = match abstract_name {
            Some(name) => name,
            None => SocketAddr::from_pathname(address).ok()?,
        };
        let socket = UnixDatagram::unbound().ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(Self {
            socket,
            to,
            watchdog,
        })
    }

    /// Never fails: a service manager that does not listen is no reason to
    /// stop.
    pub fn say(&self, message: &str) {
        let _ = self.socket.send_to_addr(message.as_bytes(), &self.to);
    }

    /// Tells systemd how things are until the process ends.
    pub async fn run(self: Arc<Self>) {
        let half = self.watchdog.map_or(EVERY, |watchdog| watchdog / 2);
        let every = half.clamp(Duration::from_millis(100), EVERY);
        let mut told = false;
        loop {
            let problem = problem();
            match &problem {
                None => {
                    let (_, status) = crate::telemetry::status();
                    self.say(&format!("WATCHDOG=1\nSTATUS={status}"));
                }
                Some(problem) => self.say(&format!("STATUS=Stuck: {problem}")),
            }
            if let Some(problem) = problem.filter(|_| !std::mem::replace(&mut told, true)) {
                crate::error!(
                    "Watchdog",
                    "The worker does not get on: {problem}. With WatchdogSec= in the unit systemd starts it again"
                );
            }
            tokio::time::sleep(every).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_worker_is_stuck() {
        let minute = 60_000;
        assert_eq!(stuck(5 * minute, 2, 0, 0), None);
        // Nothing to do for a day is no problem.
        assert_eq!(stuck(1440 * minute, 0, 0, 1439 * minute), None);
        // A long check in which something happens now and then.
        assert_eq!(stuck(300 * minute, 1, 280 * minute, 300 * minute), None);
        let said = stuck(300 * minute, 2, 260 * minute, 300 * minute).unwrap();
        assert!(
            said.starts_with("2 channels") && said.ends_with("40 min"),
            "{said}"
        );
        let said = stuck(300 * minute, 0, 300 * minute, 280 * minute).unwrap();
        assert!(said.contains("stood still for 20 min"), "{said}");
    }

    #[test]
    fn health_of_a_worker() {
        let dir = std::env::temp_dir().join(format!("xfeeder-health-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        let file = crate::telemetry::runtime_path(&config);
        std::fs::remove_file(&file).ok();
        assert!(health(&config).unwrap_err().starts_with("no worker runs"));
        let of = |seconds: i64, more: Value| {
            let at = chrono::Utc::now() - chrono::Duration::seconds(seconds);
            let mut said = serde_json::json!({
                "updatedAt": crate::text::iso(at), "workerReady": true, "status": "2 channels" });
            for (key, value) in more.as_object().unwrap() {
                said[key] = value.clone();
            }
            std::fs::write(&file, said.to_string()).unwrap();
            health(&config)
        };
        let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        assert_eq!(of(4, json("{}")).unwrap(), "ok: 2 channels");
        assert!(of(90, json("{}")).unwrap_err().contains("nothing for 9"));
        assert_eq!(
            of(4, json(r#"{"problem":"it hangs"}"#)).unwrap_err(),
            "it hangs"
        );
        assert!(of(4, json(r#"{"workerReady":false}"#)).is_err());
        assert!(of(4, json(r#"{"updatedAt":null}"#)).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn systemd_hears_from_the_worker() {
        let dir = std::env::temp_dir().join(format!("xfeeder-notify-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notify");
        std::fs::remove_file(&path).ok();
        let systemd = UnixDatagram::bind(&path).unwrap();
        systemd
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let heard = || {
            let mut buffer = [0u8; 1024];
            let length = systemd.recv(&mut buffer).unwrap();
            String::from_utf8(buffer[..length].to_vec()).unwrap()
        };
        let watchdog = Some(Duration::from_millis(200));
        let worker = Systemd::to(path.to_str().unwrap(), watchdog).unwrap();
        worker.say("READY=1");
        assert_eq!(heard(), "READY=1");
        let task = tokio::spawn(Arc::new(worker).run());
        tokio::time::sleep(Duration::from_millis(150)).await;
        let said = heard();
        assert!(said.starts_with("WATCHDOG=1\nSTATUS="), "{said}");
        assert!(
            heard().starts_with("WATCHDOG=1"),
            "again after half the time"
        );
        task.abort();
        // Nobody listens, or not at a real address.
        std::fs::remove_dir_all(&dir).ok();
        Systemd::to(path.to_str().unwrap(), None)
            .unwrap()
            .say("READY=1");
        assert!(Systemd::to("@xfeeder-test", None).is_some());
    }
}
