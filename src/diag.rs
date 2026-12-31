//! Secret-safe logging. Every message that can contain a URL or provider text
//! passes through `sanitize_text` before it reaches stdout/journald.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde_json::Value;
use url::Url;

static EXPERT: AtomicBool = AtomicBool::new(false);
static LOGS: AtomicBool = AtomicBool::new(true);

/// In-process event capture for `xfeeder preview`: timings of one fetch.
static CAPTURE: Mutex<Option<Vec<(String, Value)>>> = Mutex::new(None);
static CAPTURING: AtomicBool = AtomicBool::new(false);

pub fn capture_start() {
    *CAPTURE.lock().expect("capture lock") = Some(Vec::new());
    CAPTURING.store(true, Ordering::Relaxed);
}

pub fn capture_take() -> Vec<(String, Value)> {
    CAPTURE
        .lock()
        .expect("capture lock")
        .as_mut()
        .map(std::mem::take)
        .unwrap_or_default()
}

pub fn capturing() -> bool {
    CAPTURING.load(Ordering::Relaxed)
}

pub fn captured(event: &str, details: &Value) {
    if capturing()
        && let Some(events) = CAPTURE.lock().expect("capture lock").as_mut()
    {
        events.push((event.to_string(), details.clone()));
    }
}

pub fn set_expert(enabled: bool) {
    EXPERT.store(enabled, Ordering::Relaxed);
}

pub fn expert_enabled() -> bool {
    EXPERT.load(Ordering::Relaxed)
}

/// `Settings.Logs`: verbose informational output. Warnings and errors are
/// always printed.
pub fn set_verbose(enabled: bool) {
    LOGS.store(enabled, Ordering::Relaxed);
}

pub fn verbose() -> bool {
    LOGS.load(Ordering::Relaxed) || expert_enabled()
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

const SENSITIVE_QUERY: &str =
    r"(?i)(token|secret|password|auth|key|signature|sig|credential|cookie|sess(ion|id)|jwt)";

/// Short names that are one only as they are.
const SECRET_QUERY: [&str; 4] = ["sid", "code", "pass", "pwd"];

/// Names that only look like it: whose entries, or what is searched for.
const HARMLESS_QUERY: [&str; 4] = ["author", "authors", "keyword", "keywords"];

pub fn sanitize_url(input: &str) -> String {
    static TRAIL: OnceLock<Regex> = OnceLock::new();
    static QUERY: OnceLock<Regex> = OnceLock::new();
    static BOT: OnceLock<Regex> = OnceLock::new();
    static HOOK: OnceLock<Regex> = OnceLock::new();
    static BOT_RAW: OnceLock<Regex> = OnceLock::new();
    static HOOK_RAW: OnceLock<Regex> = OnceLock::new();
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let trailing = re(&TRAIL, r"[),.;]+$")
        .find(input)
        .map_or("", |m| m.as_str());
    let candidate = &input[..input.len() - trailing.len()];
    if let Ok(mut parsed) = Url::parse(candidate) {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        let query = re(&QUERY, SENSITIVE_QUERY);
        // The address of a Steam wishlist that is not public.
        let shared = parsed.path().contains("wishlist");
        if parsed.query().is_some() {
            let pairs: Vec<(String, String)> = parsed
                .query_pairs()
                .map(|(key, value)| {
                    let one_of = |names: &[&str]| names.iter().any(|k| key.eq_ignore_ascii_case(k));
                    let secret = one_of(&SECRET_QUERY) || key == "st" && shared;
                    let value = if secret || query.is_match(&key) && !one_of(&HARMLESS_QUERY) {
                        "[REDACTED]".to_string()
                    } else if key == "input_json" {
                        // What Steam's Web API is asked.
                        re(&TOKEN, r#"("\w*token"\s*:\s*")[^"]*"#)
                            .replace_all(&value, "${1}[REDACTED]")
                            .into_owned()
                    } else {
                        value.into_owned()
                    };
                    (key.into_owned(), value)
                })
                .collect();
            if pairs.iter().any(|(_, value)| value.contains("[REDACTED]")) {
                parsed.query_pairs_mut().clear().extend_pairs(pairs);
            }
        }
        let path = parsed.path().to_string();
        let path = re(&BOT, r"(?i)/bot[^/]+/").replace(&path, "/bot[REDACTED]/");
        let path = re(&HOOK, r"(?i)(/webhooks/[0-9]+/)[^/]+").replace(&path, "${1}[REDACTED]");
        // Slack keeps the secret in the path, Mattermost in a 26-character
        // id, n8n and Home Assistant after /webhook/.
        static SLACK: OnceLock<Regex> = OnceLock::new();
        static HOOKS: OnceLock<Regex> = OnceLock::new();
        let path = if parsed
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("hooks.slack.com"))
        {
            re(&SLACK, r"^(/[^/]+/).+$").replace(&path, "${1}[REDACTED]")
        } else {
            path
        };
        let path = re(
            &HOOKS,
            r"(?i)(/hooks/)[a-z0-9]{26}(?-u:\b)|(/webhook(?:-test)?/)[^/]+",
        )
        .replace_all(&path, |caps: &regex::Captures| {
            format!(
                "{}[REDACTED]",
                caps.get(1)
                    .or_else(|| caps.get(2))
                    .map_or("", |m| m.as_str())
            )
        });
        parsed.set_path(&path);
        return format!("{parsed}{trailing}");
    }
    let value =
        re(&BOT_RAW, r"(?i)(bot[0-9]+:)[A-Za-z0-9_-]{20,}").replace_all(input, "${1}[REDACTED]");
    re(&HOOK_RAW, r"(?i)(/webhooks/[0-9]+/)[^/?\s]+")
        .replace_all(&value, "${1}[REDACTED]")
        .into_owned()
}

pub fn sanitize_text(value: &str) -> String {
    static URLS: OnceLock<Regex> = OnceLock::new();
    static BEARER: OnceLock<Regex> = OnceLock::new();
    static BOT: OnceLock<Regex> = OnceLock::new();
    static TG: OnceLock<Regex> = OnceLock::new();
    static KV: OnceLock<Regex> = OnceLock::new();
    let text = re(&URLS, r#"(?i)https?://[^\s<>"'`]+"#)
        .replace_all(value, |caps: &regex::Captures| sanitize_url(&caps[0]));
    let text = re(&BEARER, r"(?i)(?-u:\b)Bearer\s+[A-Za-z0-9._~+/=-]+")
        .replace_all(&text, "Bearer [REDACTED]");
    let text = re(&BOT, r"(?i)(?-u:\b)(bot[0-9]+:)[A-Za-z0-9_-]{20,}")
        .replace_all(&text, "${1}[REDACTED]");
    static GITHUB: OnceLock<Regex> = OnceLock::new();
    let text = re(
        &GITHUB,
        r"(?-u:\b)(?:github_pat_|gh[pousr]_)[A-Za-z0-9_]{20,}",
    )
    .replace_all(&text, "[REDACTED GITHUB TOKEN]");
    let text = re(&TG, r"(?-u:\b)[0-9]{6,}:[A-Za-z0-9_-]{20,}(?-u:\b)")
        .replace_all(&text, "[REDACTED TELEGRAM TOKEN]");
    re(
        &KV,
        r"(?i)((?:token|secret|password|cookie|authorization|api[_-]?key)\s*[:=]\s*)[^\s,;]+",
    )
    .replace_all(&text, "${1}[REDACTED]")
    .into_owned()
}

/// Recursively redact a JSON value for diagnostics.
pub fn sanitize_value(value: &Value, key: &str, depth: usize) -> Value {
    static KEY: OnceLock<Regex> = OnceLock::new();
    if re(
        &KEY,
        r"(?i)(token|secret|password|cookie|authorization|credential|api[_-]?key|webhook)",
    )
    .is_match(key)
    {
        return Value::String("[REDACTED]".into());
    }
    match value {
        Value::String(text) => {
            let lower = key.to_ascii_lowercase();
            if lower.contains("url") || lower.contains("uri") || lower.contains("href") {
                Value::String(sanitize_url(text))
            } else {
                Value::String(sanitize_text(text))
            }
        }
        Value::Array(items) if depth < 6 => Value::Array(
            items
                .iter()
                .take(50)
                .map(|item| sanitize_value(item, "", depth + 1))
                .collect(),
        ),
        Value::Object(map) if depth < 6 => Value::Object(
            map.iter()
                .take(100)
                .map(|(child, item)| (child.clone(), sanitize_value(item, child, depth + 1)))
                .collect(),
        ),
        Value::Array(_) | Value::Object(_) => Value::String("[Max depth]".into()),
        other => other.clone(),
    }
}

pub fn emit(level: &str, scope: &str, message: &str, details: Option<&Value>) {
    let recording = crate::diagnostics::enabled();
    if level == "info" && !verbose() && !recording {
        return;
    }
    let message = sanitize_text(message).replace(['\r', '\n'], " ");
    if recording {
        crate::diagnostics::record(
            "log",
            serde_json::json!({ "level": level, "scope": scope, "message": message }),
        );
    }
    if level == "info" && !verbose() {
        return;
    }
    let line = match details {
        Some(details) => format!(
            "[{scope}][{level}] {message} {}",
            sanitize_value(details, "", 0)
        ),
        None => format!("[{scope}][{level}] {message}"),
    };
    if level == "info" {
        crate::out!("{line}");
    } else {
        crate::err!("{line}");
    }
}

/// Expert diagnostics: structured, redacted, only with `--debug-expert`.
pub fn expert(event: &str, details: Value) {
    crate::alive::event(event);
    crate::telemetry::observe(event, &details);
    captured(event, &details);
    let recording = crate::diagnostics::enabled();
    if !expert_enabled() && !recording {
        return;
    }
    let sanitized = sanitize_value(&details, "", 0);
    if recording {
        crate::diagnostics::record(event, sanitized.clone());
    }
    if !expert_enabled() {
        return;
    }
    let mut payload = serde_json::Map::new();
    payload.insert(
        "time".into(),
        Value::String(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
    );
    payload.insert("event".into(), Value::String(event.into()));
    if let Value::Object(map) = sanitized {
        payload.extend(map);
    }
    crate::out!("[Expert] {}", Value::Object(payload));
}

/// Print a line. A log that cannot be written (the disk under it is full, the
/// reader of the pipe is gone) must not end the worker, as `println!` does.
/// (Tests keep `println!`: it is what the test runner captures.)
#[cfg_attr(test, allow(clippy::print_stdout, clippy::print_stderr))]
pub fn print(line: std::fmt::Arguments<'_>, error: bool) {
    #[cfg(test)]
    if error {
        eprintln!("{line}");
    } else {
        println!("{line}");
    }
    #[cfg(not(test))]
    {
        use std::io::Write;
        let _ = if error {
            writeln!(std::io::stderr().lock(), "{line}")
        } else {
            writeln!(std::io::stdout().lock(), "{line}")
        };
    }
}

/// `println!` that never panics.
#[macro_export]
macro_rules! out {
    ($($arg:tt)*) => { $crate::diag::print(format_args!($($arg)*), false) };
}
/// `eprintln!` that never panics.
#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => { $crate::diag::print(format_args!($($arg)*), true) };
}
#[macro_export]
macro_rules! info {
    ($scope:expr, $($arg:tt)*) => { $crate::diag::emit("info", $scope, &format!($($arg)*), None) };
}
#[macro_export]
macro_rules! warn {
    ($scope:expr, $($arg:tt)*) => { $crate::diag::emit("warn", $scope, &format!($($arg)*), None) };
}
#[macro_export]
macro_rules! error {
    ($scope:expr, $($arg:tt)*) => { $crate::diag::emit("error", $scope, &format!($($arg)*), None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_webhooks_and_bot_tokens() {
        assert_eq!(
            sanitize_url("https://discord.com/api/webhooks/123/abcDEF?wait=true"),
            "https://discord.com/api/webhooks/123/[REDACTED]?wait=true"
        );
        assert_eq!(
            sanitize_url("https://api.telegram.org/bot123:ABCdefghijklmnopqrstuvwx/sendMessage"),
            "https://api.telegram.org/bot[REDACTED]/sendMessage"
        );
        assert_eq!(
            sanitize_url("https://x.io/feed?token=abc&a=1"),
            "https://x.io/feed?token=%5BREDACTED%5D&a=1"
        );
        let search = "https://x.io/api?author=Qwen&keyword=rust";
        assert_eq!(sanitize_url(search), search);
        assert!(!sanitize_url("https://x.io/api?auth=Qwen&key=rust").contains("Qwen"));
        for name in ["sessionid", "SID", "jwt", "code", "PHPSESSID"] {
            let shown = sanitize_url(&format!("https://x.io/feed?{name}=Qwen&side=a&codec=b"));
            assert!(!shown.contains("Qwen"), "{shown}");
            assert!(shown.ends_with("&side=a&codec=b"), "{shown}");
        }
        assert_eq!(
            sanitize_text("password=hunter2 ok"),
            "password=[REDACTED] ok"
        );
        assert_eq!(
            sanitize_url("https://hooks.slack.com/services/T0001/B0001/abcdefSECRET"),
            "https://hooks.slack.com/services/[REDACTED]"
        );
        assert_eq!(
            sanitize_url("https://chat.example.com/hooks/abcdefghijklmnopqrstuvwxyz"),
            "https://chat.example.com/hooks/[REDACTED]"
        );
        assert_eq!(
            sanitize_url("https://n8n.example.com/webhook/7c1e-secret?x=1"),
            "https://n8n.example.com/webhook/[REDACTED]?x=1"
        );
        assert_eq!(
            sanitize_url("https://ha.example.com/api/webhook/xfeeder-secret"),
            "https://ha.example.com/api/webhook/[REDACTED]"
        );
        assert_eq!(
            sanitize_url("https://example.com/blog/hooks/feed.xml"),
            "https://example.com/blog/hooks/feed.xml"
        );
    }
}
