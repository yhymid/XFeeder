//! Server-rendered dashboard UI: plain HTML pages and form posts, no
//! JavaScript. Every page is built here from the same config, `.env`,
//! activity and diagnostics files the JSON API reads.
//!
//! Mutating requests are POST forms; they are accepted only from the same
//! origin (checked by the caller) and carry the config revision they were
//! rendered from, so a concurrent edit is never overwritten.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::Response;
use serde_json::{Map, Value, json};

use super::{
    Server, VERSION, config_check, network_runtime, new_warnings, public_metrics, read_activity,
    read_json, read_text, replace_secret, reserved_secret, revision, runtime_channels,
    secret_status, structured_activity, validation, worker_ready, write_private,
};
use crate::config;
use crate::diag::sanitize_text;
use crate::feed_store::Keep;
use crate::js;

const STYLES: &str = include_str!("styles.css");
const FAVICON: &str = include_str!("favicon.svg");
/// The styles of [`super::simple::places`], which every page has.
pub(super) const NAV_STYLES: &str = "<link rel=\"stylesheet\" href=\"/nav.css\">";
/// Channel keys edited through dedicated form fields.
pub(super) const FEED_KEYS: [&str; 4] = ["RSS", "Feeds", "URLs", "Sources"];
const HANDLED: [&str; 11] = [
    "Label",
    "RSS",
    "Feeds",
    "URLs",
    "Sources",
    "Webhook",
    "Thread",
    "TimeChecker",
    "RequestSend",
    "FirstRunSend",
    "DigestFrom",
];

/// Under which name and picture a channel posts on Discord: key, field.
const SENDER: [(&str, &str); 2] = [("Username", "username"), ("AvatarUrl", "avatar_url")];

/// Channel switches the form shows: key, field, label.
const SWITCHES: [(&str, &str, &str); 6] = [
    ("Silent", "silent", "Silent posts"),
    ("OgImage", "og_image", "Picture from the article page"),
    ("FullText", "full_text", "Text from the article page"),
    ("FoldText", "fold_text", "Long texts unfold"),
    (
        "YouTubePlayer",
        "youtube_player",
        "YouTube videos play in Discord",
    ),
    (
        "AudioPlayer",
        "audio_player",
        "Podcast episodes play in Discord",
    ),
];

/// Switches of the whole installation the settings page shows: key, field,
/// default, label.
const GLOBAL_SWITCHES: [(&str, &str, bool, &str); 20] = [
    (
        "TidyPosts",
        "tidy_posts",
        true,
        "Leave out lines and links that only lead back to the article",
    ),
    (
        "ParagraphGaps",
        "paragraph_gaps",
        true,
        "An empty line between the paragraphs of an article",
    ),
    (
        "PostSubject",
        "post_subject",
        true,
        "Name the game or the repository a post is about",
    ),
    (
        "DropBrokenImages",
        "drop_broken",
        true,
        "Take pictures Discord could not load out of the post",
    ),
    (
        "PostVideos",
        "post_videos",
        true,
        "Play an entry's video in its Discord post",
    ),
    (
        "HideAdultPictures",
        "hide_adult",
        true,
        "Blur pictures that a feed marks as adult until somebody presses them",
    ),
    (
        "FindFeeds",
        "find_feeds",
        true,
        "Find the feed of a web page, and read it without the page",
    ),
    (
        "QuickRecovery",
        "quick_recovery",
        true,
        "Look sooner whether a feed that was down for hours is back",
    ),
    (
        "RoundTimes",
        "round_times",
        true,
        "Check right after the full and half hours at which a feed publishes",
    ),
    (
        "OvertakeSlow",
        "overtake_slow",
        true,
        "Go on with the other channels while one waits for a slow site",
    ),
    (
        "ShareFeeds",
        "share_feeds",
        true,
        "Ask for a feed of several channels once",
    ),
    (
        "HonestUserAgent",
        "own_name",
        true,
        "Where a site refuses the browser's name, ask once more as XFeeder",
    ),
    (
        "MovedEntries",
        "moved_entries",
        true,
        "Know a feed's entries again when the site changes their addresses",
    ),
    (
        "SkipOldEntries",
        "skip_old_entries",
        true,
        "Leave out old entries that come in when a feed gets longer",
    ),
    (
        "OncePerChannel",
        "once_per_channel",
        true,
        "Post an entry once when two feeds of a channel have it",
    ),
    (
        "GiveawayStarts",
        "giveaway_starts",
        true,
        "Post an announced free game again when it can be claimed",
    ),
    (
        "OnTime",
        "on_time",
        true,
        "Post a free game and a sale on Steam in the second they begin",
    ),
    (
        "SendJournal",
        "send_journal",
        true,
        "Note each post before it goes out, so that a crash cannot repeat it",
    ),
    (
        "RetryUnconfirmed",
        "retry_unconfirmed",
        false,
        "Post again when no answer came (it can then be there twice)",
    ),
    (
        "SkipCrashingFeeds",
        "skip_crashing_feeds",
        true,
        "Leave a feed alone for some hours when XFeeder itself stopped at it",
    ),
];

/// Request data the pages need.
pub(super) struct Req<'a> {
    pub method: &'a Method,
    pub path: &'a str,
    pub query: &'a HashMap<String, String>,
    pub form: HashMap<String, String>,
    pub headers: &'a HeaderMap,
    pub authorized: bool,
    pub auth_required: bool,
    /// Without the simple pages (`XFEEDER_DASHBOARD_LAYOUT=classic`).
    pub classic: bool,
    /// Same-origin check for form posts passed.
    pub can_post: bool,
}

impl Req<'_> {
    pub fn q(&self, key: &str) -> &str {
        self.query.get(key).map_or("", String::as_str)
    }
    pub fn f(&self, key: &str) -> &str {
        self.form.get(key).map_or("", String::as_str)
    }
    fn checked(&self, key: &str) -> bool {
        self.form.contains_key(key)
    }
    /// The language that was chosen here, otherwise that of the browser
    /// (without the simple pages: English, as before there were any).
    pub fn lang(&self) -> super::i18n::Lang {
        let chosen = super::i18n::cookie(self.headers, super::i18n::COOKIE);
        match self.classic && chosen.is_none() {
            true => super::i18n::Lang::En,
            false => super::i18n::from_headers(self.headers),
        }
    }
}

pub(super) fn parse_form(body: &str) -> HashMap<String, String> {
    url::form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect()
}

// ------------------------------------------------------------- primitives --

/// HTML-escape text for element content and quoted attributes.
pub(super) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn enc(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

pub(super) fn html(status: StatusCode, body: String) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body))
        .expect("response")
}

pub(super) fn asset(mime: &'static str, body: &'static str) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=300")
        .body(Body::from(body))
        .expect("response")
}

/// POST-redirect-GET with a one-line notice.
pub(super) fn redirect(to: &str, notice: &str, error: bool) -> Response {
    let mut location = to.to_string();
    if !notice.is_empty() {
        location.push(if to.contains('?') { '&' } else { '?' });
        let _ = write!(
            location,
            "{}={}",
            if error { "error" } else { "ok" },
            enc(notice)
        );
    }
    Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(header::LOCATION, location)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::empty())
        .expect("response")
}

pub(super) fn redirect_with_cookie(to: &str, cookie: &str) -> Response {
    Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(header::LOCATION, to)
        .header(header::SET_COOKIE, cookie)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::empty())
        .expect("response")
}

const NAV: [(&str, &str); 8] = [
    ("/", "Overview"),
    ("/channels", "Channels"),
    ("/posts", "Posts"),
    ("/activity", "Activity"),
    ("/logs", "Logs"),
    ("/diagnostics", "Diagnostics"),
    ("/settings", "Settings"),
    ("/advanced", "Advanced"),
];

/// What a page of this file is called where there is a simple one with its
/// name, as the list of the Developer section calls it.
fn called<'a>(req: &Req, name: &'a str) -> &'a str {
    match name {
        _ if req.classic => name,
        "Channels" => "Full settings of channels",
        "Posts" => "Rebuild posts",
        "Settings" => "Full settings",
        "Advanced" => "Files",
        _ => name,
    }
}

fn layout(req: &Req, title: &str, body: &str, refresh: Option<u32>) -> String {
    let title = called(req, title);
    let mut out = String::new();
    let _ = write!(
        out,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{} · XFeeder</title><link rel=\"stylesheet\" href=\"/styles.css\">\
         <link rel=\"icon\" href=\"/favicon.svg\">",
        esc(title)
    );
    if let Some(seconds) = refresh {
        let _ = write!(out, "<meta http-equiv=\"refresh\" content=\"{seconds}\">");
    }
    if !req.classic {
        out.push_str(NAV_STYLES);
    }
    out.push_str("</head><body><header>");
    out.push_str(match req.classic {
        true => "<a class=\"brand\" href=\"/\">XFeeder</a>",
        false => "<a class=\"back\" href=\"/developer\">Developer</a>",
    });
    let lang = req.lang();
    // Language switch: the current page in the other language (without
    // the one-time ok/error notice).
    let mut query: Vec<String> = req
        .query
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "ok" | "error"))
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect();
    query.sort();
    let back = enc(&if query.is_empty() {
        req.path.to_string()
    } else {
        format!("{}?{}", req.path, query.join("&"))
    });
    if req.classic {
        let _ = write!(
            out,
            "<span class=\"lang\" aria-label=\"Language\">{}</span>",
            [("en", "EN"), ("pl", "PL")]
                .iter()
                .map(|(code, label)| if *code == lang.code() {
                    format!("<strong>{label}</strong>")
                } else {
                    format!(
                        "<a href=\"/lang?to={code}&amp;back={back}\" lang=\"{code}\">{label}</a>"
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ")
        );
    }
    if req.authorized {
        out.push_str("<nav>");
        for (href, label) in NAV {
            let path = req.path.strip_prefix("/dev").unwrap_or(req.path);
            let active = if href == "/" {
                matches!(path, "/" | "/overview")
            } else {
                path.starts_with(href)
            };
            let _ = write!(
                out,
                "<a href=\"{href}\"{}>{}</a>",
                if active { " aria-current=\"page\"" } else { "" },
                called(req, label)
            );
        }
        out.push_str("</nav>");
        if req.auth_required && req.classic {
            out.push_str(
                "<form method=\"post\" action=\"/logout\" class=\"inline\"><button class=\"link\">Log out</button></form>",
            );
        }
    }
    out.push_str("</header><main>");
    for (key, class) in [("ok", "notice ok"), ("error", "notice error")] {
        let text = req.q(key);
        if !text.is_empty() {
            let _ = write!(
                out,
                "<p class=\"{class}\" role=\"status\">{}</p>",
                esc(&text.chars().take(400).collect::<String>())
            );
        }
    }
    // Every table sits in a framed box that scrolls sideways on narrow screens.
    let body = body
        .replace("<table>", "<div class=\"table\"><table>")
        .replace("</table>", "</table></div>");
    let _ = write!(out, "<h1>{}</h1>{body}</main>", esc(title));
    out.push_str("</body></html>");
    if !req.classic {
        out = with_technical_links(out);
    }
    if lang == super::i18n::Lang::Pl {
        out = super::i18n::to_polish(&out);
    }
    if !req.classic && req.authorized {
        // (After all that: these have their own words and addresses.)
        let places = format!("<body class=\"technical\">{}", super::simple::places(req));
        out = out.replacen("<body>", &places, 1);
    }
    out
}

/// The links between the pages of this file, where they are now.
fn with_technical_links(mut page: String) -> String {
    for (from, to) in MOVED {
        for end in ["\"", "?"] {
            if from == "/" && end == "?" {
                continue;
            }
            let (from, to) = (format!("href=\"{from}{end}"), format!("href=\"{to}{end}"));
            page = page.replace(&from, &to);
        }
    }
    // (Forms that filter; those that change something have other addresses.)
    let filters = "method=\"get\" action=\"/posts\"";
    page.replace(filters, "method=\"get\" action=\"/dev/posts\"")
}

fn page(req: &Req, status: StatusCode, title: &str, body: &str) -> Response {
    html(status, layout(req, title, body, None))
}

fn list(items: &[String], class: &str) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = format!("<ul class=\"{class}\">");
    for item in items {
        let _ = write!(out, "<li>{}</li>", esc(item));
    }
    out.push_str("</ul>");
    out
}

pub(super) fn hidden(name: &str, value: &str) -> String {
    format!(
        "<input type=\"hidden\" name=\"{}\" value=\"{}\">",
        esc(name),
        esc(value)
    )
}

fn text_input(label: &str, name: &str, value: &str, hint: &str, kind: &str) -> String {
    format!(
        "<label>{}<input type=\"{kind}\" name=\"{}\" value=\"{}\"{}>{}</label>",
        esc(label),
        esc(name),
        esc(value),
        if kind == "number" { " min=\"0\"" } else { "" },
        if hint.is_empty() {
            String::new()
        } else {
            format!("<small>{}</small>", esc(hint))
        }
    )
}

fn textarea(label: &str, name: &str, value: &str, rows: u32, hint: &str) -> String {
    format!(
        "<label>{}<textarea name=\"{}\" rows=\"{rows}\" spellcheck=\"false\">{}</textarea>{}</label>",
        esc(label),
        esc(name),
        esc(value),
        if hint.is_empty() {
            String::new()
        } else {
            format!("<small>{}</small>", esc(hint))
        }
    )
}

fn checkbox(label: &str, name: &str, checked: bool) -> String {
    format!(
        "<label class=\"check\"><input type=\"checkbox\" name=\"{}\" value=\"1\"{}> {}</label>",
        esc(name),
        if checked { " checked" } else { "" },
        esc(label)
    )
}

fn select(label: &str, name: &str, options: &[(&str, &str)], chosen: &str, hint: &str) -> String {
    let options: String = options
        .iter()
        .map(|(value, text)| {
            let selected = if *value == chosen { " selected" } else { "" };
            format!("<option value=\"{value}\"{selected}>{}</option>", esc(text))
        })
        .collect();
    format!(
        "<label>{}<select name=\"{}\">{options}</select><small>{}</small></label>",
        esc(label),
        esc(name),
        esc(hint)
    )
}

fn ms(value: f64) -> String {
    if value >= 60_000.0 {
        format!("{:.1} min", value / 60_000.0)
    } else if value >= 1000.0 {
        format!("{:.1} s", value / 1000.0)
    } else {
        format!("{value:.0} ms")
    }
}

fn ago(time: &str) -> String {
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(time) else {
        return "–".into();
    };
    let secs = (chrono::Utc::now().timestamp_millis() - at.timestamp_millis()) / 1000;
    match secs {
        s if s <= -172_800 => format!("in {} days", -s / 86_400),
        s if s <= -5400 => format!("in {} h", -s / 3600),
        s if s <= -60 => format!("in {} min", -s / 60),
        s if s < 0 => "just now".into(),
        s if s < 90 => format!("{s} s ago"),
        s if s < 5400 => format!("{} min ago", s / 60),
        s if s < 172_800 => format!("{} h ago", s / 3600),
        s => format!("{} days ago", s / 86_400),
    }
}

// ------------------------------------------------------------ config I/O --

pub(super) struct Problems {
    pub(super) errors: Vec<String>,
    warnings: Vec<String>,
}

pub(super) fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other
                    .get("message")
                    .and_then(Value::as_str)
                    .map_or_else(|| other.to_string(), str::to_string),
            })
            .collect(),
        _ => Vec::new(),
    }
}

impl Problems {
    /// What `validation` found.
    fn of(result: &Value) -> Self {
        let mut errors = strings(&result["errors"]);
        if result["runtimeSupported"] == json!(false) {
            errors.extend(result["issues"].as_array().into_iter().flatten().map(|i| {
                format!(
                    "{}: {}",
                    js::to_string(&i["path"]),
                    js::to_string(&i["message"])
                )
            }));
        }
        Self {
            errors,
            warnings: strings(&result["warnings"]),
        }
    }
}

impl Server {
    fn problems(&self, next: &Value) -> Problems {
        Problems::of(&validation(next, &self.paths.env))
    }

    /// The same of a config that is to be saved, the warnings only as far as
    /// `original` does not have them already.
    fn new_problems(&self, next: &Value, original: &str) -> Problems {
        let result = validation(next, &self.paths.env);
        Problems {
            warnings: strings(&json!(new_warnings(&result, original, &self.paths.env))),
            ..Problems::of(&result)
        }
    }

    /// Validate and write; `Err` carries what to show the user.
    pub(super) fn store(&self, next: &Value, original: &str, accept: bool) -> Result<(), Problems> {
        let problems = self.new_problems(next, original);
        if !problems.errors.is_empty() || (!problems.warnings.is_empty() && !accept) {
            return Err(problems);
        }
        let mut text = format!(
            "{}\n",
            serde_json::to_string_pretty(next).unwrap_or_default()
        );
        if original.contains("\r\n") {
            text = text.replace('\n', "\r\n");
        }
        let failed = |error: String| Problems {
            errors: vec![error],
            warnings: Vec::new(),
        };
        // Two forms sent at the same moment: the second one does not know
        // what the first one changed.
        let _alone = self.alone();
        if read_text(&self.paths.config) != original {
            let text = "config.json was changed at the same moment. Look at it and save again.";
            return Err(failed(text.into()));
        }
        // One step back is always available: config.json.bak.
        if !original.is_empty() {
            let _ = write_private(&self.paths.config.with_extension("json.bak"), original);
        }
        write_private(&self.paths.config, &text).map_err(|e| failed(sanitize_text(&e.to_string())))
    }

    /// Nobody else writes config.json while this is held.
    pub(super) fn alone(&self) -> std::sync::MutexGuard<'_, ()> {
        let writing = self.writing.lock();
        writing.unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn diagnostics_dir(&self, config: &Value) -> PathBuf {
        let base = self.paths.config.parent().unwrap_or(Path::new("."));
        let shape = config::runtime_shape(config).unwrap_or_else(|_| json!({}));
        crate::diagnostics::Options::from_settings(js::get(&shape, "Settings"), base, true)
            .map_or_else(|| base.join("diagnostics"), |o| o.dir)
    }
}

fn problems_html(problems: &Problems, accept_hint: bool) -> String {
    let mut out = String::new();
    if !problems.errors.is_empty() {
        let _ = write!(
            out,
            "<div class=\"notice error\"><strong>Not saved, configuration errors:</strong>{}</div>",
            list(&problems.errors, "")
        );
    }
    if !problems.warnings.is_empty() {
        let _ = write!(
            out,
            "<div class=\"notice warn\"><strong>Warnings:</strong>{}{}</div>",
            list(&problems.warnings, ""),
            if accept_hint && problems.errors.is_empty() {
                "<p>Tick “Save despite warnings” to save anyway.</p>"
            } else {
                ""
            }
        );
    }
    out
}

fn stale(req: &Req, rev: &str) -> bool {
    req.f("rev") != rev
}

const STALE: &str =
    "The configuration changed on disk since this page was opened. Reload and try again.";

// ----------------------------------------------------------------- router --

pub(super) async fn handle(server: &Server, req: &Req<'_>) -> Response {
    match (req.method, req.path) {
        (&Method::GET, "/styles.css") => return asset("text/css; charset=utf-8", STYLES),
        (&Method::GET, "/favicon.svg") => return asset("image/svg+xml", FAVICON),
        (&Method::GET, path) if super::simple::asset(path).is_some() => {
            return super::simple::asset(path).expect("just looked");
        }
        // A display preference, not a state change: allowed before login.
        (&Method::GET, "/lang") => {
            let lang = if req.q("to") == "pl" { "pl" } else { "en" };
            let cookie = format!(
                "{}={lang}; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000",
                super::i18n::COOKIE
            );
            return redirect_with_cookie(super::i18n::safe_back(req.q("back")), &cookie);
        }
        _ => {}
    }
    let post = *req.method == Method::POST;
    if post && !req.can_post {
        if !req.classic {
            return super::simple::from_elsewhere(req);
        }
        return page(
            req,
            StatusCode::FORBIDDEN,
            "Forbidden",
            "<p>Form posts are accepted only from this dashboard (same origin).</p>",
        );
    }
    match (post, req.path) {
        (false, "/login") => return login_page(req, ""),
        (true, "/login") => return login(server, req),
        (true, "/logout") => {
            let cookie = server.auth.logout(req.headers);
            return redirect_with_cookie("/login", &cookie);
        }
        _ => {}
    }
    if !req.authorized {
        return redirect("/login", "", false);
    }
    if req.classic {
        return technical(server, req).await;
    }
    if let Some(response) = super::simple::handle(server, req).await {
        return response;
    }
    let mut response = technical(server, req).await;
    // Their forms lead back to addresses that are the simple pages' now.
    if let Some(to) = response.headers().get(header::LOCATION)
        && let Ok(to) = to.to_str()
        && let Ok(to) = header::HeaderValue::from_str(&technical_address(to))
    {
        response.headers_mut().insert(header::LOCATION, to);
    }
    response
}

/// The pages of this file whose address is that of a simple page, too.
const MOVED: [(&str, &str); 4] = [
    ("/", "/dev/overview"),
    ("/channels", "/dev/channels"),
    ("/posts", "/dev/posts"),
    ("/settings", "/dev/settings"),
];

/// Where a page of this file is when there are simple ones.
fn technical_address(to: &str) -> String {
    let (path, query) = to.split_at(to.find(['?', '#']).unwrap_or(to.len()));
    let moved = MOVED.iter().find(|(from, _)| *from == path);
    format!("{}{query}", moved.map_or(path, |(_, to)| to))
}

/// The pages for somebody who runs a server: all of the dashboard before the
/// simple pages, and its Developer section since.
async fn technical(server: &Server, req: &Req<'_>) -> Response {
    let post = *req.method == Method::POST;
    let moved = MOVED.iter().find(|(_, to)| *to == req.path);
    match (post, moved.map_or(req.path, |(from, _)| from)) {
        (false, "/") => overview(server, req).await,
        (true, "/worker") => worker(server, req).await,
        (false, "/channels") => channels(server, req).await,
        (false, "/channels/edit") => channel_edit(server, req),
        (true, "/channels/save") => channel_save(server, req),
        (false, "/channels/delete") => channel_delete_confirm(server, req),
        (true, "/channels/delete") => channel_delete(server, req),
        (true, "/config/remove-section") => remove_section(server, req),
        (true, "/channels/duplicate") => channel_duplicate(server, req),
        (true, "/channels/pause") => channel_pause(server, req),
        (false, "/channels/opml") => channels_opml(server),
        (true, "/channels/import-opml") => channels_import_opml(server, req),
        (false, "/activity") => activity(server, req),
        (false, "/channel") => channel_page(server, req).await,
        (false, "/channel/history") => channel_history_page(server, req),
        (true, "/channel/forget") => channel_forget(server, req),
        (true, "/channel/check") => channel_check(server, req),
        (false, "/logs") => logs_page(req).await,
        (false, "/feed") => feed_page(server, req),
        (true, "/feed/test") => feed_test(server, req).await,
        (true, "/feed/enable") => feed_enable(server, req),
        (false, "/posts") => posts_page(server, req),
        (true, "/posts/rerender") => post_rerender(server, req).await,
        (false, "/diagnostics") => diagnostics(server, req),
        (false, "/settings") => settings(server, req, None),
        (true, "/settings/general") => settings_general(server, req),
        (true, "/settings/network") => settings_network(server, req),
        (true, "/settings/features") => settings_features(server, req),
        (true, "/settings/clearance-forget") => clearance_forget(server, req),
        (true, "/settings/secret") => settings_secret(server, req),
        (false, "/advanced") => advanced(server, req, None, None),
        (true, "/advanced") => advanced_save(server, req),
        (true, "/advanced/env") => env_save(server, req),
        _ if !req.classic => super::simple::not_found(req),
        _ => page(
            req,
            StatusCode::NOT_FOUND,
            "Not found",
            "<p><a href=\"/\">Back to the overview</a></p>",
        ),
    }
}

// ------------------------------------------------------------------ login --

fn login_page(req: &Req, error: &str) -> Response {
    if !req.auth_required || req.authorized {
        return redirect("/", "", false);
    }
    if !req.classic {
        return super::simple::login(req, error);
    }
    let body = format!(
        "{}<form method=\"post\" action=\"/login\" class=\"card narrow\">\
         <label>Dashboard password<input type=\"password\" name=\"password\" autocomplete=\"current-password\" required autofocus></label>\
         <button>Log in</button></form>",
        if error.is_empty() {
            String::new()
        } else {
            format!("<p class=\"notice error\">{}</p>", esc(error))
        }
    );
    page(
        req,
        if error.is_empty() {
            StatusCode::OK
        } else {
            StatusCode::UNAUTHORIZED
        },
        "Log in",
        &body,
    )
}

fn login(server: &Server, req: &Req) -> Response {
    if server.auth.reserve_login(req.headers) > 0 {
        return login_page(req, "Too many login attempts. Try again in a minute.");
    }
    let Some(cookies) = server.auth.login(req.f("password"), req.headers) else {
        return login_page(req, "Invalid dashboard password.");
    };
    let mut response = redirect("/", "", false);
    for cookie in cookies {
        let cookie = cookie.parse().expect("a cookie");
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

// --------------------------------------------------------------- overview --

/// Telemetry stores channels and feeds as the first 16 hex characters of
/// their SHA-256; the dashboard has the config, so it can name them again.
fn pseudonym(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(text.as_bytes()))[..16].to_string()
}

/// `channel:<id>` / `feed:<id>` → channel label / short feed URL.
fn activity_names(config: &Value) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for channel in runtime_channels(config) {
        let label = channel.label();
        names.insert(format!("channel:{}", pseudonym(&label)), label);
        for url in &channel.feeds {
            names.insert(format!("feed:{}", pseudonym(url)), short_url(url));
        }
    }
    names
}

/// `host/path` without the scheme, shortened in the middle.
fn short_url(url: &str) -> String {
    let text = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 60 {
        text.to_string()
    } else {
        format!(
            "{}…{}",
            chars[..30].iter().collect::<String>(),
            chars[chars.len() - 25..].iter().collect::<String>()
        )
    }
}

/// Delivery key (as in cache.json / sent.json) → channel label. The key
/// covers the resolved webhook, so `${VAR}` values from `.env` are needed.
pub(super) fn channel_labels(server: &Server, config: &Value) -> HashMap<String, String> {
    let channels = config::load(&server.paths.config)
        .map(|c| c.channels)
        .unwrap_or_else(|_| runtime_channels(config));
    let mut labels = HashMap::new();
    for channel in channels {
        if let Some(legacy) = &channel.legacy_cache_key {
            labels.insert(legacy.clone(), channel.label());
        }
        labels.insert(channel.cache_key.clone(), channel.label());
    }
    labels
}

// ------------------------------------------------------------------- logs --

/// systemd unit of the worker (`XFEEDER_SERVICE_UNIT`, default `xfeeder`).
fn service_unit() -> String {
    std::env::var("XFEEDER_SERVICE_UNIT")
        .ok()
        .filter(|u| {
            !u.is_empty()
                && u.len() <= 64
                && u.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c))
        })
        .unwrap_or_else(|| "xfeeder".into())
}

struct LogLine {
    at: i64,
    level: &'static str,
    text: String,
}

/// Last `lines` journal messages of the worker unit, newest first, with
/// secrets redacted. Needs read access to the journal (group adm or
/// systemd-journal); no sudo.
async fn read_journal(unit: &str, lines: usize) -> Result<Vec<LogLine>, String> {
    let child = tokio::process::Command::new("journalctl")
        .args([
            "-u",
            unit,
            "-n",
            &lines.to_string(),
            "--no-pager",
            "-o",
            "json",
        ])
        .args(["--output-fields=MESSAGE,PRIORITY"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), child)
        .await
        .map_err(|_| "journalctl took longer than 10 s.".to_string())?
        .map_err(|e| format!("Cannot run journalctl: {e}"))?;
    if !output.status.success() {
        return Err(sanitize_text(
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    let mut out: Vec<LogLine> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|entry| {
            let text = entry["MESSAGE"].as_str()?.to_string();
            let at = entry["__REALTIME_TIMESTAMP"]
                .as_str()
                .and_then(|t| t.parse::<i64>().ok())
                .unwrap_or(0)
                / 1000;
            let lower = text.to_ascii_lowercase();
            let priority = entry["PRIORITY"]
                .as_str()
                .and_then(|p| p.parse::<u8>().ok())
                .unwrap_or(6);
            let level = if priority <= 3 || lower.contains("][error]") || lower.contains("panicked")
            {
                "error"
            } else if priority == 4 || lower.contains("][warn]") {
                "warning"
            } else {
                "info"
            };
            Some(LogLine {
                at,
                level,
                text: sanitize_text(&text),
            })
        })
        .collect();
    out.reverse();
    Ok(out)
}

async fn logs_page(req: &Req<'_>) -> Response {
    let unit = service_unit();
    let level = req.q("level");
    let query = req.q("q").trim().to_lowercase();
    let lines = req
        .q("lines")
        .parse::<usize>()
        .unwrap_or(500)
        .clamp(50, 5000);
    let mut body = String::new();
    let pill = |label: &str, value: &str| {
        format!(
            "<a class=\"pill{}\" href=\"/logs?level={}&amp;q={}&amp;lines={lines}\">{}</a>",
            if level == value { " on" } else { "" },
            esc(&enc(value)),
            esc(&enc(&query)),
            esc(label)
        )
    };
    let _ = write!(
        body,
        "<form method=\"get\" action=\"/logs\" class=\"row filters\">{}{}{}\
         <input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"Search\" aria-label=\"Search\">{}\
         <select name=\"lines\" aria-label=\"Lines\">{}</select><button>Show</button></form>",
        pill("All", ""),
        pill("Warnings and errors", "warning"),
        pill("Errors", "error"),
        esc(&query),
        hidden("level", level),
        [200, 500, 2000, 5000]
            .iter()
            .map(|n| format!(
                "<option value=\"{n}\"{}>{n} lines</option>",
                if *n == lines { " selected" } else { "" }
            ))
            .collect::<String>(),
    );
    match read_journal(&unit, lines).await {
        Err(message) => {
            let _ = write!(
                body,
                "<p class=\"notice warn\">The journal of <code>{}</code> cannot be read: {}</p><p class=\"muted\">The dashboard user needs read access to the journal (group adm or systemd-journal). A worker started from this dashboard logs to its own output instead.</p>",
                esc(&unit),
                esc(&message)
            );
        }
        Ok(entries) => {
            let shown: Vec<&LogLine> = entries
                .iter()
                .filter(|l| match level {
                    "error" => l.level == "error",
                    "warning" => l.level != "info",
                    _ => true,
                })
                .filter(|l| query.is_empty() || l.text.to_lowercase().contains(&query))
                .collect();
            let _ = write!(
                body,
                "<p class=\"muted\">{} of the last {} lines of <code>journalctl -u {}</code>, newest first. Secrets are redacted.</p>",
                shown.len(),
                entries.len(),
                esc(&unit)
            );
            if shown.is_empty() {
                body.push_str("<p class=\"muted\">Nothing matches.</p>");
            } else {
                body.push_str("<table class=\"logs\"><thead><tr><th>Time</th><th>Level</th><th>Message</th></tr></thead><tbody>");
                for line in shown {
                    let time = chrono::DateTime::from_timestamp_millis(line.at)
                        .map(|d| {
                            d.with_timezone(&chrono::Local)
                                .format("%H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_default();
                    let full = chrono::DateTime::from_timestamp_millis(line.at)
                        .map(|d| d.to_rfc3339())
                        .unwrap_or_default();
                    let _ = write!(
                        body,
                        "<tr class=\"{}\"><td title=\"{}\">{}</td><td>{}</td><td class=\"msg\">{}</td></tr>",
                        if line.level == "info" { "" } else { line.level },
                        esc(&full),
                        esc(&time),
                        status_badge(if line.level == "info" {
                            "info"
                        } else {
                            line.level
                        }),
                        esc(&line.text)
                    );
                }
                body.push_str("</tbody></table>");
            }
        }
    }
    page(req, StatusCode::OK, "Logs", &body)
}

// ------------------------------------------------------------------ feeds --

fn ms_time(ms: u64) -> String {
    if ms == 0 {
        return "–".into();
    }
    chrono::DateTime::from_timestamp_millis(ms as i64).map_or("–".into(), |d| ago(&d.to_rfc3339()))
}

/// `steampics://` status from `steam_pics.json` (written by the worker after
/// each of Steam's answers); empty when the config has no such sources.
fn steam_status_html(server: &Server) -> String {
    let dir = server.paths.cache.parent().unwrap_or(Path::new("."));
    let data = read_json(&crate::steam_pics::state_path(dir));
    let Some(apps) = data["apps"].as_object().filter(|a| !a.is_empty()) else {
        return String::new();
    };
    let status = &data["status"];
    let live = &status["live"];
    let (mut login, mut token) = (0, 0);
    let mut hidden: Vec<String> = Vec::new();
    for (id, app) in apps {
        match app["mode"].as_str() {
            Some("login") => login += 1,
            Some("token") => token += 1,
            _ => {}
        }
        let depots = app["flat"]
            .as_object()
            .is_some_and(|f| f.keys().any(|k| k.starts_with("depots/")));
        if !depots {
            hidden.push(format!("{} ({id})", app["name"].as_str().unwrap_or("?")));
        }
    }
    // Every changing part is its own text node, so the Polish UI can
    // translate the fixed words around it.
    let mut rows = String::new();
    let mut row = |name: &str, value: String| {
        let _ = write!(rows, "<tr><th>{}</th><td>{}</td></tr>", esc(name), value);
    };
    let error = status["lastError"].as_str().filter(|e| !e.is_empty());
    let connected = live.is_object().then(|| live["connected"] == json!(true));
    // Steam itself was asked last, or SteamCMD.
    let itself = status["mode"] == json!("steam");
    let (class, state) = match (error, connected, itself) {
        (Some(_), _, true) => ("bad", "Steam does not answer"),
        (Some(_), _, false) => ("bad", "SteamCMD error"),
        (None, Some(true), true) => ("good", "live (changes within seconds)"),
        (None, Some(true), false) => ("good", "live (changes within seconds) + SteamCMD"),
        (None, Some(false), true) => ("bad", "every few minutes (live mode not connected)"),
        (None, Some(false), false) => ("bad", "SteamCMD only (live mode not connected)"),
        (None, None, true) => ("good", "Steam is asked every few minutes"),
        (None, None, false) => ("good", "SteamCMD every few minutes"),
    };
    row(
        "State",
        format!("<span class=\"{class}\">{}</span>", esc(state)),
    );
    row("Games", apps.len().to_string());
    row(
        "Read with",
        match (login, token) {
            (0, 0) => esc("anonymous Steam"),
            (_, 0) => format!("Steam account: {login}, anonymous: {}", apps.len() - login),
            _ => format!(
                "Steam account: {login}, access token: {token}, anonymous: {}",
                apps.len() - login - token
            ),
        },
    );
    row(
        "Without depots",
        if hidden.is_empty() {
            esc("none")
        } else {
            let more = hidden.len().saturating_sub(8);
            let mut list = format!(
                "<span>{}</span>",
                esc(&hidden
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "))
            );
            if more > 0 {
                let _ = write!(list, " <span>and {more} more</span>");
            }
            let _ = write!(
                list,
                " <small>{}</small>",
                esc("(no builds or branches for these; SteamPics.Tokens may show them)")
            );
            list
        },
    );
    row(
        if itself {
            "Steam's last answer"
        } else {
            "Last SteamCMD run"
        },
        esc(&status["savedAt"].as_str().map_or("–".into(), ago)),
    );
    if let Some(error) = error {
        row(
            "Last error",
            format!("<span class=\"bad\">{}</span>", esc(&sanitize_text(error))),
        );
    }
    if let Some(seconds) = status["loginBlockedForS"].as_u64() {
        row(
            "Steam login",
            format!(
                "<span class=\"bad\">failed; anonymous for {} more min</span>",
                seconds.div_ceil(60)
            ),
        );
    }
    if live.is_object() {
        if live["connected"] == json!(true) {
            row(
                "Live mode",
                format!("<span class=\"good\">{}</span>", esc("connected")),
            );
        } else {
            let mut cell = format!("<span class=\"bad\">{}</span>", esc("not connected"));
            if let Some(e) = live["error"].as_str().filter(|e| !e.is_empty()) {
                let _ = write!(cell, " <small>{}</small>", esc(&sanitize_text(e)));
            }
            row("Live mode", cell);
        }
        row(
            "Last poll",
            esc(&live["lastPollAt"].as_str().map_or("–".into(), ago)),
        );
        if let Some(n) = live["changeNumber"].as_u64() {
            row("Steam change number", n.to_string());
        }
        row(
            "Checks started by live mode",
            format!(
                "{} <small>{}</small>",
                live["wakes"].as_u64().unwrap_or(0),
                esc(&live["lastWakeAt"].as_str().map_or("–".into(), ago))
            ),
        );
    }
    format!(
        "<section><h2>{}</h2><table><tbody>{rows}</tbody></table></section>",
        esc("Steam builds (steampics://)")
    )
}

fn failing_feeds_html(server: &Server) -> String {
    let disable_after = crate::feed::disable_after(&read_json(&server.paths.config));
    let mut rows = String::new();
    // What was saved of a feed outlives its place in the config for a while.
    let used: Option<HashSet<String>> = config::load(&server.paths.config)
        .ok()
        .map(|config| config.channels.into_iter().flat_map(|c| c.feeds).collect());
    for (url, snapshot) in feed_snapshots(server, |_| Keep::Nothing) {
        if used.as_ref().is_some_and(|feeds| !feeds.contains(&url)) {
            continue;
        }
        let health = &snapshot["health"];
        let failures = health["consecutiveFailures"].as_u64().unwrap_or(0);
        let feedless = crate::feed::is_feedless(&snapshot);
        if failures == 0 && !feedless {
            continue;
        }
        let _ = write!(
            rows,
            "<tr><td><a href=\"/feed?url={}\">{}</a></td><td class=\"num\">{failures}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&enc(&url)),
            esc(&short_url(&url)),
            esc(&ms_time(health["lastFailureAt"].as_u64().unwrap_or(0))),
            esc(&ms_time(health["lastSuccessAt"].as_u64().unwrap_or(0))),
            esc(&if failures == 0 {
                NO_FEED.to_string()
            } else {
                circuit_state(health, disable_after)
            }),
        );
    }
    if rows.is_empty() {
        return String::new();
    }
    format!(
        "<section><h2>Feeds with problems</h2><table><thead><tr><th>Feed</th><th>Failures in a row</th><th>Last failure</th><th>Last success</th><th>State</th></tr></thead><tbody>{rows}</tbody></table></section>"
    )
}

const NO_FEED: &str = "A web page; no feed was found for it";

/// What the worker does with a failing feed: disabled
/// (`Settings.DisableAfterFailures`, only while that setting is on), paused
/// until a time, or retried at its next check.
fn circuit_state(health: &Value, disable_after: Option<u64>) -> String {
    let disabled = health["disabledAt"].as_u64().unwrap_or(0);
    let retry = health["nextRetryAt"].as_u64().unwrap_or(0);
    if disabled > 0 && disable_after.is_some() {
        "Disabled".into()
    } else if retry > chrono::Utc::now().timestamp_millis() as u64 {
        format!("Paused; asked again {}", ms_time(retry))
    } else {
        "Retried at the next check".into()
    }
}

fn feed_page(server: &Server, req: &Req) -> Response {
    let url = req.q("url").trim();
    if !(url.starts_with("https://") || url.starts_with("http://") || crate::rsshub::is_url(url)) {
        return page(
            req,
            StatusCode::NOT_FOUND,
            "Not found",
            "<p>Not an http(s) URL.</p>",
        );
    }
    let config = read_json(&server.paths.config);
    let snapshot = feed_snapshots(server, keep_of(Keep::Plain, [url]))
        .remove(url)
        .unwrap_or(Value::Null);
    let channels: Vec<config::Channel> = config::load(&server.paths.config)
        .map(|c| c.channels)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.feeds.iter().any(|f| f == url))
        .collect();
    let mut body = format!(
        "<p><a href=\"{0}\" rel=\"noreferrer\"><code>{1}</code></a></p>\
         <form method=\"post\" action=\"/feed/test\" class=\"inline\">{2}<button>Test now</button></form> \
         <small class=\"muted\">Downloads the feed now, as the worker would (browser, solver and proxy included). Nothing is sent or saved.</small>",
        esc(url),
        esc(url),
        hidden("url", url),
    );
    // A web page: the feed it led to.
    let found = &snapshot["feed"];
    let feed = found["url"].as_str().filter(|feed| *feed != url);
    if let Some(feed) = feed.filter(|feed| !feed.is_empty()) {
        let _ = write!(
            body,
            "<p>{} <a href=\"{2}\" rel=\"noreferrer\"><code>{2}</code></a> <small class=\"muted\">{1}</small></p>",
            esc("This is a web page; the feed read for it:"),
            esc(if crate::feed::page_feed(url).as_deref() == Some(feed) {
                "known from the page's address"
            } else if found["searched"] == json!(true) {
                "found by searching the page and the site"
            } else {
                "named by the page"
            }),
            esc(feed),
        );
    } else if crate::feed::is_feedless(&snapshot) {
        let _ = write!(
            body,
            "<p class=\"notice warn\"><strong>{}</strong> <span>{}</span> <small>{}</small></p>",
            esc(NO_FEED),
            esc(
                "Put the address of a feed in its place, or read the page with Settings.HtmlLists."
            ),
            esc(&format!(
                "Searched {}; again after a week.",
                ms_time(found["searchAt"].as_u64().unwrap_or(0))
            )),
        );
    }
    // Where it is used and how often it is checked.
    body.push_str("<h2>Channels</h2>");
    if channels.is_empty() {
        body.push_str("<p class=\"muted\">Not used by any channel.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Channel</th><th>Checked every</th><th>Why</th></tr></thead><tbody>");
        for channel in &channels {
            let (ms, why) = feed_interval(channel, &snapshot);
            let _ = write!(
                body,
                "<tr><td>{}</td><td>{} min</td><td>{}</td></tr>",
                esc(&channel.label()),
                minutes(ms),
                esc(why)
            );
        }
        body.push_str("</tbody></table>");
    }
    // Health and how it is fetched.
    let health = &snapshot["health"];
    let per_url = js::path(&config, &["Scrapling", "PerUrlConfig", url]);
    let browser = if per_url["enabled"] == json!(true) {
        "always (PerUrlConfig enabled)"
    } else if per_url["fallback"] == json!(true) {
        "only when blocked (PerUrlConfig fallback)"
    } else if per_url["enabled"] == json!(false) {
        "never (PerUrlConfig)"
    } else if js::path(&config, &["Scrapling", "AutoFallback"]) == &json!(false) {
        "never"
    } else {
        "only when blocked (AutoFallback)"
    };
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default();
    let clearance = read_json(
        &server
            .paths
            .config
            .parent()
            .unwrap_or(Path::new("."))
            .join("clearance.json"),
    )
    .get(&host)
    .map_or_else(
        || "none".to_string(),
        |c| {
            let saved = c["savedAt"].as_i64().unwrap_or(0) * 1000;
            let expires = c["expires"].as_i64().unwrap_or(0);
            let days = (expires - chrono::Utc::now().timestamp()) / 86_400;
            format!(
                "saved {}{}",
                ms_time(saved as u64),
                if expires > 0 {
                    format!(", valid for {days} more days")
                } else {
                    String::new()
                }
            )
        },
    );
    let disable_after = crate::feed::disable_after(&config);
    let failures = health["consecutiveFailures"].as_u64().unwrap_or(0);
    let state = if failures > 0 || health["disabledAt"].as_u64().unwrap_or(0) > 0 {
        circuit_state(health, disable_after)
    } else {
        "Fetched at every check".into()
    };
    let can_enable = (health["disabledAt"].as_u64().unwrap_or(0) > 0 && disable_after.is_some())
        || health["nextRetryAt"].as_u64().unwrap_or(0)
            > chrono::Utc::now().timestamp_millis() as u64;
    // A found feed's are kept with it.
    let validator = |name: &str| {
        [&snapshot[name], &snapshot["feed"][name]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|value| !value.is_empty())
            .unwrap_or("–")
    };
    let _ = write!(
        body,
        "<h2>State</h2><table><tbody>\
         <tr><td>Now</td><td>{}{}</td></tr>\
         <tr><td>Failures in a row</td><td>{}</td></tr>\
         <tr><td>Last failure</td><td>{}</td></tr>\
         <tr><td>Last success after a failure</td><td>{}</td></tr>\
         <tr><td>Browser (Scrapling)</td><td>{}</td></tr>\
         <tr><td>Saved Cloudflare clearance</td><td>{}</td></tr>\
         <tr><td>ETag / Last-Modified</td><td><code>{}</code> / <code>{}</code></td></tr>\
         </tbody></table>",
        esc(&state),
        if can_enable {
            format!(
                " <form method=\"post\" action=\"/feed/enable\" class=\"inline\">{}<button>Fetch again</button></form>",
                hidden("url", url)
            )
        } else {
            String::new()
        },
        failures,
        esc(&ms_time(health["lastFailureAt"].as_u64().unwrap_or(0))),
        esc(&ms_time(health["lastSuccessAt"].as_u64().unwrap_or(0))),
        esc(browser),
        esc(&clearance),
        esc(validator("etag")),
        esc(validator("lastModified")),
    );
    body.push_str("<h2>Last saved entries</h2>");
    let saved = snapshot["items"].as_array().map_or(&[][..], Vec::as_slice);
    body.push_str(&entries_table(saved, 5));
    let source = feed.filter(|feed| !feed.is_empty()).unwrap_or(url);
    let finished = crate::parsers::finish(source, saved.to_vec());
    body.push_str(&filtered_html(&channels, url, &finished));
    page(
        req,
        StatusCode::OK,
        &format!("Feed {}", short_url(url)),
        &body,
    )
}

fn entries_table(items: &[Value], limit: usize) -> String {
    if items.is_empty() {
        return "<p class=\"muted\">No entries saved yet.</p>".into();
    }
    let mut out = String::from(
        "<table><thead><tr><th>Date</th><th>Entry</th><th>Author</th><th>Image</th></tr></thead><tbody>",
    );
    for item in items.iter().take(limit) {
        let link = js::to_string_or_empty(&item["link"]);
        let title = js::to_string_or_empty(&item["title"]);
        let image = js::to_string_or_empty(&item["enclosure"]);
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{}<br><small class=\"muted\">{}</small></td><td>{}</td><td>{}</td></tr>",
            esc(&item["isoDate"].as_str().map_or("–".into(), ago)),
            if link.starts_with("http") {
                format!(
                    "<a href=\"{}\" rel=\"noreferrer\">{}</a>",
                    esc(&link),
                    esc(&title)
                )
            } else {
                esc(&title)
            },
            esc(js::prefix16(
                &js::to_string_or_empty(&item["contentSnippet"]),
                160
            )),
            esc(&js::to_string_or_empty(&item["author"])),
            if image.starts_with("http") {
                format!("<a href=\"{}\" rel=\"noreferrer\">image</a>", esc(&image))
            } else {
                "–".into()
            },
        );
    }
    out.push_str("</tbody></table>");
    out
}

/// What the filters of the channels that have a feed make of its entries.
fn filtered_html(channels: &[config::Channel], source: &str, items: &[Value]) -> String {
    let now = chrono::Utc::now().timestamp_millis();
    let mut out = String::new();
    for channel in channels {
        let Some(filter) = channel.filter.as_ref().filter(|_| !items.is_empty()) else {
            continue;
        };
        if out.is_empty() {
            out.push_str("<h2>What the filters leave out</h2>");
        }
        let left: Vec<_> = items
            .iter()
            .filter_map(|item| Some((item, filter.why_not(item, source, now)?)))
            .collect();
        let _ = write!(
            out,
            "<p><strong>{}</strong> <span>{} / {}</span> <span>entries pass.</span></p>",
            esc(&channel.label()),
            items.len() - left.len(),
            items.len()
        );
        if left.is_empty() {
            continue;
        }
        out.push_str("<table><thead><tr><th>Entry</th><th>Why</th></tr></thead><tbody>");
        for (item, (why, by)) in left.iter().take(50) {
            let _ = write!(
                out,
                "<tr><td>{}</td><td><span>{}</span>{}</td></tr>",
                esc(&js::to_string_or_empty(&item["title"])),
                esc(why),
                if by.is_empty() {
                    String::new()
                } else {
                    format!(" <code>{}</code>", esc(by))
                }
            );
        }
        out.push_str("</tbody></table>");
    }
    out
}

/// Ask the worker to fetch a disabled or paused feed again
/// (`requests::Request::Enable`).
fn feed_enable(server: &Server, req: &Req) -> Response {
    let url = req.f("url").trim();
    if !(url.starts_with("https://") || url.starts_with("http://") || crate::rsshub::is_url(url)) {
        return redirect("/", "Not an http(s) URL.", true);
    }
    let back = format!("/feed?url={}", enc(url));
    let request = crate::requests::Request::Enable {
        feed: url.to_string(),
    };
    match crate::requests::submit(&requests_dir(server), &request) {
        Ok(()) if worker_ready(&server.paths.config) => redirect(
            &back,
            "Queued: the worker fetches this feed again from its next check.",
            false,
        ),
        Ok(()) => redirect(
            &back,
            "Queued, but the worker is not running: it fetches the feed again once it starts.",
            true,
        ),
        Err(e) => redirect(&back, &sanitize_text(&e.to_string()), true),
    }
}

static TEST_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why [`try_feed`] has nothing to show.
pub(super) enum Trial {
    /// Another one is running.
    Busy,
    Failed(String),
}

/// Run `xfeeder preview` for one URL in a child process (same config).
pub(super) async fn try_feed(server: &Server, url: &str) -> Result<Value, Trial> {
    use std::sync::atomic::Ordering;
    if TEST_RUNNING.swap(true, Ordering::SeqCst) {
        return Err(Trial::Busy);
    }
    let result = async {
        let exe = crate::update::running().map_err(|e| e.to_string())?;
        let child = tokio::process::Command::new(exe)
            .args(["preview", url, "--items", "5", "--json", "--config"])
            .arg(&server.paths.config)
            .current_dir(server.paths.config.parent().unwrap_or(Path::new(".")))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(std::time::Duration::from_secs(150), child)
            .await
            .map_err(|_| "The test took longer than 150 s.".to_string())?
            .map_err(|e| e.to_string())?;
        serde_json::from_slice::<Value>(&output.stdout)
            .map_err(|_| "The test gave no result.".to_string())
    }
    .await;
    TEST_RUNNING.store(false, Ordering::SeqCst);
    result.map_err(Trial::Failed)
}

async fn feed_test(server: &Server, req: &Req<'_>) -> Response {
    let url = req.f("url").trim().to_string();
    if !(url.starts_with("https://") || url.starts_with("http://") || crate::rsshub::is_url(&url)) {
        return redirect("/channels", "Not an http(s) URL.", true);
    }
    let back = format!("/feed?url={}", enc(&url));
    let data = match try_feed(server, &url).await {
        Ok(data) => data,
        Err(Trial::Busy) => {
            return redirect(
                &back,
                "Another test is running; try again in a moment.",
                true,
            );
        }
        Err(Trial::Failed(message)) => return redirect(&back, &sanitize_text(&message), true),
    };
    let ms = |k: &str| {
        data["ms"][k]["median"]
            .as_u64()
            .map_or("–".into(), |v| ms(v as f64))
    };
    let transport = if data["scrapling"] == json!(true) {
        "browser (Scrapling)"
    } else {
        "plain HTTP"
    };
    let mut body = format!(
        "<p><a href=\"{back}\">← Back to the feed</a></p><table><tbody>\
         <tr><td>Result</td><td>{}</td></tr>\
         <tr><td>Entries</td><td>{}</td></tr><tr><td>Parser</td><td>{}</td></tr><tr><td>Fetched with</td><td>{}</td></tr>\
         <tr><td>Time</td><td>{} (download {}, parsing {}, image check {})</td></tr>\
         <tr><td>Would be checked every</td><td>{} min ({})</td></tr></tbody></table>",
        esc(&data["failure"]
            .as_str()
            .map_or_else(|| "OK".to_string(), str::to_string)),
        data["entries"].as_u64().unwrap_or(0),
        esc(data["parser"].as_str().unwrap_or("–")),
        transport,
        ms("total"),
        ms("download"),
        ms("parse"),
        ms("imageCheck"),
        data["adaptiveMinutes"]
            .as_f64()
            .map_or("–".into(), |m| format!("{m:.1}")),
        esc(data["adaptiveReason"].as_str().unwrap_or("–")),
    );
    let hints: Vec<String> = data["hints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(esc)
        .collect();
    if !hints.is_empty() {
        let _ = write!(
            body,
            "<h2>Hints</h2><ul>{}</ul>",
            hints
                .iter()
                .map(|h| format!("<li>{h}</li>"))
                .collect::<String>()
        );
    }
    body.push_str("<h2>Entries as XFeeder reads them</h2>");
    body.push_str(&entries_table(
        data["items"].as_array().map_or(&[][..], Vec::as_slice),
        5,
    ));
    page(
        req,
        StatusCode::OK,
        &format!("Test {}", short_url(&url)),
        &body,
    )
}

// ------------------------------------------------------------------ posts --

fn posts_page(server: &Server, req: &Req) -> Response {
    let config = read_json(&server.paths.config);
    let labels = channel_labels(server, &config);
    let all = recent_posts(server, 2000);
    let channel = req.q("channel");
    let query = req.q("q").trim().to_lowercase();
    let mut channels: Vec<(String, String)> = all
        .iter()
        .map(|p| p.channel.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|key| {
            let name = labels.get(&key).cloned().unwrap_or_else(|| key.clone());
            (key, name)
        })
        .collect();
    channels.sort_by_key(|a| a.1.to_lowercase());
    let posts: Vec<_> = all
        .into_iter()
        .filter(|p| channel.is_empty() || p.channel == channel)
        .filter(|p| {
            query.is_empty()
                || js::to_string_or_empty(&p.entry["title"])
                    .to_lowercase()
                    .contains(&query)
                || js::to_string_or_empty(&p.entry["link"])
                    .to_lowercase()
                    .contains(&query)
        })
        .take(200)
        .collect();
    let mut body = String::from(
        "<p class=\"muted\">Posts sent to Discord (newest first). “Rebuild” edits the message in the current layout; nothing new is posted.</p>",
    );
    body.push_str(&filter_form(
        "/posts",
        &[],
        &[("channel", "All channels", channels, channel)],
        &query,
    ));
    if posts.is_empty() && (!channel.is_empty() || !query.is_empty()) {
        body.push_str("<p class=\"muted\">Nothing matches.</p>");
        return page(req, StatusCode::OK, "Posts", &body);
    }
    if posts.is_empty() {
        body.push_str("<p class=\"muted\">No posts recorded yet (posts are recorded since version 3.0 beta).</p>");
        return page(req, StatusCode::OK, "Posts", &body);
    }
    body.push_str("<table><thead><tr><th>Time</th><th>Channel</th><th>Entry</th><th></th></tr></thead><tbody>");
    for post in &posts {
        let time = chrono::DateTime::from_timestamp_millis(post.sent_at)
            .map(|d| d.to_rfc3339())
            .unwrap_or_default();
        let title = js::to_string_or_empty(&post.entry["title"]);
        let link = js::to_string_or_empty(&post.entry["link"]);
        let _ = write!(
            body,
            "<tr><td title=\"{}\">{}</td><td>{}</td><td>{}{}</td><td><form method=\"post\" action=\"/posts/rerender\" class=\"inline\">{}<button class=\"link\">Rebuild</button></form></td></tr>",
            esc(&time),
            esc(&ago(&time)),
            post_channel(&labels, post),
            if link.starts_with("http") {
                format!(
                    "<a href=\"{}\" rel=\"noreferrer\">{}</a>",
                    esc(&link),
                    esc(&title)
                )
            } else {
                esc(&title)
            },
            if post.entry["merged"].is_object() {
                " <small>(+ SteamDB)</small>"
            } else {
                ""
            },
            hidden("id", &post.message_id),
        );
    }
    body.push_str("</tbody></table>");
    page(req, StatusCode::OK, "Posts", &body)
}

async fn post_rerender(server: &Server, req: &Req<'_>) -> Response {
    let id = req.f("id");
    let Some(post) = recent_posts(server, 2000)
        .into_iter()
        .find(|p| p.message_id == id)
    else {
        return redirect("/posts", "Post not found.", true);
    };
    if !crate::rerender::can_rebuild(&post) {
        return redirect(
            "/posts",
            "Posts of Discord messages stay as they were sent.",
            true,
        );
    }
    let channel = config::load(&server.paths.config).ok().and_then(|config| {
        // The proxy and the post text length are the worker's.
        crate::app::apply_settings(&config);
        let mut channels = config.channels.into_iter();
        channels.find(|channel| crate::rerender::owns(channel, &post))
    });
    let Some(channel) = channel.filter(|c| !c.webhook.is_empty()) else {
        return redirect(
            "/posts",
            "The channel of this post no longer exists or has no webhook.",
            true,
        );
    };
    let cancel = tokio_util::sync::CancellationToken::new();
    match crate::rerender::rebuild(&channel, &post, &cancel).await {
        Ok(()) => redirect("/posts", "Post rebuilt.", false),
        Err(crate::deliver::SendError::Gone) => {
            redirect("/posts", "This message was deleted on Discord.", true)
        }
        Err(crate::deliver::SendError::Later(why)) => redirect("/posts", &format!("{why}."), true),
        Err(_) => redirect(
            "/posts",
            "Discord did not accept the edit; see the log.",
            true,
        ),
    }
}

/// Newest posts from `sent.json` (newest first).
pub(super) fn recent_posts(server: &Server, limit: usize) -> Vec<crate::sent::Record> {
    let path = crate::sent::path_for(&server.paths.cache);
    let mut records: Vec<crate::sent::Record> = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    records.reverse();
    records.truncate(limit);
    records
}

fn posts_table(posts: &[crate::sent::Record], labels: &HashMap<String, String>) -> String {
    if posts.is_empty() {
        return "<p class=\"muted\">No posts recorded yet (posts are recorded since version 3.0 beta).</p>".into();
    }
    let mut out = String::from(
        "<table><thead><tr><th>Time</th><th>Channel</th><th>Entry</th></tr></thead><tbody>",
    );
    for post in posts {
        let time = chrono::DateTime::from_timestamp_millis(post.sent_at)
            .map(|d| d.to_rfc3339())
            .unwrap_or_default();
        let title = js::to_string_or_empty(&post.entry["title"]);
        let link = js::to_string_or_empty(&post.entry["link"]);
        let title_html = if link.starts_with("https://") || link.starts_with("http://") {
            format!(
                "<a href=\"{}\" rel=\"noreferrer\">{}</a>",
                esc(&link),
                esc(&title)
            )
        } else {
            esc(&title)
        };
        let merged = if post.entry["merged"].is_object() {
            " <small>(+ SteamDB)</small>"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<tr><td title=\"{}\">{}</td><td>{}</td><td>{title_html}{merged}</td></tr>",
            esc(&time),
            esc(&ago(&time)),
            post_channel(labels, post),
        );
    }
    out.push_str("</tbody></table>");
    out
}

async fn overview(server: &Server, req: &Req<'_>) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let channels = runtime_channels(&config);
    let feeds: usize = channels.iter().map(|c| c.feeds.len()).sum();
    let webhooks = channels.iter().filter(|c| c.has_webhook()).count();
    let telegrams = channels.iter().filter(|c| c.has_telegram()).count();
    let ready = worker_ready(&server.paths.config);
    let status = {
        let mut worker = server.worker.lock().await;
        server.worker_status(&mut worker).await
    };
    let activity = structured_activity(&server.paths.config, 2000);
    let summary = &activity["summary"];
    let mut problems = server.problems(&config);
    problems.warnings.extend(config_check::repeated(&text));
    let cache = read_json(&server.paths.cache);
    let cached: usize = cache
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(_, b)| b.as_object().into_iter().flatten())
        .filter_map(|(_, v)| v.as_array().map(Vec::len))
        .sum();

    let mut body = String::new();
    let worker_text = if status["managed"] == json!(true) {
        "Running (started by the dashboard)"
    } else if status["externalWorker"] == json!(true) {
        "Running (systemd or another process)"
    } else {
        "Not running"
    };
    let _ = write!(
        body,
        "<section class=\"cards\">\
         <div class=\"card\"><span>Worker</span><strong class=\"{}\">{}</strong><small>{}</small></div>\
         <div class=\"card\"><span>Channels</span><strong>{}</strong><small>{} feeds</small></div>\
         <div class=\"card\"><span>Destinations</span><strong>{webhooks} Discord</strong><small>{telegrams} Telegram</small></div>\
         <div class=\"card\"><span>Last 24 h</span><strong>{} sent</strong><small>{} errors</small></div>\
         <div class=\"card\"><span>Last activity</span><strong>{}</strong><small>health: {}</small></div>\
         <div class=\"card\"><span>Delivery cache</span><strong>{cached}</strong><small>remembered entries</small></div>\
         </section>",
        if ready { "good" } else { "bad" },
        if ready { "Ready" } else { "Not ready" },
        esc(worker_text),
        channels.len(),
        feeds,
        summary["deliveries24h"]
            .as_u64()
            .map_or("–".into(), |n| n.to_string()),
        summary["errors24h"]
            .as_u64()
            .map_or("–".into(), |n| n.to_string()),
        esc(&summary["lastActivityAt"].as_str().map_or("–".into(), ago)),
        esc(summary["health"].as_str().unwrap_or("unknown")),
    );

    let external = status["externalWorker"] == json!(true) && status["managed"] != json!(true);
    if status["control"] == json!(false) {
        body.push_str(
            "<section><h2>Worker control</h2><p class=\"muted\"><span>Worker control is off:</span> <code>XFEEDER_DASHBOARD_WORKER_CONTROL=off</code><span>. The worker runs as its own service or container; start, stop and restart it there, for example:</span> <code>docker compose restart worker</code><span>. Configuration changes are picked up without a restart.</span></p></section>",
        );
    } else if external {
        body.push_str(
            "<section><h2>Worker control</h2><p class=\"muted\">The worker runs as a systemd service (or another process), so it is not controlled from here. Restart it with <code>sudo systemctl restart xfeeder</code>; configuration changes are picked up without a restart.</p></section>",
        );
    } else {
        body.push_str("<section><h2>Worker control</h2><div class=\"row\">");
        for (action, label) in [("start", "Start"), ("restart", "Restart"), ("stop", "Stop")] {
            let _ = write!(
                body,
                "<form method=\"post\" action=\"/worker\">{}<button{}>{label}</button></form>",
                hidden("action", action),
                if action == "stop" {
                    " class=\"danger\""
                } else {
                    ""
                }
            );
        }
        body.push_str(
        "</div><small>Only a worker started here can be stopped or restarted here; a systemd service is managed with systemctl.</small></section>",
    );
    }

    if !problems.errors.is_empty() || !problems.warnings.is_empty() {
        let mut buttons = String::new();
        for name in unsupported_sections(&problems) {
            let _ = write!(
                buttons,
                "<form method=\"post\" action=\"/config/remove-section\" class=\"inline\">{}{}<button class=\"danger\">Remove the section “{}”</button></form> ",
                hidden("name", &name),
                hidden("rev", &revision(&text)),
                esc(&name)
            );
        }
        if !buttons.is_empty() {
            buttons = format!(
                "<p class=\"row\">{buttons}<small>The previous config is kept as config.json.bak.</small></p>"
            );
        }
        let _ = write!(
            body,
            "<section><h2>Configuration</h2>{}{buttons}</section>",
            problems_html(&problems, false)
        );
    }

    if let Some(data) = read_activity(&server.paths.config) {
        let metrics = public_metrics(&data["metrics"]);
        let mut rows = String::new();
        for (name, value) in metrics["counters"].as_object().into_iter().flatten() {
            if let Some(n) = value.as_f64() {
                let _ = write!(
                    rows,
                    "<tr><td>{}</td><td class=\"num\">{n}</td></tr>",
                    esc(counter_label(name))
                );
            }
        }
        for (target, label) in [("webhook", "Discord posts"), ("telegram", "Telegram posts")] {
            let d = &metrics["counters"]["delivery_total"][target];
            let _ = write!(
                rows,
                "<tr><td>{label}</td><td class=\"num\">{} ok / {} failed</td></tr>",
                d["success"], d["error"]
            );
        }
        let mut durations = String::new();
        for (name, d) in metrics["durations"].as_object().into_iter().flatten() {
            let count = d["count"].as_f64().unwrap_or(0.0);
            if count > 0.0 {
                let _ = write!(
                    durations,
                    "<tr><td>{}</td><td class=\"num\">{count}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    esc(counter_label(name)),
                    ms(d["sum"].as_f64().unwrap_or(0.0) / count),
                    d["min"].as_f64().map_or("–".into(), ms),
                    d["max"].as_f64().map_or("–".into(), ms),
                );
            }
        }
        let _ = write!(
            body,
            "<section class=\"split\"><div><h2>Since the worker started</h2><table><tbody>{rows}</tbody></table></div>\
             <div><h2>Durations</h2><table><thead><tr><th>Stage</th><th>count</th><th>avg</th><th>min</th><th>max</th></tr></thead><tbody>{durations}</tbody></table>\
             <small>Updated {}</small></div></section>",
            esc(&data["updatedAt"].as_str().map_or("–".into(), ago))
        );
    }

    let names = activity_names(&config);
    let labels = channel_labels(server, &config);
    let _ = write!(
        body,
        "{}{}{}<section><h2>Recent posts</h2>{}<p><a href=\"/posts\">All posts →</a></p></section>",
        failing_feeds_html(server),
        steam_status_html(server),
        charts_html(&recent_posts(server, 2000), &labels),
        posts_table(&recent_posts(server, 10), &labels)
    );
    let mut problems_feed = activity.clone();
    if let Some(items) = problems_feed["items"].as_array_mut() {
        items.retain(|i| i["status"] != json!("success"));
        items.truncate(10);
    }
    let _ = write!(
        body,
        "<section><h2>Recent problems</h2>{}<p><a href=\"/activity\">All activity →</a></p></section>",
        activity_table(&problems_feed, &names)
    );
    html(StatusCode::OK, layout(req, "Overview", &body, None))
}

/// Sections the worker reports as not executed.
fn unsupported_sections(problems: &Problems) -> Vec<String> {
    problems
        .warnings
        .iter()
        .filter_map(|w| {
            w.strip_prefix("Unsupported configuration section \"")
                .and_then(|rest| rest.split_once('"'))
                .map(|(name, _)| name.to_string())
        })
        .collect()
}

fn remove_section(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    if stale(req, &revision(&text)) {
        return redirect("/", STALE, true);
    }
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect(
            "/",
            "config.json is not valid JSON; fix it in Advanced.",
            true,
        );
    };
    let name = req.f("name");
    // Only a section the worker itself reports as unsupported.
    if !unsupported_sections(&server.problems(&config))
        .iter()
        .any(|n| n == name)
    {
        return redirect(
            "/",
            "This section is used; it can only be removed in Advanced.",
            true,
        );
    }
    if let Some(root) = config.as_object_mut() {
        root.remove(name);
    }
    match server.store(&config, &text, true) {
        Ok(()) => redirect(
            "/",
            &format!("Section “{name}” removed (previous config in config.json.bak)."),
            false,
        ),
        Err(problems) => redirect("/", &problems.errors.join(" "), true),
    }
}

async fn worker(server: &Server, req: &Req<'_>) -> Response {
    let action = req.f("action");
    if !matches!(action, "start" | "stop" | "restart") {
        return redirect("/", "Unknown worker action.", true);
    }
    match server.worker_run(action).await {
        Ok(_) => redirect("/", &format!("Worker {action}: done."), false),
        Err((_, message)) => redirect("/", &message, true),
    }
}

// --------------------------------------------------------------- activity --

/// Technical counter and duration names, as shown.
fn counter_label(name: &str) -> &str {
    match name {
        "feed_fetch_total" => "Feed checks",
        "feed_fetch_error_total" => "Failed checks",
        "feed_not_modified_total" => "Unchanged (HTTP 304)",
        "items_parsed_total" => "Entries read",
        "scrapling_fallback_total" => "Fetched through the browser",
        "feed_fetch_duration_ms" => "Feed download",
        "channel_run_duration_ms" => "Channel round",
        "delivery_duration_ms" => "Sending a post",
        other => other,
    }
}

// ----------------------------------------------------------------- charts --

/// Vertical bar chart as inline SVG (no script; `<title>` gives the hover
/// text). `bars` are (label shown under the bar or "", hover text, value).
fn bar_chart(bars: &[(String, String, u64)], label: &str) -> String {
    let max = bars.iter().map(|b| b.2).max().unwrap_or(0).max(1);
    let (w, h, top, bottom) = (bars.len().max(1) as f64 * 24.0, 150.0, 18.0, 20.0);
    let mut out = format!(
        "<svg class=\"chart\" viewBox=\"0 0 {w} {}\" role=\"img\" aria-label=\"{}\">",
        h + bottom,
        esc(label)
    );
    let _ = write!(
        out,
        "<line class=\"axis\" x1=\"0\" x2=\"{w}\" y1=\"{h}\" y2=\"{h}\"/>"
    );
    for (i, (under, hover, value)) in bars.iter().enumerate() {
        let x = i as f64 * 24.0 + 4.0;
        let bar = if *value == 0 {
            0.0
        } else {
            ((*value as f64 / max as f64) * (h - top)).max(2.0)
        };
        let _ = write!(
            out,
            "<g><title>{}</title><rect class=\"hit\" x=\"{}\" y=\"0\" width=\"24\" height=\"{h}\"/><rect class=\"bar\" x=\"{x}\" y=\"{}\" width=\"16\" height=\"{bar}\" rx=\"2\"/>",
            esc(hover),
            x - 4.0,
            h - bar
        );
        if *value > 0 && bars.len() <= 31 {
            let _ = write!(
                out,
                "<text class=\"value\" x=\"{}\" y=\"{}\">{value}</text>",
                x + 8.0,
                h - bar - 3.0
            );
        }
        if !under.is_empty() {
            let _ = write!(
                out,
                "<text class=\"label\" x=\"{}\" y=\"{}\">{}</text>",
                x + 8.0,
                h + 13.0,
                esc(under)
            );
        }
        out.push_str("</g>");
    }
    out.push_str("</svg>");
    out
}

/// Horizontal bars: one row per name, widths relative to the largest.
fn hbar_list(rows: &[(String, u64)]) -> String {
    let max = rows.iter().map(|r| r.1).max().unwrap_or(0).max(1);
    let mut out = String::from("<ul class=\"hbars\">");
    for (name, value) in rows {
        let _ = write!(
            out,
            "<li><span class=\"name\">{}</span><span class=\"track\"><span class=\"fill w{}\"></span></span><span class=\"num\">{value}</span></li>",
            esc(name),
            // Width in 5% steps via classes: the CSP forbids inline styles.
            ((*value as f64 / max as f64) * 20.0).ceil().max(1.0) as u64 * 5,
        );
    }
    out.push_str("</ul>");
    out
}

/// Posts per day (30 days) and per channel (7 days) from sent.json.
fn charts_html(posts: &[crate::sent::Record], labels: &HashMap<String, String>) -> String {
    if posts.is_empty() {
        return String::new();
    }
    let week_ago = chrono::Utc::now().timestamp_millis() - 7 * 86_400_000;
    let mut per_channel: HashMap<String, u64> = HashMap::new();
    for post in posts.iter().filter(|p| p.sent_at >= week_ago) {
        let name = labels
            .get(&post.channel)
            .cloned()
            .unwrap_or_else(|| post.channel.clone());
        *per_channel.entry(name).or_default() += 1;
    }
    let mut channels: Vec<(String, u64)> = per_channel.into_iter().collect();
    channels.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    format!(
        "<div class=\"split charts\"><section><h2>Posts per day</h2><div class=\"panel\">{}</div></section>\
         <section><h2>Posts per channel, last 7 days</h2><div class=\"panel\">{}</div></section></div>",
        days_chart(posts),
        if channels.is_empty() {
            "<p class=\"muted\">No posts in the last 7 days.</p>".to_string()
        } else {
            hbar_list(&channels)
        }
    )
}

/// Posts per day over the last 30 days.
fn days_chart(posts: &[crate::sent::Record]) -> String {
    let today = chrono::Local::now().date_naive();
    let day_of = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms)
            .map(|d| d.with_timezone(&chrono::Local).date_naive())
    };
    let days: Vec<(String, String, u64)> = (0..30)
        .rev()
        .map(|back| {
            let day = today - chrono::Duration::days(back);
            let count = posts
                .iter()
                .filter(|p| day_of(p.sent_at) == Some(day))
                .count() as u64;
            (
                if back % 5 == 0 {
                    day.format("%d.%m").to_string()
                } else {
                    String::new()
                },
                format!("{}: {count}", day.format("%Y-%m-%d")),
                count,
            )
        })
        .collect();
    bar_chart(&days, "Posts per day")
}

/// Channel name of a post, linking to that channel's posts.
fn post_channel(labels: &HashMap<String, String>, post: &crate::sent::Record) -> String {
    format!(
        "<a href=\"/posts?channel={}\">{}</a>",
        esc(&enc(&post.channel)),
        esc(labels
            .get(&post.channel)
            .map_or(post.channel.as_str(), String::as_str))
    )
}

/// Name linking to the activity of that channel or feed.
fn filter_link(key: &str, id: &str, name: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    format!(
        "<a href=\"/activity?{key}={}\">{}</a>",
        esc(&enc(id)),
        esc(name)
    )
}

/// Status as a small badge: word plus colour, never colour alone.
fn status_badge(status: &str) -> String {
    let (class, label) = match status {
        "success" | "ok" => ("ok", "OK"),
        "warning" => ("warn", "Warning"),
        "error" => ("bad", "Error"),
        "info" => ("", "Info"),
        "" => return String::new(),
        other => ("", other),
    };
    format!("<span class=\"badge {class}\">{}</span>", esc(label))
}

/// Readable name of an activity event (the raw name stays in the tooltip).
fn event_label(event: &str) -> &str {
    match event {
        "feed.fetch.started" => "Feed check started",
        "feed.fetch.completed" => "Feed checked",
        "feed.not_modified" => "Feed unchanged (304)",
        "feed.parse.completed" => "Entries read",
        "feed.failed" => "Feed check failed",
        "scrapling.used" => "Fetched through the browser",
        "delivery.sent" => "Post sent",
        "delivery.failed" => "Post failed",
        "channel.started" => "Channel round started",
        "channel.completed" => "Channel round finished",
        "channel.failed" => "Channel round failed",
        "worker.started" => "Worker started",
        "worker.stopped" => "Worker stopped",
        "config.loaded" => "Config loaded",
        "config.reloaded" => "Config reloaded",
        "retry.scheduled" => "Retry scheduled",
        other => other,
    }
}

/// Events that are routine and hidden unless asked for.
const ROUTINE: [&str; 6] = [
    "feed.fetch.started",
    "feed.fetch.completed",
    "feed.not_modified",
    "feed.parse.completed",
    "channel.started",
    "channel.completed",
];

fn activity_table(activity: &Value, names: &HashMap<String, String>) -> String {
    let items = activity["items"].as_array().cloned().unwrap_or_default();
    if activity["available"] != json!(true) {
        return "<p class=\"muted\">No activity recorded yet (the worker writes it while running).</p>".into();
    }
    if items.is_empty() {
        return "<p class=\"muted\">No events.</p>".into();
    }
    let name_of = |names: &HashMap<String, String>, id: &str| -> String {
        names.get(id).cloned().unwrap_or_else(|| {
            id.trim_start_matches("channel:")
                .trim_start_matches("feed:")
                .to_string()
        })
    };
    let mut out = String::from(
        "<table><thead><tr><th>Time</th><th>Event</th><th>Status</th><th>Channel</th><th>Feed</th><th>Target</th><th class=\"num\">Duration</th><th class=\"num\">HTTP</th><th class=\"num\">Items</th><th>Error</th></tr></thead><tbody>",
    );
    for item in &items {
        let time = item["time"].as_str().unwrap_or("");
        let _ = write!(
            out,
            "<tr class=\"{}\"><td title=\"{}\">{}</td><td title=\"{}\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td>{}</td></tr>",
            esc(item["status"].as_str().unwrap_or("")),
            esc(time),
            esc(&ago(time)),
            esc(item["event"].as_str().unwrap_or("")),
            esc(event_label(item["event"].as_str().unwrap_or(""))),
            status_badge(item["status"].as_str().unwrap_or("")),
            filter_link(
                "channel",
                item["channel"].as_str().unwrap_or(""),
                &name_of(names, item["channel"].as_str().unwrap_or(""))
            ),
            filter_link(
                "feed",
                item["source"].as_str().unwrap_or(""),
                &name_of(names, item["source"].as_str().unwrap_or(""))
            ),
            esc(item["target"].as_str().unwrap_or("")),
            item["durationMs"].as_f64().map_or(String::new(), ms),
            item["details"]["httpStatus"]
                .as_u64()
                .map_or(String::new(), |n| n.to_string()),
            item["details"]["itemCount"]
                .as_u64()
                .map_or(String::new(), |n| n.to_string()),
            esc(&js::to_string_or_empty(&item["details"]["errorCode"])),
        );
    }
    out.push_str("</tbody></table>");
    out
}

fn activity(server: &Server, req: &Req) -> Response {
    let limit = req.q("limit").parse().unwrap_or(200usize).clamp(1, 2000);
    let mut data = structured_activity(&server.paths.config, 2000);
    let status = req.q("status");
    let kind = req.q("type");
    let channel = req.q("channel");
    let feed = req.q("feed");
    let query = req.q("q").trim().to_lowercase();
    let config = read_json(&server.paths.config);
    let names = activity_names(&config);
    // A channel, feed or text filter shows every matching event.
    let everything =
        req.q("view") == "all" || !channel.is_empty() || !feed.is_empty() || !query.is_empty();
    if let Some(items) = data["items"].as_array_mut() {
        items.retain(|i| {
            let text = |key: &str| {
                let id = i[key].as_str().unwrap_or("");
                names.get(id).map_or(id, String::as_str).to_lowercase()
            };
            (status.is_empty() || i["status"] == json!(status))
                && (kind.is_empty() || i["type"] == json!(kind))
                && (channel.is_empty() || i["channel"] == json!(channel))
                && (feed.is_empty() || i["source"] == json!(feed))
                && (query.is_empty()
                    || [
                        event_label(i["event"].as_str().unwrap_or("")).to_lowercase(),
                        i["event"].as_str().unwrap_or("").to_lowercase(),
                        text("channel"),
                        text("source"),
                        js::to_string_or_empty(&i["details"]["errorCode"]).to_lowercase(),
                    ]
                    .iter()
                    .any(|t| t.contains(&query)))
                && (everything
                    || !status.is_empty()
                    || !kind.is_empty()
                    || !ROUTINE.contains(&i["event"].as_str().unwrap_or("")))
        });
        items.truncate(limit);
    }
    let s = &data["summary"];
    let mut body = format!(
        "<p class=\"muted\">Sent in the last 24 h: <strong>{}</strong> · errors: <strong>{}</strong> · last event: {} · observed since {}</p>",
        s["deliveries24h"]
            .as_u64()
            .map_or("–".into(), |n| n.to_string()),
        s["errors24h"]
            .as_u64()
            .map_or("–".into(), |n| n.to_string()),
        esc(&s["lastActivityAt"].as_str().map_or("–".into(), ago)),
        esc(s["observedSince"].as_str().unwrap_or("–")),
    );
    body.push_str("<p class=\"row\">");
    for (label, query) in [
        ("Important", ""),
        ("All", "view=all"),
        ("Errors", "status=error"),
        ("Deliveries", "type=delivery"),
        ("Fetches", "type=fetch"),
        ("Worker", "type=worker"),
    ] {
        let current = (query.is_empty() && status.is_empty() && kind.is_empty() && !everything)
            || (query == "view=all" && everything)
            || (!query.is_empty()
                && (query == format!("status={status}") || query == format!("type={kind}")));
        let _ = write!(
            body,
            "<a class=\"pill{}\" href=\"/activity{}{}\">{label}</a>",
            if current { " on" } else { "" },
            if query.is_empty() { "" } else { "?" },
            query
        );
    }
    body.push_str("</p>");
    body.push_str(&filter_form(
        "/activity",
        &[("status", status), ("type", kind), ("view", req.q("view"))],
        &[
            (
                "channel",
                "All channels",
                named_options(&names, "channel:"),
                channel,
            ),
            ("feed", "All feeds", named_options(&names, "feed:"), feed),
        ],
        &query,
    ));
    body.push_str(&activity_table(&data, &names));
    // Auto-refresh only while nothing is being searched.
    let refresh = (channel.is_empty() && feed.is_empty() && query.is_empty()).then_some(30);
    html(StatusCode::OK, layout(req, "Activity", &body, refresh))
}

/// (id, name) pairs of one kind from the activity name map, by name.
fn named_options(names: &HashMap<String, String>, prefix: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = names
        .iter()
        .filter(|(id, _)| id.starts_with(prefix))
        .map(|(id, name)| (id.clone(), name.clone()))
        .collect();
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

/// Select of a filter bar: (parameter, "all" label, (value, label) options, current).
type FilterSelect<'a> = (&'a str, &'a str, Vec<(String, String)>, &'a str);

/// GET filter bar: selects, a search box and the kept parameters.
fn filter_form(
    action: &str,
    keep: &[(&str, &str)],
    selects: &[FilterSelect],
    query: &str,
) -> String {
    let mut out = format!("<form method=\"get\" action=\"{action}\" class=\"row filters\">");
    for (name, value) in keep.iter().filter(|(_, v)| !v.is_empty()) {
        out.push_str(&hidden(name, value));
    }
    for (name, all, options, current) in selects {
        let _ = write!(
            out,
            "<select name=\"{name}\" aria-label=\"{}\"><option value=\"\">{}</option>",
            esc(all),
            esc(all)
        );
        for (value, label) in options {
            let _ = write!(
                out,
                "<option value=\"{}\"{}>{}</option>",
                esc(value),
                if value == current { " selected" } else { "" },
                esc(label)
            );
        }
        out.push_str("</select>");
    }
    let _ = write!(
        out,
        "<input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"Search\" aria-label=\"Search\"><button>Filter</button><a href=\"{action}\">Clear</a></form>",
        esc(query)
    );
    out
}

// --------------------------------------------------------------- channels --

/// Object form of a channel entry (bare URL strings/arrays become `Feeds`).
pub(super) fn channel_data(raw: &Value) -> Map<String, Value> {
    match raw {
        Value::Object(map) => map.clone(),
        Value::String(url) => {
            let mut map = Map::new();
            map.insert("Feeds".into(), json!([url]));
            map
        }
        other => {
            let mut map = Map::new();
            map.insert("Feeds".into(), other.clone());
            map
        }
    }
}

pub(super) fn feed_list(data: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in FEED_KEYS {
        let values = match data.get(key) {
            Some(Value::Array(items)) => items.clone(),
            Some(other) => vec![other.clone()],
            None => continue,
        };
        for value in values {
            if let Some(url) = value.as_str().map(str::trim).filter(|u| !u.is_empty())
                && !out.iter().any(|u| u == url)
            {
                out.push(url.to_string());
            }
        }
    }
    out
}

fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "source".into())
}

/// `(group, key, raw)` for every editable channel of a v1 config.
pub(super) fn channel_entries(config: &Value) -> Vec<(String, String, Value)> {
    let mut out = Vec::new();
    for (group, value) in config::channel_groups(config) {
        match value {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    out.push((group.clone(), index.to_string(), item.clone()));
                }
            }
            Value::Object(map) => {
                for (name, item) in map {
                    out.push((group.clone(), name.clone(), item.clone()));
                }
            }
            _ => {}
        }
    }
    out
}

// --------------------------------------------------------------- webhooks --

/// What Discord says about a webhook (GET, read-only; never posts).
#[derive(Clone)]
pub(super) enum Hook {
    Ok { name: String, channel_id: String },
    Gone,
    Failed(String),
}

impl Hook {
    fn html(&self) -> String {
        match self {
            Hook::Ok { name, .. } => format!("<small>webhook “{}”</small>", esc(name)),
            Hook::Gone => "<small class=\"bad\">webhook deleted (404)</small>".into(),
            Hook::Failed(why) => format!(
                "<small class=\"muted\">webhook not checked: {}</small>",
                esc(why)
            ),
        }
    }
}

type HookCache = HashMap<String, (std::time::Instant, Hook)>;
static HOOKS: std::sync::Mutex<Option<HookCache>> = std::sync::Mutex::new(None);
const HOOK_TTL: std::time::Duration = std::time::Duration::from_secs(600);

pub(super) fn is_discord_webhook(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && matches!(
                u.host_str(),
                Some("discord.com" | "discordapp.com" | "ptb.discord.com" | "canary.discord.com")
            )
            && u.path().starts_with("/api/webhooks/")
    })
}

pub(super) async fn webhook_info(url: String) -> Hook {
    if cfg!(test) {
        // Tests never call Discord.
        return Hook::Failed("tests".into());
    }
    let cached = HOOKS
        .lock()
        .expect("lock")
        .as_ref()
        .and_then(|m| m.get(&url).cloned());
    if let Some((at, hook)) = cached
        && at.elapsed() < HOOK_TTL
    {
        return hook;
    }
    let Ok(mut clean) = url::Url::parse(&url) else {
        return Hook::Failed("invalid URL".into());
    };
    clean.set_query(None);
    let cancel = tokio_util::sync::CancellationToken::new();
    let result = crate::http::get(crate::http::Get {
        url: clean.as_str(),
        headers: Vec::new(),
        cancel: &cancel,
        timeout_ms: Some(8000),
        first: None,
    })
    .await;
    let hook = match result {
        Ok(response) => match serde_json::from_str::<Value>(&response.body) {
            // Only the name and channel are kept; the answer also carries
            // the token, which is never stored or shown.
            Ok(data) => Hook::Ok {
                name: js::to_string_or_empty(&data["name"]),
                channel_id: js::to_string_or_empty(&data["channel_id"]),
            },
            Err(_) => Hook::Failed("unexpected answer".into()),
        },
        Err(error) if matches!(error.status(), Some(401 | 404)) => Hook::Gone,
        Err(error) => Hook::Failed(
            error
                .status()
                .map_or("no answer".into(), |s| format!("HTTP {s}")),
        ),
    };
    if !matches!(hook, Hook::Failed(_)) {
        HOOKS
            .lock()
            .expect("lock")
            .get_or_insert_with(HashMap::new)
            .insert(url, (std::time::Instant::now(), hook.clone()));
    }
    hook
}

/// Info for every distinct Discord webhook, fetched in parallel.
async fn webhook_infos(urls: Vec<String>) -> HashMap<String, Hook> {
    let mut unique: Vec<String> = urls.into_iter().filter(|u| is_discord_webhook(u)).collect();
    unique.sort();
    unique.dedup();
    let mut set = tokio::task::JoinSet::new();
    for url in unique {
        set.spawn(async move {
            let hook = webhook_info(url.clone()).await;
            (url, hook)
        });
    }
    let mut out = HashMap::new();
    while let Some(Ok((url, hook))) = set.join_next().await {
        out.insert(url, hook);
    }
    out
}

/// History of one channel in cache.json: feed::target → remembered ids.
fn channel_history(server: &Server, channel: &config::Channel) -> Map<String, Value> {
    channel_bucket(server, channel)
        .map(|(_, m)| m)
        .unwrap_or_default()
}

/// The channel's key in cache.json (current or 2.x) and its content.
fn channel_bucket(
    server: &Server,
    channel: &config::Channel,
) -> Option<(String, Map<String, Value>)> {
    let cache = read_json(&server.paths.cache);
    [
        Some(channel.cache_key.as_str()),
        channel.legacy_cache_key.as_deref(),
    ]
    .into_iter()
    .flatten()
    .find_map(|k| {
        cache
            .get(k)
            .and_then(Value::as_object)
            .map(|m| (k.to_string(), m.clone()))
    })
}

pub(super) fn requests_dir(server: &Server) -> std::path::PathBuf {
    crate::requests::dir_for(&server.paths.config)
}

/// Remembered entries shown per feed before "Show all".
const HISTORY_SHOWN: usize = 40;

fn channel_history_page(server: &Server, req: &Req) -> Response {
    let (group, key) = (req.q("group"), req.q("key"));
    let Some(channel) = runtime_channel(server, group, key) else {
        return page(
            req,
            StatusCode::NOT_FOUND,
            "Not found",
            "<p>Channel not found. <a href=\"/channels\">Channels</a></p>",
        );
    };
    let q = format!("group={}&amp;key={}", esc(&enc(group)), esc(&enc(key)));
    let mut body = format!(
        "<p><a href=\"/channel?{q}\">← {}</a></p><p class=\"muted\">Entries this channel remembers as already posted, per feed and destination, newest first. “Forget” lets the worker post that entry again if the feed still lists it (within the channel's limits). The worker applies it on its next tick.</p>",
        esc(&channel.label())
    );
    let Some((bucket, history)) = channel_bucket(server, &channel) else {
        body.push_str("<p class=\"muted\">Nothing remembered yet.</p>");
        return page(req, StatusCode::OK, "Delivery history", &body);
    };
    let waiting: Vec<(String, String)> = crate::requests::pending(&requests_dir(server))
        .into_iter()
        .filter_map(|(_, r)| match r {
            crate::requests::Request::Forget {
                bucket: b,
                feed,
                id,
            } if b == bucket => Some((feed, id)),
            _ => None,
        })
        .collect();
    // Titles for remembered ids: sent posts and the saved feed entries.
    let mut titles: HashMap<String, String> = HashMap::new();
    let feeds = keep_of(Keep::Plain, channel.feeds.iter().map(String::as_str));
    for snapshot in feed_snapshots(server, feeds).values() {
        for item in snapshot["items"].as_array().into_iter().flatten() {
            let title = js::to_string_or_empty(&item["title"]);
            for field in ["link", "guid"] {
                let id = js::to_string_or_empty(&item[field]);
                if !id.is_empty() && !title.is_empty() {
                    titles.insert(id, title.clone());
                }
            }
        }
    }
    for post in recent_posts(server, 2000) {
        let title = js::to_string_or_empty(&post.entry["title"]);
        if !title.is_empty() {
            titles.insert(post.identity.clone(), title.clone());
            titles.insert(js::to_string_or_empty(&post.entry["link"]), title);
        }
    }
    let mut feeds: Vec<(&String, &Value)> = history.iter().collect();
    feeds.sort_by(|a, b| a.0.cmp(b.0));
    for (feed_key, ids) in feeds {
        let ids = ids.as_array().cloned().unwrap_or_default();
        let (url, target) = feed_key
            .rsplit_once("::")
            .unwrap_or((feed_key.as_str(), ""));
        // (A note of the worker is no entry: `app::CHECKED`.)
        let ids: Vec<&str> = ids
            .iter()
            .filter_map(Value::as_str)
            .filter(|id| !id.starts_with("first-check"))
            .collect();
        // Up to 2,000 per feed, and only what the feed still lists can be
        // posted again: a channel of 70 feeds was a page of 1.8 MB.
        let all = req.q("all") == feed_key || ids.len() <= HISTORY_SHOWN + 10;
        let shown = if all { ids.len() } else { HISTORY_SHOWN };
        let _ = write!(
            body,
            "<details{}><summary>{} <span class=\"muted\">· {} · {}</span></summary><table><thead><tr><th>Remembered entry</th><th></th></tr></thead><tbody>",
            if req.q("all") == feed_key {
                " open"
            } else {
                ""
            },
            esc(&short_url(url)),
            esc(target),
            ids.len()
        );
        for id in ids.iter().copied().take(shown) {
            let shown = match titles.get(id) {
                Some(title) => format!("{}<br><small>{}</small>", esc(title), esc(id)),
                None => esc(id),
            };
            let action = if waiting.iter().any(|(f, i)| f == feed_key && i == id) {
                "<span class=\"badge warn\">Waiting for the worker</span>".to_string()
            } else {
                format!(
                    "<form method=\"post\" action=\"/channel/forget\" class=\"inline\">{}{}{}{}<button class=\"link\">Forget</button></form>",
                    hidden("group", group),
                    hidden("key", key),
                    hidden("feed", feed_key),
                    hidden("id", id),
                )
            };
            let _ = write!(
                body,
                "<tr><td>{shown}</td><td class=\"actions\">{action}</td></tr>"
            );
        }
        if !all {
            let _ = write!(
                body,
                "<tr><td colspan=\"2\"><a href=\"/channel/history?{q}&amp;all={}\">Show all {}</a></td></tr>",
                esc(&enc(feed_key)),
                ids.len()
            );
        }
        body.push_str("</tbody></table></details>");
    }
    page(
        req,
        StatusCode::OK,
        &format!("Delivery history · {}", channel.label()),
        &body,
    )
}

fn channel_forget(server: &Server, req: &Req) -> Response {
    let (group, key) = (req.f("group"), req.f("key"));
    let back = format!("/channel/history?group={}&key={}", enc(group), enc(key));
    let Some(channel) = runtime_channel(server, group, key) else {
        return redirect("/channels", "Channel not found.", true);
    };
    let Some((bucket, history)) = channel_bucket(server, &channel) else {
        return redirect(&back, "Nothing remembered for this channel.", true);
    };
    let (feed, id) = (req.f("feed"), req.f("id"));
    // Only something that is really remembered for this channel.
    let known = history
        .get(feed)
        .and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|v| v.as_str() == Some(id)));
    if !known {
        return redirect(&back, "This entry is not remembered (any more).", true);
    }
    let request = crate::requests::Request::Forget {
        bucket,
        feed: feed.into(),
        id: id.into(),
    };
    match crate::requests::submit(&requests_dir(server), &request) {
        Ok(()) => redirect(
            &back,
            "Queued: the worker forgets the entry on its next tick.",
            false,
        ),
        Err(e) => redirect(&back, &sanitize_text(&e.to_string()), true),
    }
}

fn channel_check(server: &Server, req: &Req) -> Response {
    let (group, key) = (req.f("group"), req.f("key"));
    let back = format!("/channel?group={}&key={}", enc(group), enc(key));
    let Some(channel) = runtime_channel(server, group, key) else {
        return redirect("/channels", "Channel not found.", true);
    };
    let request = crate::requests::Request::Check {
        channel: channel.cache_key.clone(),
    };
    match crate::requests::submit(&requests_dir(server), &request) {
        Ok(()) if worker_ready(&server.paths.config) => redirect(
            &back,
            "Queued: the worker checks this channel within 30 s.",
            false,
        ),
        Ok(()) => redirect(
            &back,
            "Queued, but the worker is not running: it checks the channel once it starts.",
            true,
        ),
        Err(e) => redirect(&back, &sanitize_text(&e.to_string()), true),
    }
}

fn destination(channel: &config::Channel) -> String {
    let mut out = Vec::new();
    if !channel.webhook.is_empty() {
        out.push(match &channel.thread {
            Some(t) => format!("Discord thread {t}"),
            None => "Discord".into(),
        });
    }
    if channel.telegram.as_ref().is_some_and(|t| t.is_target()) {
        out.push("Telegram".into());
    }
    for hook in [&channel.slack, &channel.mattermost].into_iter().flatten() {
        out.push(format!(
            "{} ({})",
            hook.chat.key(),
            crate::hooks::display(&hook.webhook)
        ));
    }
    if let Some(hook) = &channel.json_webhook {
        out.push(format!("JSON ({})", crate::hooks::display(&hook.webhook)));
    }
    if out.is_empty() {
        "none".into()
    } else {
        out.join(" + ")
    }
}

async fn channel_page(server: &Server, req: &Req<'_>) -> Response {
    let (group, key) = (req.q("group"), req.q("key"));
    let Some(channel) = runtime_channel(server, group, key) else {
        return page(
            req,
            StatusCode::NOT_FOUND,
            "Not found",
            "<p>Channel not found. <a href=\"/channels\">Channels</a></p>",
        );
    };
    let q = format!("group={}&amp;key={}", esc(&enc(group)), esc(&enc(key)));
    let feeds = keep_of(Keep::Dates, channel.feeds.iter().map(String::as_str));
    let snapshots = feed_snapshots(server, feeds);
    let history = channel_history(server, &channel);
    let keys = [
        Some(channel.cache_key.as_str()),
        channel.legacy_cache_key.as_deref(),
    ];
    let posts: Vec<crate::sent::Record> = recent_posts(server, 2000)
        .into_iter()
        .filter(|p| keys.contains(&Some(p.channel.as_str())))
        .collect();
    let week_ago = chrono::Utc::now().timestamp_millis() - 7 * 86_400_000;
    let remembered: usize = history
        .values()
        .filter_map(Value::as_array)
        .map(Vec::len)
        .sum();
    let intervals: Vec<u64> = channel
        .feeds
        .iter()
        .map(|f| feed_interval(&channel, snapshots.get(f).unwrap_or(&Value::Null)).0)
        .collect();
    let (lo, hi) = (
        intervals.iter().min().copied().unwrap_or(0),
        intervals.iter().max().copied().unwrap_or(0),
    );
    let mut body = format!(
        "<p class=\"row\"><a class=\"button\" href=\"/channels/edit?{q}\">Edit</a>\
         <a class=\"button secondary\" href=\"/channel/history?{q}\">Delivery history</a>\
         <form method=\"post\" action=\"/channel/check\" class=\"inline\">{0}<button class=\"secondary\">Check now</button></form>\
         <form method=\"post\" action=\"/channels/pause\" class=\"inline\">{0}{1}{2}<button class=\"secondary\">{3}</button></form></p>{4}\
         <div class=\"cards\">",
        hidden("group", group) + &hidden("key", key),
        hidden("rev", &revision(&read_text(&server.paths.config))),
        hidden("pause", if channel.enabled { "1" } else { "0" }),
        if channel.enabled { "Pause" } else { "Resume" },
        if channel.enabled {
            ""
        } else {
            "<p class=\"notice warn\">This channel is paused: nothing is fetched or posted. When it goes on, it posts what its feeds still list and it has not posted yet.</p>"
        },
    );
    for (label, value, sub) in [
        (
            "Destination",
            destination(&channel),
            format!("key {}", channel.cache_key),
        ),
        (
            "Feeds",
            channel.feeds.len().to_string(),
            format!("max {} per run", channel.request_send),
        ),
        (
            "Checked every",
            if lo == hi {
                format!("{} min", minutes(lo))
            } else {
                format!("{}–{} min", minutes(lo), minutes(hi))
            },
            format!("TimeChecker {} min", channel.time_checker),
        ),
        (
            "Posts, 7 days",
            posts
                .iter()
                .filter(|p| p.sent_at >= week_ago)
                .count()
                .to_string(),
            format!("{} recorded", posts.len()),
        ),
        (
            "Remembered entries",
            remembered.to_string(),
            "in cache.json".into(),
        ),
    ] {
        let _ = write!(
            body,
            "<div class=\"card\"><span>{}</span><strong>{}</strong><small>{}</small></div>",
            esc(label),
            esc(&value),
            esc(&sub)
        );
    }
    if is_discord_webhook(&channel.webhook) {
        let (value, sub) = match webhook_info(channel.webhook.clone()).await {
            Hook::Ok { name, channel_id } => (name, format!("Discord channel {channel_id}")),
            Hook::Gone => (
                "deleted (404)".to_string(),
                "recreate it and update the URL".to_string(),
            ),
            Hook::Failed(why) => ("–".to_string(), format!("not checked: {why}")),
        };
        let _ = write!(
            body,
            "<div class=\"card\"><span>Webhook</span><strong>{}</strong><small>{}</small></div>",
            esc(&value),
            esc(&sub)
        );
    }
    body.push_str("</div>");
    let _ = write!(
        body,
        "<section><h2>Posts per day</h2><div class=\"panel\">{}</div></section>",
        days_chart(&posts)
    );
    body.push_str(&waiting_html(server, &channel, &snapshots, &history));
    body.push_str("<section><h2>Feeds</h2><table><thead><tr><th>Feed</th><th>Checked every</th><th>Why</th><th>Newest entry</th><th class=\"num\">Failures in a row</th><th class=\"num\">Remembered</th></tr></thead><tbody>");
    for (feed, ms) in channel.feeds.iter().zip(&intervals) {
        let snapshot = snapshots.get(feed).unwrap_or(&Value::Null);
        let (_, why) = feed_interval(&channel, snapshot);
        let newest = snapshot["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["isoDate"].as_str())
            .max()
            .map_or("–".into(), ago);
        let failures = snapshot["health"]["consecutiveFailures"]
            .as_u64()
            .unwrap_or(0);
        // A page's entries are remembered under the feed it led to.
        let source = snapshot["feed"]["url"]
            .as_str()
            .filter(|found| !found.is_empty())
            .unwrap_or(feed);
        let kept: usize = history
            .iter()
            .filter(|(k, _)| k.rsplit_once("::").map_or(k.as_str(), |(u, _)| u) == source)
            .filter_map(|(_, v)| v.as_array())
            .map(Vec::len)
            .sum();
        let _ = write!(
            body,
            "<tr{}><td><a href=\"/feed?url={}\">{}</a></td><td>{} min</td><td>{}</td><td>{}</td><td class=\"num\">{failures}</td><td class=\"num\">{kept}</td></tr>",
            if failures > 0 { " class=\"error\"" } else { "" },
            esc(&enc(feed)),
            esc(&short_url(feed)),
            minutes(*ms),
            esc(why),
            esc(&newest),
        );
    }
    body.push_str("</tbody></table></section>");
    let labels = channel_labels(server, &read_json(&server.paths.config));
    let _ = write!(
        body,
        "<section><h2>Recent posts</h2>{}<p><a href=\"/posts?channel={}\">All posts of this channel →</a></p></section>",
        posts_table(&posts.iter().take(10).cloned().collect::<Vec<_>>(), &labels),
        esc(&enc(&channel.cache_key)),
    );
    page(req, StatusCode::OK, &channel.label(), &body)
}

/// What a channel has collected and not posted yet, and when it will be
/// (`DigestAt`, `QuietHours.Collect`).
fn waiting_html(
    server: &Server,
    channel: &config::Channel,
    snapshots: &BTreeMap<String, Value>,
    history: &Map<String, Value>,
) -> String {
    let now = chrono::Utc::now();
    let next = match (&channel.digest_at, channel.quiet) {
        (Some(times), _) => times.around(now).1,
        (None, Some(quiet)) if quiet.collects() => match quiet.ends(now) {
            Some(end) => end.timestamp_millis() as u64,
            None => return String::new(),
        },
        _ => return String::new(),
    };
    let place = |feed: &str| crate::held::place(&channel.cache_key, feed);
    let places: Vec<String> = channel.feeds.iter().map(|feed| place(feed)).collect();
    let held = feed_snapshots(
        server,
        keep_of(Keep::Plain, places.iter().map(String::as_str)),
    );
    let mut waiting: Vec<Value> = Vec::new();
    for feed in &channel.feeds {
        let Some(items) = held
            .get(&place(feed))
            .and_then(|held| held["items"].as_array())
        else {
            continue;
        };
        // A page's entries are remembered under the feed it led to.
        let found = snapshots
            .get(feed)
            .and_then(|snapshot| snapshot["feed"]["url"].as_str())
            .filter(|found| !found.is_empty());
        let source = found.unwrap_or(feed);
        let sent: HashSet<&str> = history
            .iter()
            .filter(|(name, _)| {
                name.rsplit_once("::")
                    .is_some_and(|(feed, _)| feed == source)
            })
            .filter_map(|(_, ids)| ids.as_array())
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let entries = crate::parsers::finish(source, items.clone());
        waiting.extend(entries.into_iter().filter(|entry| {
            let known = crate::text::entry_identity(entry, false);
            let mut known =
                std::iter::once(known.as_str()).chain(crate::moved::former_identities(entry));
            let passes = channel
                .filter
                .as_ref()
                .is_none_or(|filter| filter.accepts(entry, source, now.timestamp_millis()));
            passes && !crate::moved::is_old(entry) && !known.any(|id| sent.contains(id))
        }));
    }
    waiting.sort_by(|a, b| b["isoDate"].as_str().cmp(&a["isoDate"].as_str()));
    let last = held.get(&crate::digest_at::place(&channel.cache_key));
    let last = last.and_then(|state| state["at"].as_u64());
    let last = last.map(|at| {
        format!(
            " <small class=\"muted\">(<span>the last one:</span> <span>{}</span>)</small>",
            esc(&ms_time(at))
        )
    });
    let mut out = format!(
        "<section><h2>Waits for the next message</h2><p><span>{}</span>{} · <span>{} entries</span></p>",
        esc(&ms_time(next)),
        last.unwrap_or_default(),
        waiting.len()
    );
    if !waiting.is_empty() {
        out.push_str("<table><thead><tr><th>Entry</th><th>Date</th></tr></thead><tbody>");
    }
    for entry in waiting.iter().take(50) {
        let link = js::to_string_or_empty(&entry["link"]);
        let title = esc(&js::to_string_or_empty(&entry["title"]));
        let _ = write!(
            out,
            "<tr><td>{}<br><small class=\"muted\">{}</small></td><td>{}</td></tr>",
            if link.starts_with("http") {
                format!("<a href=\"{}\" rel=\"noreferrer\">{title}</a>", esc(&link))
            } else {
                title
            },
            esc(&crate::things::site(&[entry]).unwrap_or_default()),
            esc(&entry["isoDate"].as_str().map_or("–".into(), ago)),
        );
    }
    if !waiting.is_empty() {
        out.push_str("</tbody></table>");
    }
    out + "</section>"
}

/// The worker's view of the channel at `group`/`key` (with `.env` resolved).
fn runtime_channel(server: &Server, group: &str, key: &str) -> Option<config::Channel> {
    let loaded = config::load(&server.paths.config).ok()?;
    let mut in_group = loaded
        .channels
        .into_iter()
        .filter(|c| c.source_key == group);
    match key.parse::<usize>() {
        Ok(index)
            if read_json(&server.paths.config)
                .get(group)
                .is_some_and(Value::is_array) =>
        {
            in_group.find(|c| c.position == index)
        }
        _ => in_group.find(|c| c.name.as_deref() == Some(key)),
    }
}

/// The key under which the channel's delivery history is stored now.
fn delivery_key(server: &Server, group: &str, key: &str) -> Option<String> {
    let channel = runtime_channel(server, group, key)?;
    let cache = read_json(&server.paths.cache);
    // A 2.x key still in use wins, as in the worker.
    Some(match &channel.legacy_cache_key {
        Some(legacy) if cache.get(&channel.cache_key).is_none() && cache.get(legacy).is_some() => {
            legacy.clone()
        }
        _ => channel.cache_key,
    })
}

/// The saved state (health, last entries) of every feed, the entries as far
/// as `keep` asks for them: they are nearly all of the file.
pub(super) fn feed_snapshots(
    server: &Server,
    keep: impl Fn(&str) -> Keep,
) -> BTreeMap<String, Value> {
    let path = crate::state::feed_state_path(&server.paths.cache);
    crate::feed_store::feeds_of(&path, keep)
        .into_iter()
        .map(|(url, feed)| (url, feed.whole()))
        .collect()
}

/// `what` of the entries of these feeds, nothing of the others'.
pub(super) fn keep_of<'a>(
    what: Keep,
    feeds: impl IntoIterator<Item = &'a str>,
) -> impl Fn(&str) -> Keep {
    let feeds: HashSet<&str> = feeds.into_iter().collect();
    move |feed| {
        if feeds.contains(feed) {
            what
        } else {
            Keep::Nothing
        }
    }
}

/// Current check interval of a feed (AdaptivePolling) and why.
fn feed_interval(channel: &config::Channel, snapshot: &Value) -> (u64, &'static str) {
    let max = channel.time_checker * 60_000;
    match &channel.adaptive {
        Some(adaptive) => {
            let items = snapshot["items"].as_array().cloned().unwrap_or_default();
            crate::adaptive::interval_ms(
                &items,
                chrono::Utc::now().timestamp_millis(),
                max,
                adaptive,
            )
        }
        None => (max, "TimeChecker"),
    }
}

fn minutes(ms: u64) -> String {
    let m = ms as f64 / 60_000.0;
    if (m - m.round()).abs() < 0.05 {
        format!("{m:.0}")
    } else {
        format!("{m:.1}")
    }
}

pub(super) fn find_channel(config: &Value, group: &str, key: &str) -> Option<Value> {
    match config.get(group)? {
        Value::Array(items) => items.get(key.parse::<usize>().ok()?).cloned(),
        Value::Object(map) => map.get(key).cloned(),
        _ => None,
    }
}

/// The channel at `key` of a group among those of the loaded config: its name,
/// or its number in a list.
pub(super) fn resolved<'a>(
    channels: &'a [config::Channel],
    config: &Value,
    group: &str,
    key: &str,
) -> Option<&'a config::Channel> {
    let named = config.get(group).is_some_and(Value::is_object);
    let mut in_group = channels.iter().filter(|c| c.source_key == group);
    if named {
        return in_group.find(|c| c.name.as_deref() == Some(key));
    }
    let position = key.parse::<usize>().ok()?;
    in_group.find(|c| c.position == position)
}

fn is_v2(config: &Value) -> bool {
    config["schemaVersion"] == json!(2)
}

/// Is this config.json one that the simple pages cannot change?
pub(super) fn is_second_format(path: &std::path::Path) -> bool {
    let text = read_text(path);
    // (A word that hardly any config.json has.)
    text.contains("schemaVersion") && serde_json::from_str(&text).is_ok_and(|config| is_v2(&config))
}

pub(super) fn channel_label(group: &str, key: &str, object_group: bool) -> String {
    if object_group {
        key.to_string()
    } else {
        format!("{group} #{}", key.parse::<usize>().map_or(0, |i| i + 1))
    }
}

async fn channels(server: &Server, req: &Req<'_>) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let rev = revision(&text);
    if is_v2(&config) {
        let mut body = String::from(
            "<p class=\"notice warn\">This config uses schema v2. Channels are listed read-only; edit them in <a href=\"/advanced\">Advanced</a>.</p><table><thead><tr><th>Channel</th><th>Feeds</th><th>Interval</th></tr></thead><tbody>",
        );
        for (i, c) in runtime_channels(&config).iter().enumerate() {
            let _ = write!(
                body,
                "<tr><td>{}</td><td class=\"num\">{}</td><td>{} min</td></tr>",
                esc(&c
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("Channel {}", i + 1))),
                c.feeds.len(),
                c.time_checker
            );
        }
        body.push_str("</tbody></table>");
        return page(req, StatusCode::OK, "Channels", &body);
    }
    let entries = channel_entries(&config);
    let first_group = config::channel_groups(&config)
        .first()
        .map_or_else(|| "channels".to_string(), |(g, _)| (*g).clone());
    let mut body = format!(
        "<p class=\"row\"><a class=\"button\" href=\"/channels/edit?new=1&amp;group={}\">Add channel</a><span class=\"muted\">{} channels. Changes are picked up by the worker on its next cycle.</span></p>",
        esc(&enc(&first_group)),
        entries.len()
    );
    body.push_str("<table><thead><tr><th>Channel</th><th>Sources</th><th>Destination</th><th>Checked every</th><th>Last post</th><th>Status</th><th></th></tr></thead><tbody>");
    let channels = config::load(&server.paths.config)
        .map(|c| c.channels)
        .unwrap_or_default();
    // `AdaptivePolling` takes a feed's interval from its entries' dates.
    let adaptive = channels.iter().filter(|c| c.adaptive.is_some());
    let feeds = adaptive.flat_map(|c| c.feeds.iter().map(String::as_str));
    let snapshots = feed_snapshots(server, keep_of(Keep::Dates, feeds));
    let posts = recent_posts(server, 2000);
    let hooks = webhook_infos(channels.iter().map(|c| c.webhook.clone()).collect()).await;
    for (group, key, raw) in &entries {
        let runtime = resolved(&channels, &config, group, key);
        let (interval, last_post, status) = match runtime {
            Some(channel) => {
                let ranges: Vec<u64> = channel
                    .feeds
                    .iter()
                    .map(|f| feed_interval(channel, snapshots.get(f).unwrap_or(&Value::Null)).0)
                    .collect();
                let (lo, hi) = (
                    ranges
                        .iter()
                        .min()
                        .copied()
                        .unwrap_or(channel.time_checker * 60_000),
                    ranges
                        .iter()
                        .max()
                        .copied()
                        .unwrap_or(channel.time_checker * 60_000),
                );
                let interval = if lo == hi {
                    format!("{} min", minutes(lo))
                } else {
                    format!("{}–{} min", minutes(lo), minutes(hi))
                };
                let keys = [
                    Some(channel.cache_key.as_str()),
                    channel.legacy_cache_key.as_deref(),
                ];
                let last = posts
                    .iter()
                    .find(|p| keys.contains(&Some(p.channel.as_str())));
                let last_post = last.map_or_else(
                    || "<span class=\"muted\">–</span>".to_string(),
                    |p| {
                        let time = chrono::DateTime::from_timestamp_millis(p.sent_at)
                            .map(|d| d.to_rfc3339())
                            .unwrap_or_default();
                        format!(
                            "{}<br><small class=\"muted\">{}</small>",
                            esc(&ago(&time)),
                            esc(js::prefix16(&js::to_string_or_empty(&p.entry["title"]), 60))
                        )
                    },
                );
                let failing = channel
                    .feeds
                    .iter()
                    .filter(|f| {
                        snapshots
                            .get(*f)
                            .and_then(|s| s["health"]["consecutiveFailures"].as_u64())
                            .unwrap_or(0)
                            > 0
                    })
                    .count();
                let status = if !channel.enabled {
                    "<span class=\"muted\">Paused</span>".to_string()
                } else if failing == 0 {
                    "<span class=\"good\">OK</span>".to_string()
                } else {
                    format!("<span class=\"bad\">{failing} failing</span>")
                };
                (interval, last_post, status)
            }
            None => ("–".into(), "–".into(), "–".into()),
        };
        let data = channel_data(raw);
        // (With those of the channels that its list names.)
        let feeds = runtime.map_or_else(|| feed_list(&data), |c| c.feeds.clone());
        let object_group = config.get(group).is_some_and(Value::is_object);
        let mut hosts: Vec<String> = feeds.iter().map(|f| host(f)).collect();
        hosts.dedup();
        let webhook = js::trimmed_str(data.get("Webhook").unwrap_or(&Value::Null)).is_some()
            || js::trimmed_str(js::path(raw, &["Discord", "Webhook"])).is_some();
        let telegram = js::trimmed_str(js::path(raw, &["Telegram", "ChatID"])).is_some();
        let thread = js::to_string_or_empty(data.get("Thread").unwrap_or(&Value::Null));
        let mut dest = Vec::new();
        if webhook {
            dest.push(if thread.is_empty() {
                "Discord".to_string()
            } else {
                format!("Discord thread {thread}")
            });
        }
        if telegram {
            dest.push("Telegram".into());
        }
        for chat in [crate::hooks::Chat::Slack, crate::hooks::Chat::Mattermost] {
            if crate::hooks::ChatHook::from_channel(raw, chat).is_some() {
                dest.push(chat.key().into());
            }
        }
        if crate::hooks::json_webhook(raw).is_some() {
            dest.push("JSON".into());
        }
        let q = format!("group={}&amp;key={}", esc(&enc(group)), esc(&enc(key)));
        let dest_html = format!(
            "{}{}",
            esc(&if dest.is_empty() {
                "none".to_string()
            } else {
                dest.join(" + ")
            }),
            runtime
                .and_then(|c| hooks.get(&c.webhook))
                .map_or(String::new(), |h| format!("<br>{}", h.html()))
        );
        let _ = write!(
            body,
            "<tr><td><a href=\"/channel?{q}\">{}</a>{}</td><td><strong>{}</strong> <span class=\"muted\">{}</span></td><td>{}</td><td>{interval}</td><td>{last_post}</td><td>{status}</td>\
             <td class=\"actions\"><a href=\"/channels/edit?{q}\">Edit</a>\
             <form method=\"post\" action=\"/channels/duplicate\" class=\"inline\">{}{}{}<button class=\"link\">Duplicate</button></form>\
             <a class=\"danger\" href=\"/channels/delete?{q}\">Delete</a></td></tr>",
            esc(&runtime
                .and_then(|c| c.display.clone())
                .unwrap_or_else(|| channel_label(group, key, object_group))),
            if runtime.is_some_and(|c| c.display.is_some()) {
                format!(
                    "<br><small class=\"muted\">{}</small>",
                    esc(&channel_label(group, key, object_group))
                )
            } else {
                String::new()
            },
            feeds.len(),
            esc(&hosts.into_iter().take(3).collect::<Vec<_>>().join(", ")),
            dest_html,
            hidden("rev", &rev),
            hidden("group", group),
            hidden("key", key),
        );
    }
    body.push_str("</tbody></table>");
    body.push_str(&opml_section(&entries, &config, &rev));
    page(req, StatusCode::OK, "Channels", &body)
}

/// OPML: every channel's feeds as a file, and a pasted OPML file's feeds
/// added to one channel.
fn opml_section(entries: &[(String, String, Value)], config: &Value, rev: &str) -> String {
    let mut options = String::new();
    for (i, (group, key, _)) in entries.iter().enumerate() {
        let object = config.get(group).is_some_and(Value::is_object);
        let _ = write!(
            options,
            "<option value=\"{i}\">{}</option>",
            esc(&channel_label(group, key, object))
        );
    }
    format!(
        "<h2>OPML</h2><p class=\"row\"><a class=\"button secondary\" href=\"/channels/opml\">Export OPML</a>\
         <span class=\"muted\">Every channel's feeds as one file, a folder per channel.</span></p>\
         <form method=\"post\" action=\"/channels/import-opml\" class=\"stack\">{}\
         <label>Add the feeds of an OPML file to <select name=\"channel\">{options}</select></label>\
         <label>OPML text<textarea name=\"opml\" rows=\"6\" placeholder=\"&lt;opml version=&quot;2.0&quot;&gt;…\"></textarea></label>\
         <p class=\"muted\">Feeds the channel already has are skipped. Like saving the channel, adding feeds keeps its delivery history.</p>\
         <div class=\"row\"><button>Add feeds</button></div></form>",
        hidden("rev", rev)
    )
}

fn channels_opml(server: &Server) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    // (Once each: not again in a channel that only follows others.)
    let own = |c: &config::Channel| {
        let feeds = c
            .feeds
            .iter()
            .filter(|feed| !c.borrowed.contains_key(*feed));
        feeds.cloned().collect::<Vec<_>>()
    };
    let channels: Vec<(String, Vec<String>)> = runtime_channels(&config)
        .iter()
        .map(|c| (c.label(), own(c)))
        .filter(|(_, feeds)| !feeds.is_empty())
        .collect();
    let created = chrono::Utc::now().to_rfc2822();
    Response::builder()
        .header(header::CONTENT_TYPE, "text/x-opml; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"xfeeder.opml\"",
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(crate::opml::export(&channels, &created)))
        .expect("response")
}

fn channels_import_opml(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/channels", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/channels", STALE, true);
    }
    if is_v2(&config) {
        return redirect("/channels", "Schema v2: edit channels in Advanced.", true);
    }
    let entries = channel_entries(&config);
    let Some((group, key, raw)) = req
        .f("channel")
        .parse::<usize>()
        .ok()
        .and_then(|i| entries.get(i).cloned())
    else {
        return redirect("/channels", "Channel not found.", true);
    };
    let found = match crate::opml::feeds(req.f("opml")) {
        Ok(found) => found,
        Err(message) => return redirect("/channels", &message, true),
    };
    let existing = feed_list(&channel_data(&raw));
    let (usable, unusable): (Vec<String>, Vec<String>) =
        found.into_iter().partition(|url| config::is_http(url));
    let (known, new): (Vec<String>, Vec<String>) =
        usable.into_iter().partition(|url| existing.contains(url));
    let object = config.get(&group).is_some_and(Value::is_object);
    let label = channel_label(&group, &key, object);
    let summary = format!(
        "{} already in the channel, {} not an http(s), rsshub:// or steampics:// address",
        known.len(),
        unusable.len()
    );
    if new.is_empty() {
        return redirect(
            "/channels",
            &format!("No new feeds for {label} ({summary})."),
            true,
        );
    }
    let mut form = ChannelForm::from_value(&group, &key, &raw);
    form.sources = existing
        .iter()
        .chain(new.iter())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    let mut value = match form.build(Some(&raw)) {
        Ok(value) => value,
        Err(message) => return redirect("/channels", &message, true),
    };
    keep_delivery_key(server, &config, Some((&group, &key)), &mut value);
    if let Err(message) = place(&mut config, Some((&group, &key)), &group, &key, value) {
        return redirect("/channels", &message, true);
    }
    match server.store(&config, &text, true) {
        Ok(()) => redirect(
            "/channels",
            &format!("Added {} feed(s) to {label} ({summary}).", new.len()),
            false,
        ),
        Err(p) => redirect("/channels", &p.errors.join("; "), true),
    }
}

#[derive(Default, Debug)]
struct ChannelForm {
    orig_group: String,
    orig_key: String,
    group: String,
    name: String,
    label: String,
    webhook: String,
    thread: String,
    forum_tags: String,
    /// [`SENDER`].
    sender: [String; 2],
    sources: String,
    time_checker: String,
    request_send: String,
    first_run_send: String,
    digest_from: String,
    /// `DigestAt`, parted by commas.
    digest_at: String,
    include: String,
    exclude: String,
    fields: String,
    case_sensitive: bool,
    skip_expired: bool,
    show_match: bool,
    /// [`LIMITS`].
    limits: [String; LIMITS.len()],
    /// [`SWITCHES`]: "" (as in `ChannelDefaults`), "1" (on), "0" (off) or,
    /// for `FullText`, "short".
    switches: [String; SWITCHES.len()],
    quiet: QuietForm,
    extra: String,
    accept: bool,
}

/// The numbers among the filters: the key, the field, its name and a hint.
const LIMITS: [(&str, &str, &str, &str); 3] = [
    (
        "MaxAgeHours",
        "max_age",
        "Max age (hours)",
        "Skip older entries. Empty = no limit.",
    ),
    (
        "MaxPrice",
        "max_price",
        "Max price",
        "Skip what says it costs more, in its own currency. Empty = no limit.",
    ),
    (
        "MinDiscount",
        "min_discount",
        "Min discount (%)",
        "Skip what says it is less off. Empty = no limit.",
    ),
];

/// `QuietHours` in the form. `mode`: "" (posts wait), "digest" or "silent".
#[derive(Default, Debug)]
struct QuietForm {
    from: String,
    to: String,
    offset: String,
    mode: String,
    /// `Collect`: "1" or "".
    collect: String,
}

impl QuietForm {
    /// `None` for a value the fields cannot show: it stays in the JSON box.
    fn from_value(quiet: &Value) -> Option<Self> {
        let quiet = quiet.as_object()?;
        let known = ["From", "To", "UtcOffset", "Digest", "Collect", "Silent"];
        if quiet.keys().any(|k| !known.contains(&k.as_str())) {
            return None;
        }
        let text = |key: &str| quiet.get(key).map_or(Some(""), Value::as_str);
        let on = |key: &str| quiet.get(key).map_or(Some(false), Value::as_bool);
        // A time field shows only HH:MM, and would lose "7:00".
        let time = |key: &str| {
            text(key)
                .filter(|t| t.len() == 5 && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok())
        };
        Some(Self {
            from: time("From")?.into(),
            to: time("To")?.into(),
            offset: text("UtcOffset")?.into(),
            mode: match (on("Digest")?, on("Silent")?) {
                (false, false) => "",
                (true, false) => "digest",
                (false, true) => "silent",
                (true, true) => return None,
            }
            .into(),
            collect: match (on("Collect")?, on("Silent")?) {
                (true, true) => return None,
                (collect, _) => if collect { "1" } else { "" }.into(),
            },
        })
    }

    fn build(&self) -> Result<Option<Value>, String> {
        if self.from.is_empty() && self.to.is_empty() {
            return Ok(None);
        }
        let mut quiet = json!({ "From": self.from, "To": self.to });
        if !self.offset.is_empty() {
            quiet["UtcOffset"] = json!(self.offset);
        }
        match self.mode.as_str() {
            "digest" => quiet["Digest"] = json!(true),
            "silent" => quiet["Silent"] = json!(true),
            _ => {}
        }
        if self.collect == "1" && self.mode != "silent" {
            quiet["Collect"] = json!(true);
        }
        if crate::quiet::QuietHours::from_channel(&json!({ "QuietHours": quiet })).is_none() {
            return Err("Quiet hours need two different times (HH:MM) and, if set, a UTC offset like +01:00.".into());
        }
        Ok(Some(quiet))
    }
}

fn lines(value: &Value) -> String {
    match value {
        Value::Array(items) => items
            .iter()
            .map(js::to_string_or_empty)
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => js::to_string_or_empty(other),
    }
}

fn split_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !out.iter().any(|l| l == line) {
            out.push(line.to_string());
        }
    }
    out
}

impl ChannelForm {
    fn from_value(group: &str, key: &str, raw: &Value) -> Self {
        let data = channel_data(raw);
        let get = |k: &str| data.get(k).map_or(String::new(), js::to_string_or_empty);
        let filters = data.get("Filters").cloned().unwrap_or(Value::Null);
        let mut extra = data.clone();
        for k in HANDLED.iter().chain(["Filters"].iter()) {
            extra.shift_remove(*k);
        }
        let known_filter = |key: &str| {
            [
                "Include",
                "Exclude",
                "Fields",
                "CaseSensitive",
                "SkipExpired",
                "ShowMatch",
            ]
            .contains(&key)
                || LIMITS.iter().any(|(limit, ..)| *limit == key)
        };
        // (`{ "title": …, "author": … }` has no line of its own.)
        let object = |key: &str| {
            let rules = js::get(&filters, key);
            let rules = rules
                .as_array()
                .map_or(std::slice::from_ref(rules), Vec::as_slice);
            rules.iter().any(Value::is_object)
        };
        let filter_extra = object("Include")
            || object("Exclude")
            || filters
                .as_object()
                .is_some_and(|f| f.keys().any(|k| !known_filter(k)));
        if filter_extra {
            // Unknown filter keys: keep the whole object in the JSON box.
            extra.insert("Filters".into(), filters.clone());
        }
        let filters = if filter_extra { Value::Null } else { filters };
        let switches = SWITCHES.map(|(key, _, _)| match extra.get(key) {
            Some(&Value::Bool(on)) => {
                extra.shift_remove(key);
                if on { "1" } else { "0" }.to_string()
            }
            Some(Value::String(only)) if key == "FullText" && only == "short" => {
                extra.shift_remove(key);
                "short".to_string()
            }
            _ => String::new(),
        });
        let quiet = extra.get("QuietHours").and_then(QuietForm::from_value);
        if quiet.is_some() {
            extra.shift_remove("QuietHours");
        }
        // Not ids: they stay in the JSON box.
        let forum_tags = crate::forum::tags(raw).join(", ");
        if !forum_tags.is_empty() {
            extra.shift_remove("ForumTags");
        }
        // With an offset, or not valid: in the JSON box.
        let set = extra.get("DigestAt").filter(|set| {
            let one = |time: &Value| time.is_string();
            one(set) || set.as_array().is_some_and(|times| times.iter().all(one))
        });
        let digest_at = set.map(lines).unwrap_or_default().replace('\n', ", ");
        if !digest_at.is_empty() {
            extra.shift_remove("DigestAt");
        }
        let sender = SENDER.map(|(key, _)| match extra.get(key) {
            Some(Value::String(text)) => {
                let text = text.clone();
                extra.shift_remove(key);
                text
            }
            _ => String::new(),
        });
        Self {
            orig_group: group.into(),
            orig_key: key.into(),
            group: group.into(),
            name: key.into(),
            label: get("Label"),
            webhook: get("Webhook"),
            thread: get("Thread"),
            forum_tags,
            sender,
            sources: feed_list(&data).join("\n"),
            time_checker: get("TimeChecker"),
            request_send: get("RequestSend"),
            first_run_send: get("FirstRunSend"),
            digest_from: get("DigestFrom"),
            digest_at,
            include: lines(js::get(&filters, "Include")),
            exclude: lines(js::get(&filters, "Exclude")),
            fields: lines(js::get(&filters, "Fields")).replace('\n', ", "),
            case_sensitive: js::get(&filters, "CaseSensitive") == &Value::Bool(true),
            skip_expired: js::get(&filters, "SkipExpired") == &Value::Bool(true),
            show_match: js::get(&filters, "ShowMatch") == &Value::Bool(true),
            limits: LIMITS.map(|(key, ..)| js::to_string_or_empty(js::get(&filters, key))),
            switches,
            quiet: quiet.unwrap_or_default(),
            extra: if extra.is_empty() {
                String::new()
            } else {
                serde_json::to_string_pretty(&Value::Object(extra)).unwrap_or_default()
            },
            accept: false,
        }
    }

    fn from_post(req: &Req) -> Self {
        let f = |k: &str| req.f(k).trim().to_string();
        Self {
            orig_group: req.f("orig_group").into(),
            orig_key: req.f("orig_key").into(),
            group: f("group"),
            name: f("name"),
            label: f("label"),
            webhook: f("webhook"),
            thread: f("thread"),
            forum_tags: f("forum_tags"),
            sender: SENDER.map(|(_, field)| f(field)),
            sources: req.f("sources").into(),
            time_checker: f("time_checker"),
            request_send: f("request_send"),
            first_run_send: f("first_run_send"),
            digest_from: f("digest_from"),
            digest_at: f("digest_at"),
            include: req.f("include").into(),
            exclude: req.f("exclude").into(),
            fields: f("fields"),
            case_sensitive: req.checked("case_sensitive"),
            skip_expired: req.checked("skip_expired"),
            show_match: req.checked("show_match"),
            limits: LIMITS.map(|(_, field, ..)| f(field)),
            switches: SWITCHES.map(|(_, field, _)| f(field)),
            quiet: QuietForm {
                from: f("quiet_from"),
                to: f("quiet_to"),
                offset: f("quiet_offset"),
                mode: f("quiet_mode"),
                collect: f("quiet_collect"),
            },
            extra: req.f("extra").into(),
            accept: req.checked("accept"),
        }
    }

    /// Channel object from the form, keeping the original key order and
    /// feed key. `original` is the entry being edited, if any.
    fn build(&self, original: Option<&Value>) -> Result<Value, String> {
        let extra = match self.extra.trim() {
            "" => Map::new(),
            text => match serde_json::from_str::<Value>(text) {
                Ok(Value::Object(map)) => map,
                Ok(_) => return Err("“Other settings” must be a JSON object { … }.".into()),
                Err(e) => {
                    return Err(format!(
                        "“Other settings” is not valid JSON: {}",
                        config_check::json_problem(text, &e)
                    ));
                }
            },
        };
        let original = original.map(channel_data).unwrap_or_default();
        let feed_key = FEED_KEYS
            .iter()
            .find(|k| original.contains_key(**k))
            .copied()
            .unwrap_or("RSS");
        let sources = split_lines(&self.sources);
        if sources.is_empty() {
            return Err("Add at least one source URL.".into());
        }
        for url in &sources {
            if !url.starts_with("http://")
                && !url.starts_with("https://")
                && !crate::steam_pics::is_url(url)
                && !crate::rsshub::is_url(url)
                && !crate::trouble::is_url(url)
            {
                return Err(format!(
                    "Not an http(s), steampics:// or rsshub:// URL: {url}"
                ));
            }
        }
        let number = |label: &str, text: &str| -> Result<Option<Value>, String> {
            if text.is_empty() {
                return Ok(None);
            }
            text.parse::<u64>()
                .map(|n| Some(json!(n)))
                .map_err(|_| format!("{label} must be a whole number."))
        };
        let mut handled: Map<String, Value> = Map::new();
        if !self.label.is_empty() {
            handled.insert("Label".into(), json!(self.label));
        }
        handled.insert(feed_key.into(), json!(sources));
        if !self.webhook.is_empty() {
            handled.insert("Webhook".into(), json!(self.webhook));
        }
        if !self.thread.is_empty() {
            handled.insert("Thread".into(), json!(self.thread));
        }
        if !self.forum_tags.is_empty() {
            let tags = crate::forum::tags(&json!({ "ForumTags": self.forum_tags }));
            let written = self.forum_tags.split([',', ' ']);
            if tags.len() != written.filter(|tag| !tag.is_empty()).count() {
                return Err("Forum tags must be at most five ids (whole numbers).".into());
            }
            // As it was written, when it says the same.
            let as_before = crate::forum::tags(&Value::Object(original.clone())) == tags;
            let before = original.get("ForumTags").filter(|_| as_before);
            handled.insert("ForumTags".into(), before.cloned().unwrap_or(json!(tags)));
        }
        for ((key, _), text) in SENDER.iter().zip(&self.sender) {
            if !text.is_empty() {
                handled.insert((*key).into(), json!(text));
            }
        }
        for (key, label, text) in [
            ("TimeChecker", "Check every", &self.time_checker),
            ("RequestSend", "Max entries per run", &self.request_send),
            ("FirstRunSend", "First-run send", &self.first_run_send),
            ("DigestFrom", "One message from", &self.digest_from),
        ] {
            if let Some(v) = number(label, text)? {
                handled.insert(key.into(), v);
            }
        }
        let times: Vec<&str> = self.digest_at.split(',').map(str::trim).collect();
        let times: Vec<&str> = times.into_iter().filter(|t| !t.is_empty()).collect();
        if !times.is_empty() {
            let set = match times.as_slice() {
                [one] => json!(one),
                many => json!(many),
            };
            let raw = json!({ "DigestAt": set });
            if crate::digest_at::Times::from_channel(&raw).is_none() {
                return Err("“One message at” takes times like 18:00 or Fri 18:00.".into());
            }
            handled.insert("DigestAt".into(), set);
        }
        let mut filters = Map::new();
        let include = split_lines(&self.include);
        let exclude = split_lines(&self.exclude);
        let fields: Vec<String> = self
            .fields
            .split(',')
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(str::to_string)
            .collect();
        if !include.is_empty() {
            filters.insert("Include".into(), json!(include));
        }
        if !exclude.is_empty() {
            filters.insert("Exclude".into(), json!(exclude));
        }
        if !fields.is_empty() {
            filters.insert("Fields".into(), json!(fields));
        }
        if self.case_sensitive {
            filters.insert("CaseSensitive".into(), json!(true));
        }
        for ((key, _, label, _), written) in LIMITS.iter().zip(&self.limits) {
            // (Whole as it was written: 48, not 48.0.)
            let limit = match written.replace(',', ".") {
                none if none.is_empty() => continue,
                written => serde_json::from_str::<serde_json::Number>(&written),
            };
            let limit = limit.ok().filter(|n| n.as_f64().is_some_and(|n| n > 0.0));
            let limit = limit.ok_or_else(|| format!("{label} must be a number above 0."))?;
            filters.insert((*key).into(), Value::Number(limit));
        }
        if self.skip_expired {
            filters.insert("SkipExpired".into(), json!(true));
        }
        if self.show_match {
            filters.insert("ShowMatch".into(), json!(true));
        }
        if !filters.is_empty() {
            if extra.contains_key("Filters") {
                return Err("Filters are set both in the form and in “Other settings”.".into());
            }
            handled.insert("Filters".into(), Value::Object(filters));
        }
        for ((key, _, _), chosen) in SWITCHES.iter().zip(&self.switches) {
            let value = match chosen.as_str() {
                "1" => json!(true),
                "0" => json!(false),
                "short" if *key == "FullText" => json!("short"),
                _ => continue,
            };
            handled.insert((*key).into(), value);
        }
        if let Some(quiet) = self.quiet.build()? {
            handled.insert("QuietHours".into(), quiet);
        }
        for key in handled.keys() {
            if extra.contains_key(key) {
                return Err(format!(
                    "“{key}” is set both in the form and in “Other settings”."
                ));
            }
        }
        let mut out = Map::new();
        for key in original.keys() {
            if let Some(v) = handled.get(key).or_else(|| extra.get(key)) {
                out.insert(key.clone(), v.clone());
            }
        }
        for (key, value) in handled.iter().chain(extra.iter()) {
            if !out.contains_key(key) {
                out.insert(key.clone(), value.clone());
            }
        }
        Ok(Value::Object(out))
    }
}

fn group_names(config: &Value) -> Vec<String> {
    config::channel_groups(config)
        .into_iter()
        .map(|(g, _)| g.clone())
        .collect()
}

fn channel_form_html(form: &ChannelForm, rev: &str, groups: &[String], notice: &str) -> String {
    let mut out = String::from(notice);
    out.push_str("<form method=\"post\" action=\"/channels/save\" class=\"stack\">");
    out.push_str(&hidden("rev", rev));
    out.push_str(&hidden("orig_group", &form.orig_group));
    out.push_str(&hidden("orig_key", &form.orig_key));
    let _ = write!(
        out,
        "<fieldset><legend>Channel</legend><div class=\"grid2\">\
         <label>Group<input name=\"group\" value=\"{}\" list=\"groups\" required><small>Existing group, or a new one starting with “channels”.</small></label>\
         <datalist id=\"groups\">{}</datalist>{}{}</div></fieldset>",
        esc(&form.group),
        groups
            .iter()
            .map(|g| format!("<option value=\"{}\">", esc(g)))
            .collect::<String>(),
        text_input(
            "Name",
            "name",
            &form.name,
            "Used only in named groups (JSON objects); array groups number channels automatically.",
            "text"
        ),
        text_input(
            "Display name",
            "label",
            &form.label,
            "Shown in the dashboard and logs, e.g. Changelog. Can be changed at any time: it does not affect the delivery history.",
            "text"
        ),
    );
    let feed_links: String = split_lines(&form.sources)
        .iter()
        .map(|url| {
            format!(
                "<li><a href=\"/feed?url={}\">{}</a></li>",
                esc(&enc(url)),
                esc(&short_url(url))
            )
        })
        .collect();
    let rows = split_lines(&form.sources).len().clamp(4, 20) as u32 + 1;
    let _ = write!(
        out,
        "<fieldset><legend>Sources</legend>{}{}</fieldset>",
        textarea(
            "Feed URLs",
            "sources",
            &form.sources,
            rows,
            "One URL per line: RSS, Atom, JSON Feed, YouTube or a web page with a feed link."
        ),
        if feed_links.is_empty() {
            String::new()
        } else {
            format!(
                "<details><summary>Feed details and test</summary><ul class=\"feeds\">{feed_links}</ul></details>"
            )
        }
    );
    let _ = write!(
        out,
        "<fieldset><legend>Discord</legend><div class=\"grid2\">{}{}{}</div><div class=\"grid2\">{}{}</div></fieldset>",
        text_input(
            "Webhook URL",
            "webhook",
            &form.webhook,
            "Or ${ENV_NAME} to read it from .env.",
            "text"
        ),
        text_input(
            "Thread ID",
            "thread",
            &form.thread,
            "A thread or forum post to write into (optional). In a forum channel without it each post opens its own.",
            "text"
        ),
        text_input(
            "Forum tags",
            "forum_tags",
            &form.forum_tags,
            "IDs of the tags such posts get, at most five, with commas (optional).",
            "text"
        ),
        text_input(
            "Name of the sender",
            "username",
            &form.sender[0],
            "Over the posts instead of the webhook's name (optional). {site}, {author} and {subject} are those of the entry.",
            "text"
        ),
        text_input(
            "Picture of the sender",
            "avatar_url",
            &form.sender[1],
            "Address of an image, next to that name (optional). {site} is the entry's.",
            "text"
        ),
    );
    let _ = write!(
        out,
        "<fieldset><legend>Schedule</legend><div class=\"grid2\">{}{}{}{}{}</div></fieldset>",
        text_input(
            "Check every (minutes)",
            "time_checker",
            &form.time_checker,
            "Empty = default (30).",
            "number"
        ),
        text_input(
            "Max entries per run",
            "request_send",
            &form.request_send,
            "Empty = default (5).",
            "number"
        ),
        text_input(
            "First-run send",
            "first_run_send",
            &form.first_run_send,
            "Newest N entries posted when a feed is first seen. Empty = global setting.",
            "number"
        ),
        text_input(
            "One message from",
            "digest_from",
            &form.digest_from,
            "That many new entries of a feed at once are one message that lists them. Empty = a post for each.",
            "number"
        ),
        text_input(
            "One message at",
            "digest_at",
            &form.digest_at,
            "Everything new as one list at these times, like 08:00, 18:00 or Fri 18:00. Empty = posts at once.",
            "text"
        ),
    );
    let _ = write!(
        out,
        "<fieldset><legend>Filters</legend><div class=\"grid2\">{}{}</div><div class=\"grid3\">{}{}{}</div></fieldset>",
        textarea(
            "Include (any of)",
            "include",
            &form.include,
            3,
            "One phrase per line; /regex/ allowed. Empty = everything."
        ),
        textarea(
            "Exclude",
            "exclude",
            &form.exclude,
            3,
            "One phrase per line; /regex/ allowed."
        ),
        text_input(
            "Fields",
            "fields",
            &form.fields,
            "Comma-separated, e.g. title, contentSnippet. Empty = title and summary.",
            "text"
        ),
        LIMITS
            .iter()
            .zip(&form.limits)
            .map(|((_, field, label, hint), value)| text_input(label, field, value, hint, "text"))
            .collect::<String>(),
        checkbox("Case-sensitive", "case_sensitive", form.case_sensitive)
            + &checkbox(
                "Skip offers that are over",
                "skip_expired",
                form.skip_expired
            )
            + &checkbox(
                "Show the words that were found",
                "show_match",
                form.show_match
            ),
    );
    let hints = [
        "No push and no sound on Discord and Telegram.",
        "For entries without a picture: the one the article names for link previews.",
        "For entries with little text of their own, or only its beginning.",
        "On Discord: the beginning is in view, and “Read more” shows the rest.",
        "With Discord's own player in the post, in place of a picture and a button.",
        "The post of an entry with a sound file gets a player, in place of a picture and a button.",
    ];
    let switches: String = SWITCHES
        .iter()
        .zip(&form.switches)
        .zip(hints)
        .map(|(((_, field, label), chosen), hint)| {
            let mut options = vec![
                ("", "As in the channel defaults"),
                ("1", "On"),
                ("0", "Off"),
            ];
            if *field == "full_text" {
                options.insert(2, ("short", "Only for entries with little text"));
            }
            select(label, field, &options, chosen, hint)
        })
        .collect();
    let _ = write!(
        out,
        "<fieldset><legend>Posts</legend><div class=\"grid3\">{switches}</div></fieldset>\
         <fieldset><legend>Quiet hours</legend><div class=\"grid2\">{}{}{}{}{}</div></fieldset>",
        text_input("From", "quiet_from", &form.quiet.from, "", "time"),
        text_input("To", "quiet_to", &form.quiet.to, "", "time"),
        select(
            "In these hours",
            "quiet_mode",
            &[
                ("", "Posts wait for the end"),
                ("digest", "Posts wait, then come as one list"),
                ("silent", "Posts come without a sound"),
            ],
            &form.quiet.mode,
            "Both times empty = no quiet hours."
        ),
        select(
            "Feeds in these hours",
            "quiet_collect",
            &[
                ("", "Are checked when they end"),
                ("1", "Are checked, so that nothing is missed"),
            ],
            &form.quiet.collect,
            "A feed with few entries drops some by the morning. Not for posts without a sound."
        ),
        text_input(
            "UTC offset",
            "quiet_offset",
            &form.quiet.offset,
            "Like +01:00. Empty = the server's local time.",
            "text"
        ),
    );
    let _ = write!(
        out,
        "<fieldset><legend>Other settings</legend>{}</fieldset>",
        textarea(
            "JSON",
            "extra",
            &form.extra,
            8,
            "Remaining channel keys (Telegram, Discord, Scrapling, ...) as a JSON object. Kept as is."
        )
    );
    let _ = write!(
        out,
        "<div class=\"row\">{}<button>Save channel</button><a href=\"/channels\">Cancel</a></div></form>",
        checkbox("Save despite warnings", "accept", form.accept)
    );
    out
}

fn channel_edit(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    if is_v2(&config) {
        return redirect("/channels", "Schema v2: edit channels in Advanced.", true);
    }
    let groups = group_names(&config);
    let (form, title) = if req.q("new") == "1" {
        let group = if req.q("group").is_empty() {
            "channels".to_string()
        } else {
            req.q("group").to_string()
        };
        let mut form = ChannelForm::from_value("", "", &json!({}));
        form.group = group;
        form.name = String::new();
        (form, "New channel".to_string())
    } else {
        let (group, key) = (req.q("group"), req.q("key"));
        let Some(raw) = find_channel(&config, group, key) else {
            return redirect(
                "/channels",
                "Channel not found (the config may have changed).",
                true,
            );
        };
        let object_group = config.get(group).is_some_and(Value::is_object);
        let mut form = ChannelForm::from_value(group, key, &raw);
        if !object_group {
            form.name = String::new();
        }
        (
            form,
            format!("Edit {}", channel_label(group, key, object_group)),
        )
    };
    let body = channel_form_html(&form, &revision(&text), &groups, "");
    page(req, StatusCode::OK, &title, &body)
}

/// Put `value` at `group`/`name`, moving it from `orig` when given.
pub(super) fn place(
    config: &mut Value,
    orig: Option<(&str, &str)>,
    group: &str,
    name: &str,
    value: Value,
) -> Result<(), String> {
    match config.get(group) {
        Some(existing) if !config::is_channel_group(group, existing) => {
            return Err(format!(
                "“{group}” is another configuration field, not a channel group."
            ));
        }
        None if !config::is_channel_group(group, &json!([])) => {
            return Err("New groups must be named “channels…” (for example channels2).".into());
        }
        _ => {}
    }
    let object_group = config.get(group).is_some_and(Value::is_object);
    if let Some((og, ok)) = orig
        && og == group
        && (!object_group || ok == name)
    {
        match config.get_mut(group) {
            Some(Value::Array(items)) => {
                let slot = ok
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| items.get_mut(i))
                    .ok_or("Channel not found.")?;
                *slot = value;
            }
            Some(Value::Object(map)) => {
                map.insert(name.into(), value);
            }
            _ => return Err("Channel not found.".into()),
        }
        return Ok(());
    }
    if object_group {
        if name.is_empty() {
            return Err("Enter a name: this group stores channels by name.".into());
        }
        if config[group].get(name).is_some() {
            return Err(format!(
                "A channel named “{name}” already exists in {group}."
            ));
        }
    }
    if let Some((og, ok)) = orig {
        remove(config, og, ok)?;
    }
    match config
        .as_object_mut()
        .map(|root| root.entry(group).or_insert_with(|| json!([])))
    {
        Some(Value::Array(items)) => items.push(value),
        Some(Value::Object(map)) => {
            map.insert(name.into(), value);
        }
        _ => return Err("Config root must be a JSON object.".into()),
    }
    Ok(())
}

pub(super) fn remove(config: &mut Value, group: &str, key: &str) -> Result<Value, String> {
    let removed = match config.get_mut(group) {
        Some(Value::Array(items)) => {
            let index = key
                .parse::<usize>()
                .ok()
                .filter(|i| *i < items.len())
                .ok_or("Channel not found.")?;
            items.remove(index)
        }
        Some(Value::Object(map)) => map.shift_remove(key).ok_or("Channel not found.")?,
        _ => return Err("Channel not found.".into()),
    };
    let empty = match &config[group] {
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    };
    // An empty group not named channels* would no longer be recognised.
    if empty
        && !group.to_lowercase().starts_with("channels")
        && let Some(root) = config.as_object_mut()
    {
        root.shift_remove(group);
    }
    Ok(removed)
}

fn channel_save(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect(
            "/channels",
            "config.json is not valid JSON; fix it in Advanced.",
            true,
        );
    };
    let rev = revision(&text);
    let form = ChannelForm::from_post(req);
    let groups = group_names(&config);
    let title = if form.orig_group.is_empty() {
        "New channel".to_string()
    } else {
        "Edit channel".to_string()
    };
    let fail = |message: String, form: &ChannelForm| {
        let notice = format!("<p class=\"notice error\">{}</p>", esc(&message));
        page(
            req,
            StatusCode::BAD_REQUEST,
            &title,
            &channel_form_html(form, &rev, &groups, &notice),
        )
    };
    if stale(req, &rev) {
        return fail(STALE.into(), &form);
    }
    let orig =
        (!form.orig_group.is_empty()).then_some((form.orig_group.as_str(), form.orig_key.as_str()));
    let original = orig.and_then(|(g, k)| find_channel(&config, g, k));
    if orig.is_some() && original.is_none() {
        return fail("The channel no longer exists.".into(), &form);
    }
    let mut value = match form.build(original.as_ref()) {
        Ok(v) => v,
        Err(message) => return fail(message, &form),
    };
    keep_delivery_key(server, &config, orig, &mut value);
    if let Err(message) = place(&mut config, orig, &form.group, &form.name, value) {
        return fail(message, &form);
    }
    match server.store(&config, &text, form.accept) {
        Ok(()) => redirect("/channels", "Channel saved.", false),
        Err(problems) => {
            let notice = problems_html(&problems, true);
            page(
                req,
                StatusCode::UNPROCESSABLE_ENTITY,
                &title,
                &channel_form_html(&form, &rev, &groups, &notice),
            )
        }
    }
}

/// A channel in a list group is keyed by its webhook, thread and feeds:
/// editing them would start its delivery history over. Keep the current
/// key, unless the channel already has one of its own.
pub(super) fn keep_delivery_key(
    server: &Server,
    config: &Value,
    orig: Option<(&str, &str)>,
    value: &mut Value,
) {
    if let (Some((group, key)), Some(map)) = (orig, value.as_object_mut())
        && config.get(group).is_some_and(Value::is_array)
        && !["ID", "Key", "CacheKey"]
            .iter()
            .any(|k| map.contains_key(*k))
        && let Some(current) = delivery_key(server, group, key)
    {
        map.insert("CacheKey".into(), json!(current));
    }
}

fn channel_delete_confirm(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let (group, key) = (req.q("group"), req.q("key"));
    let Some(raw) = find_channel(&config, group, key) else {
        return redirect("/channels", "Channel not found.", true);
    };
    let object_group = config.get(group).is_some_and(Value::is_object);
    let feeds = feed_list(&channel_data(&raw));
    let body = format!(
        "<p>Delete <strong>{}</strong> with {} source(s)? Its delivery history stays in the cache.</p>{}\
         <form method=\"post\" action=\"/channels/delete\" class=\"row\">{}{}{}<button class=\"danger\">Delete</button><a href=\"/channels\">Cancel</a></form>",
        esc(&channel_label(group, key, object_group)),
        feeds.len(),
        list(&feeds, "muted"),
        hidden("rev", &revision(&text)),
        hidden("group", group),
        hidden("key", key),
    );
    page(req, StatusCode::OK, "Delete channel", &body)
}

fn channel_delete(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/channels", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/channels", STALE, true);
    }
    if let Err(message) = remove(&mut config, req.f("group"), req.f("key")) {
        return redirect("/channels", &message, true);
    }
    match server.store(&config, &text, true) {
        Ok(()) => redirect("/channels", "Channel deleted.", false),
        Err(p) => redirect("/channels", &p.errors.join("; "), true),
    }
}

/// `Enabled` of one channel: `pause` = "1" stops its checks, "0" goes on.
fn channel_pause(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/channels", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/channels", STALE, true);
    }
    let (group, key) = (req.f("group"), req.f("key"));
    let Some(raw) = find_channel(&config, group, key) else {
        return redirect("/channels", "Channel not found.", true);
    };
    let mut channel = channel_data(&raw);
    let pause = req.f("pause") == "1";
    // On is what a channel without the key is, unless its defaults say no.
    let paused_by_default = ["ChannelDefaults", "DefaultChannel"]
        .iter()
        .any(|name| config[name]["Enabled"] == json!(false));
    if pause || paused_by_default {
        channel.insert("Enabled".into(), json!(!pause));
    } else {
        channel.shift_remove("Enabled");
    }
    let channel = Value::Object(channel);
    if let Err(message) = place(&mut config, Some((group, key)), group, key, channel) {
        return redirect("/channels", &message, true);
    }
    match server.store(&config, &text, true) {
        Ok(()) => redirect(
            &format!("/channel?group={}&key={}", enc(group), enc(key)),
            if pause {
                "Channel paused: nothing is fetched or posted until you resume it."
            } else {
                "Channel resumed: it is checked within a minute."
            },
            false,
        ),
        Err(p) => redirect("/channels", &p.errors.join("; "), true),
    }
}

fn channel_duplicate(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/channels", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/channels", STALE, true);
    }
    let (group, key) = (req.f("group"), req.f("key"));
    let Some(raw) = find_channel(&config, group, key) else {
        return redirect("/channels", "Channel not found.", true);
    };
    let mut copy = Value::Object(channel_data(&raw));
    if let Some(map) = copy.as_object_mut() {
        for k in ["ID", "Key", "CacheKey"] {
            map.shift_remove(k);
        }
    }
    let name = match config.get(group) {
        Some(Value::Object(map)) => {
            let mut i = 2;
            while map.contains_key(&format!("{key} {i}")) {
                i += 1;
            }
            format!("{key} {i}")
        }
        _ => String::new(),
    };
    if let Err(message) = place(&mut config, None, group, &name, copy) {
        return redirect("/channels", &message, true);
    }
    match server.store(&config, &text, true) {
        Ok(()) => redirect(
            "/channels",
            "Channel duplicated (added at the end of its group).",
            false,
        ),
        Err(p) => redirect("/channels", &p.errors.join("; "), true),
    }
}

// ------------------------------------------------------------ diagnostics --

fn valid_diag_name(name: &str) -> bool {
    let Some((kind, rest)) = name.split_once('-') else {
        return false;
    };
    let ext = match kind {
        "events" => ".txt",
        "summary" => ".md",
        _ => return false,
    };
    rest.strip_suffix(ext).is_some_and(|date| {
        date.len() == 10 && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
    })
}

/// Last `max` bytes of a file, starting at a line boundary.
fn tail(path: &Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map_or(0, |m| m.len());
    let start = len.saturating_sub(max);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    let _ = file.take(max).read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if start > 0 {
        text.split_once('\n')
            .map_or(text.clone(), |(_, rest)| rest.to_string())
    } else {
        text
    }
}

/// Minimal Markdown → HTML for the generated summary (headings, lists,
/// pipe tables, code spans, bold). Everything is escaped first.
#[cfg(test)]
pub(super) fn summary_html_for_tests(markdown: &str) -> String {
    format!(
        "<html lang=\"en\"><body>{}</body></html>",
        summary_html(markdown)
    )
}

fn summary_html(markdown: &str) -> String {
    let inline = |text: &str| -> String {
        let escaped = esc(text);
        let mut out = String::new();
        for (i, part) in escaped.split('`').enumerate() {
            if i % 2 == 1 {
                let _ = write!(out, "<code>{part}</code>");
            } else {
                for (j, piece) in part.split("**").enumerate() {
                    if j % 2 == 1 {
                        let _ = write!(out, "<strong>{piece}</strong>");
                    } else {
                        out.push_str(piece);
                    }
                }
            }
        }
        out
    };
    let mut out = String::new();
    let mut in_list = false;
    let mut table: Vec<Vec<String>> = Vec::new();
    let flush_table = |table: &mut Vec<Vec<String>>, out: &mut String| {
        if table.is_empty() {
            return;
        }
        out.push_str("<div class=\"scroll\"><table>");
        for (i, row) in table.iter().enumerate() {
            let cell = if i == 0 { "th" } else { "td" };
            out.push_str("<tr>");
            for c in row {
                let _ = write!(out, "<{cell}>{}</{cell}>", inline(c));
            }
            out.push_str("</tr>");
        }
        out.push_str("</table></div>");
        table.clear();
    };
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('|') {
            if in_list {
                out.push_str("</ul>");
                in_list = false;
            }
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            if !cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
            {
                table.push(cells);
            }
            continue;
        }
        flush_table(&mut table, &mut out);
        if let Some(item) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("  - "))
        {
            if !in_list {
                out.push_str("<ul>");
                in_list = true;
            }
            let _ = write!(out, "<li>{}</li>", inline(item));
            continue;
        }
        if in_list {
            out.push_str("</ul>");
            in_list = false;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            let _ = write!(out, "<h4>{}</h4>", inline(h));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            let _ = write!(out, "<h3>{}</h3>", inline(h));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            let _ = write!(out, "<h2>{}</h2>", inline(h));
        } else if !trimmed.is_empty() {
            let _ = write!(out, "<p>{}</p>", inline(trimmed));
        }
    }
    flush_table(&mut table, &mut out);
    if in_list {
        out.push_str("</ul>");
    }
    out
}

fn bytes(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{:.0} KB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

/// Resident memory of a process from /proc (Linux), in bytes.
fn rss_of(pid: u32) -> Option<u64> {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .map(|kb| kb * 1024)
}

fn dir_size(path: &Path) -> u64 {
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Version, worker process, GitHub API limit and data file sizes.
fn system_html(server: &Server) -> String {
    let runtime = read_json(&crate::telemetry::runtime_path(&server.paths.config));
    let pid = runtime["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
    let alive = pid.filter(|p| Path::new(&format!("/proc/{p}")).exists());
    let started = alive
        .and_then(|p| std::fs::metadata(format!("/proc/{p}")).ok())
        .and_then(|m| m.modified().ok())
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let installed = crate::update::running()
        .and_then(std::fs::metadata)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let github = &runtime["github"];
    let github = match (github["remaining"].as_u64(), github["limit"].as_u64()) {
        (Some(left), Some(limit)) => {
            let reset = github["reset"].as_i64().unwrap_or(0) - chrono::Utc::now().timestamp();
            format!(
                "{left} / {limit} left{}",
                if reset > 0 {
                    format!(", resets in {} min", reset / 60 + 1)
                } else {
                    String::new()
                }
            )
        }
        _ => "–".into(),
    };
    let base = server.paths.config.parent().unwrap_or(Path::new("."));
    let mut files: Vec<(String, u64)> = [
        "cache.json",
        "cache.feeds.json",
        "sent.json",
        "clearance.json",
    ]
    .iter()
    .filter_map(|n| {
        std::fs::metadata(base.join(n))
            .ok()
            .map(|m| (n.to_string(), m.len()))
    })
    .collect();
    let config = read_json(&server.paths.config);
    files.push((
        "diagnostics/".into(),
        dir_size(&server.diagnostics_dir(&config)),
    ));
    let mut out = String::from("<section><h2>System</h2><div class=\"cards\">");
    let mut card = |label: &str, value: String, sub: String| {
        let _ = write!(
            out,
            "<div class=\"card\"><span>{}</span><strong>{}</strong><small>{}</small></div>",
            esc(label),
            esc(&value),
            esc(&sub)
        );
    };
    card(
        "Version",
        VERSION.to_string(),
        format!(
            "commit {} · installed {}",
            env!("XFEEDER_GIT_COMMIT"),
            installed.as_deref().map_or("–".into(), ago)
        ),
    );
    card(
        "Worker",
        alive.map_or("not running".into(), |p| format!("PID {p}")),
        started
            .as_deref()
            .map_or("–".into(), |t| format!("started {}", ago(t))),
    );
    card(
        "Memory",
        alive.and_then(rss_of).map_or("–".into(), bytes),
        format!(
            "dashboard {}",
            rss_of(std::process::id()).map_or("–".into(), bytes)
        ),
    );
    card("GitHub API", github, "requests this hour".into());
    out.push_str(
        "</div><table><thead><tr><th>Data file</th><th class=\"num\">Size</th></tr></thead><tbody>",
    );
    for (name, size) in files {
        let _ = write!(
            out,
            "<tr><td><code>{}</code></td><td class=\"num\">{}</td></tr>",
            esc(&name),
            bytes(size)
        );
    }
    out.push_str("</tbody></table></section>");
    out
}

fn diagnostics(server: &Server, req: &Req) -> Response {
    let config = read_json(&server.paths.config);
    let dir = server.diagnostics_dir(&config);
    let shape = config::runtime_shape(&config).unwrap_or_else(|_| json!({}));
    let enabled = crate::diagnostics::Options::from_settings(
        js::get(&shape, "Settings"),
        Path::new("."),
        false,
    )
    .is_some();
    let mut files: Vec<(String, u64)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            valid_diag_name(&name).then(|| (name, e.metadata().map_or(0, |m| m.len())))
        })
        .collect();
    files.sort_by(|a, b| {
        b.0[b.0.find('-').unwrap_or(0)..]
            .cmp(&a.0[a.0.find('-').unwrap_or(0)..])
            .then(b.0.cmp(&a.0))
    });
    let mut body = system_html(server);
    let _ = write!(
        body,
        "<h2>Recorder</h2><p class=\"muted\">Recorder: <strong>{}</strong> · folder <code>{}</code>. Enable or tune it in <a href=\"/settings\">Settings</a>; the worker must be restarted to apply.</p>",
        if enabled { "enabled" } else { "disabled" },
        esc(&dir.display().to_string())
    );
    if files.is_empty() {
        body.push_str("<p class=\"muted\">No diagnostics files yet.</p>");
        return page(req, StatusCode::OK, "Diagnostics", &body);
    }
    let selected = req.q("file");
    let selected = if valid_diag_name(selected) && files.iter().any(|(n, _)| n == selected) {
        selected.to_string()
    } else {
        files
            .iter()
            .find(|(n, _)| n.starts_with("summary-"))
            .unwrap_or(&files[0])
            .0
            .clone()
    };
    body.push_str("<div class=\"split wide\"><nav class=\"files\"><h2>Files</h2><ul>");
    for (name, size) in &files {
        let _ = write!(
            body,
            "<li><a href=\"/diagnostics?file={}\"{}>{}</a> <small>{:.1} MB</small></li>",
            esc(&enc(name)),
            if *name == selected {
                " aria-current=\"page\""
            } else {
                ""
            },
            esc(name),
            *size as f64 / 1_048_576.0
        );
    }
    body.push_str("</ul></nav><div>");
    let path = dir.join(&selected);
    if selected.starts_with("summary-") {
        let _ = write!(
            body,
            "<article class=\"report\">{}</article>",
            summary_html(&std::fs::read_to_string(&path).unwrap_or_default())
        );
    } else {
        let text = tail(&path, 128 * 1024);
        let last: Vec<&str> = text.lines().rev().take(300).collect();
        let _ = write!(
            body,
            "<h2>{}</h2><p class=\"muted\">Newest 300 events first (one JSON object per line). The full file is on the server.</p><pre class=\"log\">{}</pre>",
            esc(&selected),
            esc(&last.join("\n"))
        );
    }
    body.push_str("</div></div>");
    html(StatusCode::OK, layout(req, "Diagnostics", &body, None))
}

// --------------------------------------------------------------- settings --

fn settings_section(config: &Value) -> (&'static str, &Value) {
    if is_v2(config) {
        ("settings", js::get(config, "settings"))
    } else {
        ("Settings", js::get(config, "Settings"))
    }
}

fn settings(server: &Server, req: &Req, notice: Option<String>) -> Response {
    let text = read_text(&server.paths.config);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let rev = revision(&text);
    let v2 = is_v2(&config);
    let (_, section) = settings_section(&config);
    let key = |v1: &str, v2k: &str| js::get(section, if v2 { v2k } else { v1 });
    let diag = key("Diagnostics", "diagnostics");
    let diag_on = match diag {
        Value::Bool(b) => *b,
        Value::Object(_) => js::get(diag, "Enabled") != &Value::Bool(false),
        _ => false,
    };
    let diag_num = |k: &str, d: u64| js::get(diag, k).as_u64().unwrap_or(d).to_string();
    let mut body = notice.unwrap_or_default();
    let _ = write!(
        body,
        "<form method=\"post\" action=\"/settings/general\" class=\"stack\">{}\
         <fieldset><legend>General</legend>{}{}<div class=\"grid3\">{}{}{}</div></fieldset>\
         <fieldset><legend>Diagnostics recorder</legend><p class=\"muted\">Records every event, timing and log line to <code>diagnostics/</code> and writes a latency report. Applied after a worker restart.</p>{}<div class=\"grid3\">{}{}{}</div></fieldset>\
         <div class=\"row\">{}<button>Save</button></div></form>",
        hidden("rev", &rev),
        checkbox(
            "Write log files (Logs)",
            "logs",
            key("Logs", "logs") == &json!(true)
        ),
        checkbox(
            "Expert diagnostics on stdout (DebugExpert)",
            "expert",
            key("DebugExpert", "debugExpert") == &json!(true)
        ),
        text_input(
            "Channels processed at once",
            "max_concurrent",
            &js::to_string_or_empty(&js::or_else(
                &[key("MaxConcurrentChannels", "maxConcurrentChannels")],
                json!(1)
            )),
            "1–8.",
            "number"
        ),
        text_input(
            "Feeds of a channel read at once",
            "feeds_at_once",
            &js::to_string_or_empty(key("MaxConcurrentFeeds", "maxConcurrentFeeds")),
            "1–16. Empty = 4, 1 = one after another.",
            "number"
        ),
        text_input(
            "First-run send (global)",
            "first_run_send",
            &js::to_string_or_empty(key("FirstRunSend", "firstRunSend")),
            "Newest N entries posted when a feed is first seen. Empty = 0.",
            "number"
        ),
        checkbox("Enabled", "diag_enabled", diag_on),
        text_input(
            "Report every (minutes)",
            "diag_summary",
            &diag_num("SummaryMinutes", 15),
            "",
            "number"
        ),
        text_input(
            "Keep files (days)",
            "diag_retention",
            &diag_num("RetentionDays", 14),
            "",
            "number"
        ),
        text_input(
            "Max file size per day (MB)",
            "diag_max_mb",
            &diag_num("MaxFileMB", 256),
            "",
            "number"
        ),
        checkbox("Save despite warnings", "accept", false),
    );

    if !v2 {
        body.push_str(&features_form(&config, &rev));
    }
    body.push_str(&clearances_html(server));

    // Network
    let raw = js::get(&config, "network");
    let get = |k: &str| js::to_string_or_empty(js::get(raw, k));
    let profile = js::get(raw, "bandwidthProfile")
        .as_str()
        .unwrap_or("unlimited");
    let policy = js::get(raw, "outboundPolicy")
        .as_str()
        .unwrap_or("unrestricted");
    let mut options = String::new();
    for name in config::PRESETS.iter().map(|(n, _)| *n).chain(["custom"]) {
        let _ = write!(
            options,
            "<option{}>{name}</option>",
            if name == profile { " selected" } else { "" }
        );
    }
    let mut policies = String::new();
    for name in ["unrestricted", "public-only"] {
        let _ = write!(
            policies,
            "<option{}>{name}</option>",
            if name == policy { " selected" } else { "" }
        );
    }
    let runtime = network_runtime(&server.paths.config, raw);
    let effective = config::normalize_network(raw).ok().map(|n| {
        format!(
            "HTTP concurrency {} · browser concurrency {} · request deadline {}",
            n.http_concurrency()
                .map_or("unlimited".into(), |c| c.to_string()),
            n.scrapling_concurrency()
                .map_or("unlimited".into(), |c| c.to_string()),
            n.request_deadline_ms
                .map_or("none".into(), |d| ms(d as f64)),
        )
    });
    let _ = write!(
        body,
        "<form method=\"post\" action=\"/settings/network\" class=\"stack\">{}\
         <fieldset><legend>Network</legend><p class=\"muted\">Empty fields use the defaults. {}</p>\
         <div class=\"grid3\"><label>Bandwidth profile<select name=\"bandwidthProfile\">{options}</select></label>{}{}</div>\
         <div class=\"grid3\">{}{}<label>Outbound policy<select name=\"outboundPolicy\">{policies}</select><small>public-only blocks private and local addresses.</small></label></div>\
         <div class=\"grid3\">{}{}{}</div><div class=\"grid3\">{}{}{}</div>{}{}</fieldset>\
         <div class=\"row\"><button>Save network settings</button></div></form>\
         <p class=\"muted\">Worker: {}</p>",
        hidden("rev", &rev),
        esc(&effective.unwrap_or_else(|| "The current network section is invalid.".into())),
        text_input(
            "Download limit (Mbps)",
            "downloadLimitMbps",
            &get("downloadLimitMbps"),
            "custom profile only",
            "text"
        ),
        text_input(
            "Upload limit (Mbps)",
            "uploadLimitMbps",
            &get("uploadLimitMbps"),
            "custom profile only",
            "text"
        ),
        text_input(
            "Max parallel requests",
            "maxConcurrentRequests",
            &get("maxConcurrentRequests"),
            "",
            "number"
        ),
        text_input(
            "Max parallel browser fetches",
            "maxConcurrentScraplingRequests",
            &get("maxConcurrentScraplingRequests"),
            "",
            "number"
        ),
        text_input(
            "Connect timeout (ms)",
            "setupTimeoutMs",
            &get("setupTimeoutMs"),
            "",
            "number"
        ),
        text_input(
            "Idle timeout (ms)",
            "idleTimeoutMs",
            &get("idleTimeoutMs"),
            "",
            "number"
        ),
        text_input(
            "Request deadline (ms)",
            "requestDeadlineMs",
            &get("requestDeadlineMs"),
            "",
            "number"
        ),
        text_input(
            "Shutdown grace (ms)",
            "shutdownGraceMs",
            &get("shutdownGraceMs"),
            "",
            "number"
        ),
        text_input(
            "Max response size (bytes)",
            "maxResponseBytes",
            &get("maxResponseBytes"),
            "",
            "number"
        ),
        text_input(
            "Max entries read of a feed",
            "maxFeedEntries",
            &get("maxFeedEntries"),
            "",
            "number"
        ),
        checkbox(
            "Network-friendly mode",
            "networkFriendlyMode",
            js::get(raw, "networkFriendlyMode") == &json!(true)
        ),
        checkbox(
            "Browser resource saving",
            "scraplingResourceSaving",
            js::get(raw, "scraplingResourceSaving") != &json!(false)
        ),
        if runtime["available"] == json!(true) {
            format!(
                "reporting{} · updated {}",
                if runtime["applied"] == json!(true) {
                    ", settings applied"
                } else {
                    ", settings not applied yet"
                },
                esc(&runtime["updatedAt"].as_str().map_or("–".into(), ago))
            )
        } else {
            esc(runtime["reason"].as_str().unwrap_or("unavailable"))
        },
    );

    // Secrets
    let env_text = read_text(&server.paths.env);
    let secrets = secret_status(&config, &env_text);
    let env_rev = revision(&env_text);
    body.push_str("<section><h2>Secrets (.env)</h2><p class=\"muted\">Values are never shown. Setting one replaces it in .env; the worker reads it on its next cycle.</p>");
    if secrets.is_empty() {
        body.push_str(
            "<p class=\"muted\">The config references no ${ENV} values and .env is empty.</p>",
        );
    } else {
        body.push_str(
            "<table><thead><tr><th>Name</th><th>Status</th><th>New value</th></tr></thead><tbody>",
        );
        for (name, status) in &secrets {
            let editable = !reserved_secret(name);
            let _ = write!(
                body,
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
                esc(name),
                esc(status.as_str().unwrap_or("")),
                if editable {
                    format!(
                        "<form method=\"post\" action=\"/settings/secret\" class=\"row\">{}{}<input type=\"password\" name=\"value\" autocomplete=\"off\" required><button>Set</button></form>",
                        hidden("env_rev", &env_rev),
                        hidden("name", name)
                    )
                } else {
                    "reserved".into()
                }
            );
        }
        body.push_str("</tbody></table>");
    }
    body.push_str("</section>");
    page(req, StatusCode::OK, "Settings", &body)
}

/// Value of an optional switchable feature: `true`, `{ "Enabled": … }` or absent.
fn feature_on(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Object(map) => map.get("Enabled") != Some(&Value::Bool(false)),
        _ => false,
    }
}

fn features_form(config: &Value, rev: &str) -> String {
    let settings = js::get(config, "Settings");
    let adaptive = js::get(settings, "AdaptivePolling");
    let merge = js::get(settings, "SteamMerge");
    let telegram = js::get(config, "Telegram");
    let num = |v: &Value, k: &str, d: &str| {
        js::get(v, k)
            .as_f64()
            .map_or_else(|| d.to_string(), |n| n.to_string())
    };
    let token = js::to_string_or_empty(js::get(telegram, "BotToken"));
    let token_shown = if token.starts_with("${") {
        token.clone()
    } else {
        String::new()
    };
    let token_hint = if token.is_empty() || token.starts_with("${") {
        "Use ${NAME} and set the value under Secrets (.env) below."
    } else {
        "A token is written directly in config.json; empty keeps it. Better: ${NAME} with the value in .env."
    };
    format!(
        "<form method=\"post\" action=\"/settings/features\" class=\"stack\">{}\
         <fieldset><legend>Adaptive polling</legend><p class=\"muted\">Feeds that post often are checked more often (never less often than the channel's “Check every”). Off = every feed is checked at its channel's interval.</p>{}<div class=\"grid3\">{}{}{}</div></fieldset>\
         <fieldset><legend>Steam + SteamDB in one post</legend><p class=\"muted\">A SteamDB patch note and the Steam news about the same update become one post (edited when the second arrives).</p>{}<div class=\"grid3\">{}</div></fieldset>\
         <fieldset><legend>Posts and feeds</legend>{}{}{}{}</fieldset>\
         <fieldset><legend>Cloudflare</legend>{}<small>Reuses a solved Cloudflare clearance for plain requests until it expires, so the browser is started less often. Temporary mechanism.</small></fieldset>\
         <fieldset><legend>Telegram (defaults for all channels)</legend>{}<div class=\"grid3\">{}{}{}</div><div class=\"grid3\">{}{}{}{}{}</div></fieldset>\
         <div class=\"row\">{}<button>Save</button></div></form>",
        hidden("rev", rev),
        checkbox("Enabled", "adaptive", feature_on(adaptive)),
        text_input(
            "Fastest check (minutes)",
            "adaptive_min",
            &num(adaptive, "MinMinutes", "5"),
            "Default 5.",
            "text"
        ),
        text_input(
            "“Fresh” for (hours)",
            "adaptive_burst",
            &num(adaptive, "BurstHours", "6"),
            "After a new entry the feed is checked at the fastest rate for this long. Default 6.",
            "text"
        ),
        text_input(
            "Divisor",
            "adaptive_divisor",
            &num(adaptive, "Divisor", "8"),
            "Interval = average gap between entries ÷ this. Default 8.",
            "text"
        ),
        checkbox("Enabled", "merge", feature_on(merge)),
        text_input(
            "Window (hours)",
            "merge_hours",
            &num(merge, "WindowHours", "12"),
            "How far apart the two may arrive. 1–72, default 12.",
            "text"
        ),
        select(
            "Language of the posts",
            "language",
            &[("en", "English"), ("pl", "Polish")],
            js::get(settings, "Language").as_str().unwrap_or("en"),
            "XFeeder's own words in posts: “Open”, “until”, “Free now”."
        ),
        select(
            "Language of what comes from Steam",
            "steam_language",
            &[("", "As the posts; news as their addresses say")]
                .into_iter()
                .chain(crate::words::STEAM.map(|name| (name, name)))
                .collect::<Vec<_>>(),
            js::get(settings, "SteamLanguage").as_str().unwrap_or(""),
            "Names and texts of games and their news, where the studio translates them. Nothing is posted again."
        ),
        text_input(
            "Remind of a free game (hours before its end)",
            "giveaway_ends",
            &num(settings, "GiveawayEnds", ""),
            "It is posted once more, as “Last hours”. Empty: not.",
            "text"
        ),
        GLOBAL_SWITCHES
            .iter()
            .map(|(key, field, default, label)| {
                let on = js::get(settings, key).as_bool().unwrap_or(*default);
                checkbox(label, field, on)
            })
            // Says which the form had: a page from before an update lacks some.
            .chain([hidden(
                "switches",
                &GLOBAL_SWITCHES.map(|(_, field, ..)| field).join(" "),
            )])
            .collect::<String>(),
        checkbox(
            "Reuse the Cloudflare clearance (ReuseClearance)",
            "reuse_clearance",
            js::path(config, &["Scrapling", "ReuseClearance"]) == &json!(true)
        ),
        checkbox(
            "Enabled",
            "tg_enabled",
            telegram.is_object() && js::get(telegram, "Enabled") != &json!(false)
        ),
        text_input("Bot token", "tg_token", &token_shown, token_hint, "text"),
        text_input(
            "Chat ID",
            "tg_chat",
            &js::to_string_or_empty(js::get(telegram, "ChatID")),
            "Or ${NAME}.",
            "text"
        ),
        text_input(
            "Topic (message thread) ID",
            "tg_thread",
            &js::to_string_or_empty(js::get(telegram, "MessageThreadID")),
            "Optional.",
            "text"
        ),
        checkbox(
            "Send the image as a photo",
            "tg_photo",
            js::get(telegram, "SendPhoto") != &json!(false)
        ),
        checkbox(
            "Turn off link previews",
            "tg_nopreview",
            js::get(telegram, "DisableWebPagePreview") == &json!(true)
        ),
        checkbox(
            "Long posts in several messages",
            "tg_long",
            js::get(telegram, "LongPosts") == &json!(true)
        ),
        checkbox(
            "Several pictures as one album",
            "tg_album",
            js::get(telegram, "MediaGroups") == &json!(true)
        ),
        text_input(
            "Timeout (ms)",
            "tg_timeout",
            &js::to_string_or_empty(js::get(telegram, "TimeoutMs")),
            "Empty = 60000.",
            "text"
        ),
        checkbox("Save despite warnings", "accept", false),
    )
}

fn clearance_path(server: &Server) -> std::path::PathBuf {
    crate::clearance::path_for(server.paths.config.parent().unwrap_or(Path::new(".")))
}

fn clearances_html(server: &Server) -> String {
    let saved = crate::clearance::list(&clearance_path(server));
    if saved.is_empty() {
        return String::new();
    }
    let now = chrono::Utc::now().timestamp();
    let mut rows = String::new();
    for (host, c) in &saved {
        let _ = write!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td><form method=\"post\" action=\"/settings/clearance-forget\" class=\"inline\">{}<button class=\"link\">Forget</button></form></td></tr>",
            esc(host),
            esc(&ms_time(c.saved_at.max(0) as u64 * 1000)),
            if c.expires > 0 {
                format!("{} d", (c.expires - now).max(0) / 86_400)
            } else {
                "–".into()
            },
            hidden("host", host),
        );
    }
    format!(
        "<section><h2>Saved Cloudflare clearances</h2><p class=\"muted\">Forgetting one makes the next check of that site use the browser again. The worker notices it without a restart.</p>\
         <table><thead><tr><th>Site</th><th>Saved</th><th>Valid for</th><th></th></tr></thead><tbody>{rows}</tbody></table>\
         <form method=\"post\" action=\"/settings/clearance-forget\">{}<button class=\"danger\">Forget all</button></form></section>",
        hidden("host", "*"),
    )
}

fn clearance_forget(server: &Server, req: &Req) -> Response {
    let path = clearance_path(server);
    let mut saved = crate::clearance::list(&path);
    let host = req.f("host");
    let removed = if host == "*" {
        std::mem::take(&mut saved).len()
    } else {
        usize::from(saved.remove(host).is_some())
    };
    if removed == 0 {
        return redirect("/settings", "Nothing to forget.", true);
    }
    let text = serde_json::to_string_pretty(&saved).unwrap_or_else(|_| "{}".into());
    match write_private(&path, &text) {
        Ok(()) => redirect("/settings", "Clearance forgotten.", false),
        Err(e) => redirect(
            "/settings",
            &format!("Cannot write clearance.json: {e}"),
            true,
        ),
    }
}

fn settings_features(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/settings", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/settings", STALE, true);
    }
    if is_v2(&config) {
        return redirect(
            "/settings",
            "This config uses schema v2; edit it in Advanced.",
            true,
        );
    }
    let number = |key: &str, label: &str, lo: f64, hi: f64| -> Result<Option<f64>, String> {
        match req.f(key).trim().replace(',', ".") {
            t if t.is_empty() => Ok(None),
            t => t
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && (lo..=hi).contains(n))
                .map(Some)
                .ok_or_else(|| format!("{label} must be a number {lo}–{hi}.")),
        }
    };
    let parsed = (|| -> Result<_, String> {
        Ok((
            number("adaptive_min", "Fastest check", 1.0, 1440.0)?,
            number("adaptive_burst", "“Fresh” for", 0.0, 168.0)?,
            number("adaptive_divisor", "Divisor", 1.0, 100.0)?,
            number("merge_hours", "Window", 1.0, 72.0)?,
            number("tg_timeout", "Timeout", 1000.0, 120_000.0)?,
            number("giveaway_ends", "Remind of a free game", 0.1, 168.0)?,
        ))
    })();
    let (min, burst, divisor, hours, timeout, ends) = match parsed {
        Ok(v) => v,
        Err(message) => return redirect("/settings", &message, true),
    };
    let thread = req.f("tg_thread").trim().to_string();
    if !thread.is_empty() && thread.parse::<u64>().is_err() {
        return redirect("/settings", "Topic ID must be a whole number.", true);
    }
    let as_json = |n: f64| {
        if n.fract() == 0.0 {
            json!(n as u64)
        } else {
            json!(n)
        }
    };
    // Keep unknown keys of each object; turning a feature off keeps its values.
    let object = |v: &Value| v.as_object().cloned().unwrap_or_default();
    if !config["Settings"].is_object() {
        config["Settings"] = json!({});
    }
    let section = &mut config["Settings"];
    let mut adaptive = object(&section["AdaptivePolling"]);
    adaptive.insert("Enabled".into(), json!(req.checked("adaptive")));
    for (key, value) in [
        ("MinMinutes", min),
        ("BurstHours", burst),
        ("Divisor", divisor),
    ] {
        match value {
            Some(n) => adaptive.insert(key.into(), as_json(n)),
            None => adaptive.shift_remove(key),
        };
    }
    section["AdaptivePolling"] = Value::Object(adaptive);
    let mut merge = object(&section["SteamMerge"]);
    merge.insert("Enabled".into(), json!(req.checked("merge")));
    match hours {
        Some(n) => merge.insert("WindowHours".into(), as_json(n)),
        None => merge.shift_remove("WindowHours"),
    };
    section["SteamMerge"] = Value::Object(merge);
    // (A page from before an update does not have it.)
    if let Some(section) = section.as_object_mut()
        && req.form.contains_key("giveaway_ends")
    {
        match ends {
            Some(n) => section.insert("GiveawayEnds".into(), as_json(n)),
            None => section.shift_remove("GiveawayEnds"),
        };
    }
    let language = req.f("language");
    if language == "pl" || language == "en" && !section["Language"].is_null() {
        section["Language"] = json!(language);
    }
    // (A page from before an update does not have it.)
    if let Some(section) = section.as_object_mut()
        && req.form.contains_key("steam_language")
    {
        match crate::words::steam_number(req.f("steam_language")) {
            Some(number) => {
                section.insert("SteamLanguage".into(), json!(crate::words::STEAM[number]));
            }
            None => {
                section.shift_remove("SteamLanguage");
            }
        }
    }
    let shown: Vec<&str> = req.f("switches").split(' ').collect();
    for &(key, field, default, _) in &GLOBAL_SWITCHES {
        if !shown.contains(&field) {
            continue;
        }
        let on = req.checked(field);
        // A value that is the default is not written into a config without it.
        if on != default || !section[key].is_null() {
            section[key] = json!(on);
        }
    }
    let reuse = req.checked("reuse_clearance");
    if reuse || config["Scrapling"].is_object() {
        if !config["Scrapling"].is_object() {
            config["Scrapling"] = json!({});
        }
        config["Scrapling"]["ReuseClearance"] = json!(reuse);
    }
    let tg_enabled = req.checked("tg_enabled");
    if tg_enabled || config["Telegram"].is_object() {
        let mut tg = object(&config["Telegram"]);
        tg.insert("Enabled".into(), json!(tg_enabled));
        let token = req.f("tg_token").trim();
        if !token.is_empty() {
            tg.insert("BotToken".into(), json!(token));
        }
        let chat = req.f("tg_chat").trim();
        if chat.is_empty() {
            tg.shift_remove("ChatID");
        } else {
            tg.insert("ChatID".into(), json!(chat));
        }
        tg.insert(
            "MessageThreadID".into(),
            thread.parse::<u64>().map_or(Value::Null, |n| json!(n)),
        );
        tg.insert("SendPhoto".into(), json!(req.checked("tg_photo")));
        tg.insert(
            "DisableWebPagePreview".into(),
            json!(req.checked("tg_nopreview")),
        );
        // Written once set, so a save leaves configs without them as they are.
        for (field, key) in [("tg_long", "LongPosts"), ("tg_album", "MediaGroups")] {
            if req.checked(field) || tg.contains_key(key) {
                tg.insert(key.into(), json!(req.checked(field)));
            }
        }
        match timeout {
            Some(n) => tg.insert("TimeoutMs".into(), as_json(n)),
            None => tg.shift_remove("TimeoutMs"),
        };
        config["Telegram"] = Value::Object(tg);
    }
    match server.store(&config, &text, req.checked("accept")) {
        Ok(()) => redirect("/settings", "Settings saved.", false),
        Err(p) => settings(server, req, Some(problems_html(&p, true))),
    }
}

fn settings_general(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/settings", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/settings", STALE, true);
    }
    let v2 = is_v2(&config);
    let Ok(max) = req.f("max_concurrent").trim().parse::<u64>() else {
        return redirect(
            "/settings",
            "Channels processed at once must be a number 1–8.",
            true,
        );
    };
    if !(1..=8).contains(&max) {
        return redirect("/settings", "Channels processed at once must be 1–8.", true);
    }
    let feeds = match req.f("feeds_at_once").trim() {
        "" => None,
        t => match t.parse::<u64>() {
            Ok(n) if (1..=16).contains(&n) => Some(n),
            _ => {
                return redirect(
                    "/settings",
                    "Feeds of a channel read at once must be 1–16.",
                    true,
                );
            }
        },
    };
    let first_run = match req.f("first_run_send").trim() {
        "" => None,
        t => match t.parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => return redirect("/settings", "First-run send must be a whole number.", true),
        },
    };
    let num = |k: &str, d: u64, lo: u64, hi: u64| {
        req.f(k).trim().parse::<u64>().unwrap_or(d).clamp(lo, hi)
    };
    let (section, _) = settings_section(&config);
    if !config[section].is_object() {
        config[section] = json!({});
    }
    let s = &mut config[section];
    let name = |v1: &'static str, v2k: &'static str| if v2 { v2k } else { v1 };
    s[name("Logs", "logs")] = json!(req.checked("logs"));
    s[name("DebugExpert", "debugExpert")] = json!(req.checked("expert"));
    s[name("MaxConcurrentChannels", "maxConcurrentChannels")] = json!(max);
    for (key, value) in [
        (name("MaxConcurrentFeeds", "maxConcurrentFeeds"), feeds),
        (name("FirstRunSend", "firstRunSend"), first_run),
    ] {
        match (value, s.as_object_mut()) {
            (Some(n), Some(map)) => {
                map.insert(key.into(), json!(n));
            }
            (None, Some(map)) => {
                map.shift_remove(key);
            }
            (_, None) => {}
        }
    }
    let diag_key = name("Diagnostics", "diagnostics");
    let mut diag = match &s[diag_key] {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    diag.insert("Enabled".into(), json!(req.checked("diag_enabled")));
    diag.insert(
        "SummaryMinutes".into(),
        json!(num("diag_summary", 15, 1, 1440)),
    );
    diag.insert(
        "RetentionDays".into(),
        json!(num("diag_retention", 14, 1, 365)),
    );
    diag.insert(
        "MaxFileMB".into(),
        json!(num("diag_max_mb", 256, 1, 10_240)),
    );
    s[diag_key] = Value::Object(diag);
    match server.store(&config, &text, req.checked("accept")) {
        Ok(()) => redirect("/settings", "Settings saved.", false),
        Err(p) => settings(server, req, Some(problems_html(&p, true))),
    }
}

fn settings_network(server: &Server, req: &Req) -> Response {
    let text = read_text(&server.paths.config);
    let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
        return redirect("/settings", "config.json is not valid JSON.", true);
    };
    if stale(req, &revision(&text)) {
        return redirect("/settings", STALE, true);
    }
    let mut network = match js::get(&config, "network") {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    for key in ["bandwidthProfile", "outboundPolicy"] {
        network.insert(key.into(), json!(req.f(key)));
    }
    for key in ["downloadLimitMbps", "uploadLimitMbps"] {
        match req.f(key).trim() {
            "" => {
                network.shift_remove(key);
            }
            t => match t.parse::<f64>() {
                Ok(n) => {
                    network.insert(key.into(), js::number(n));
                }
                Err(_) => return redirect("/settings", &format!("{key} must be a number."), true),
            },
        }
    }
    for key in [
        "maxConcurrentRequests",
        "maxConcurrentScraplingRequests",
        "setupTimeoutMs",
        "idleTimeoutMs",
        "requestDeadlineMs",
        "shutdownGraceMs",
        "maxResponseBytes",
        "maxFeedEntries",
    ] {
        match req.f(key).trim() {
            "" => {
                network.shift_remove(key);
            }
            t => match t.parse::<u64>() {
                Ok(n) => {
                    network.insert(key.into(), json!(n));
                }
                Err(_) => {
                    return redirect("/settings", &format!("{key} must be a whole number."), true);
                }
            },
        }
    }
    network.insert(
        "networkFriendlyMode".into(),
        json!(req.checked("networkFriendlyMode")),
    );
    network.insert(
        "scraplingResourceSaving".into(),
        json!(req.checked("scraplingResourceSaving")),
    );
    let network = Value::Object(network);
    if let Err(issues) = config::normalize_network(&network) {
        let messages: Vec<String> = issues
            .iter()
            .map(|i| format!("{}: {}", i.path, i.message))
            .collect();
        return redirect("/settings", &messages.join("; "), true);
    }
    config["network"] = network;
    match server.store(&config, &text, true) {
        Ok(()) => redirect("/settings", "Network settings saved.", false),
        Err(p) => redirect("/settings", &p.errors.join("; "), true),
    }
}

fn settings_secret(server: &Server, req: &Req) -> Response {
    let name = req.f("name");
    let valid = !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid || reserved_secret(name) {
        return redirect("/settings", "Invalid or reserved secret name.", true);
    }
    let config = read_json(&server.paths.config);
    let existing = read_text(&server.paths.env);
    if !secret_status(&config, &existing).contains_key(name) {
        return redirect(
            "/settings",
            "The secret must be referenced by the config or declared in .env.",
            true,
        );
    }
    if req.f("env_rev") != revision(&existing) {
        return redirect(
            "/settings",
            ".env changed since this page was opened. Try again.",
            true,
        );
    }
    match replace_secret(&existing, name, req.f("value")) {
        Err(message) => redirect("/settings", message, true),
        Ok(updated) => match write_private(&server.paths.env, &updated) {
            Ok(()) => redirect("/settings", &format!("{name} updated."), false),
            Err(e) => redirect("/settings", &sanitize_text(&e.to_string()), true),
        },
    }
}

// --------------------------------------------------------------- advanced --

fn advanced(server: &Server, req: &Req, text: Option<&str>, notice: Option<String>) -> Response {
    let current = read_text(&server.paths.config);
    let body = format!(
        "{}{}<section id=\"config\"><h2>config.json</h2><p class=\"notice warn\">This is the raw config.json. It may contain webhook URLs and tokens: do not share screenshots of this page.</p>\
         <form method=\"post\" action=\"/advanced\" class=\"stack\">{}{}\
         <div class=\"row\">{}<button>Validate and save</button><a href=\"/advanced\">Discard changes</a></div></form></section>",
        notice.unwrap_or_default(),
        env_form(server, None, None),
        hidden("rev", &revision(&current)),
        textarea("config.json", "config", text.unwrap_or(&current), 32, ""),
        checkbox("Save despite warnings", "accept", false),
    );
    page(
        req,
        if text.is_some() {
            StatusCode::UNPROCESSABLE_ENTITY
        } else {
            StatusCode::OK
        },
        "Advanced",
        &body,
    )
}

/// `.env` without the reserved lines (dashboard password, PATH, …), which
/// are never shown or changed from the browser.
fn env_split(text: &str) -> (String, Vec<String>) {
    let mut visible = String::new();
    let mut reserved = Vec::new();
    for line in text.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        if key.is_some_and(|k| !k.starts_with('#') && reserved_secret(k)) {
            reserved.push(line.to_string());
        } else {
            visible.push_str(line);
            visible.push('\n');
        }
    }
    (visible, reserved)
}

fn env_form(server: &Server, text: Option<&str>, notice: Option<String>) -> String {
    let current = read_text(&server.paths.env);
    let (visible, reserved) = env_split(&current);
    format!(
        "<section id=\"env\"><h2>.env</h2>{}<p class=\"notice warn\">This is the raw .env with every secret in plain text (webhook URLs, tokens, cookies): do not share screenshots of this page.</p>\
         <form method=\"post\" action=\"/advanced/env\" class=\"stack\">{}{}{}\
         <div class=\"row\"><button>Save .env</button><a href=\"/advanced\">Discard changes</a></div></form></section>",
        notice.unwrap_or_default(),
        hidden("env_rev", &revision(&current)),
        textarea(
            ".env",
            "env",
            text.unwrap_or(&visible),
            visible.lines().count().clamp(6, 30) as u32 + 1,
            "One NAME=value per line; # starts a comment. The worker picks up changed values on its next cycle. The previous file is kept as .env.bak."
        ),
        if reserved.is_empty() {
            String::new()
        } else {
            format!(
                "<small>{} reserved line(s) (XFEEDER_DASHBOARD_*, PATH, …) are kept as they are and not shown.</small>",
                reserved.len()
            )
        },
    )
}

fn env_page(server: &Server, req: &Req, text: &str, message: &str) -> Response {
    let notice = format!("<p class=\"notice error\">{}</p>", esc(message));
    page(
        req,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Advanced",
        &env_form(server, Some(text), Some(notice)),
    )
}

fn env_save(server: &Server, req: &Req) -> Response {
    let current = read_text(&server.paths.env);
    let posted = req.f("env").replace("\r\n", "\n");
    if req.f("env_rev") != revision(&current) {
        return env_page(
            server,
            req,
            &posted,
            ".env changed since this page was opened. Copy your changes and try again.",
        );
    }
    for (number, line) in posted.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            return env_page(
                server,
                req,
                &posted,
                &format!("Line {}: expected NAME=value.", number + 1),
            );
        };
        let key = key.trim_end();
        if !crate::config::valid_env_key(key) {
            return env_page(
                server,
                req,
                &posted,
                &format!(
                    "Line {}: “{key}” is not a valid name (letters, digits, _).",
                    number + 1
                ),
            );
        }
        if reserved_secret(key) {
            return env_page(
                server,
                req,
                &posted,
                &format!(
                    "Line {}: {key} is reserved and cannot be set here.",
                    number + 1
                ),
            );
        }
    }
    let (_, reserved) = env_split(&current);
    let mut next = posted.trim_end().to_string();
    if !reserved.is_empty() {
        next.push_str("\n\n");
        next.push_str(&reserved.join("\n"));
    }
    next.push('\n');
    if next == current {
        return redirect("/advanced", ".env unchanged.", false);
    }
    if !current.is_empty() {
        let _ = write_private(&server.paths.env.with_extension("bak"), &current);
    }
    match write_private(&server.paths.env, &next) {
        Ok(()) => redirect(
            "/advanced",
            ".env saved (previous file in .env.bak).",
            false,
        ),
        Err(e) => env_page(server, req, &posted, &sanitize_text(&e.to_string())),
    }
}

fn advanced_save(server: &Server, req: &Req) -> Response {
    let current = read_text(&server.paths.config);
    // Browsers submit textarea line breaks as CRLF.
    let mut posted = req.f("config").replace("\r\n", "\n");
    if stale(req, &revision(&current)) {
        return advanced(
            server,
            req,
            Some(&posted),
            Some(format!("<p class=\"notice error\">{STALE}</p>")),
        );
    }
    let next = match serde_json::from_str::<Value>(&posted) {
        Ok(v @ Value::Object(_)) => v,
        Ok(_) => {
            return advanced(
                server,
                req,
                Some(&posted),
                Some("<p class=\"notice error\">The root must be a JSON object.</p>".into()),
            );
        }
        Err(e) => {
            return advanced(
                server,
                req,
                Some(&posted),
                Some(format!(
                    "<p class=\"notice error\">Invalid JSON: {}</p>",
                    esc(&config_check::json_problem(&posted, &e))
                )),
            );
        }
    };
    let mut problems = server.new_problems(&next, &current);
    problems.warnings.extend(config_check::repeated(&posted));
    if !problems.errors.is_empty() || (!problems.warnings.is_empty() && !req.checked("accept")) {
        return advanced(
            server,
            req,
            Some(&posted),
            Some(problems_html(&problems, true)),
        );
    }
    if !posted.ends_with('\n') {
        posted.push('\n');
    }
    if current.contains("\r\n") {
        posted = posted.replace('\n', "\r\n");
    }
    match write_private(&server.paths.config, &posted) {
        Ok(()) => redirect("/advanced", "config.json saved.", false),
        Err(e) => advanced(
            server,
            req,
            Some(&posted),
            Some(format!(
                "<p class=\"notice error\">{}</p>",
                esc(&sanitize_text(&e.to_string()))
            )),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping() {
        assert_eq!(
            esc("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn times_that_were_and_are_to_come() {
        let now = chrono::Utc::now();
        for (minutes, text) in [
            (-50_i64, "50 min ago"),
            (-180, "3 h ago"),
            (-4 * 1440, "4 days ago"),
            (25, "in 25 min"),
            (180, "in 3 h"),
            (4 * 1440, "in 4 days"),
        ] {
            // (Half a minute more: the test takes some time.)
            let at = now + chrono::Duration::seconds(minutes * 60 + minutes.signum() * 30);
            assert_eq!(ago(&at.to_rfc3339()), text);
        }
        assert_eq!(
            ago(&(now + chrono::Duration::seconds(20)).to_rfc3339()),
            "just now"
        );
        let waits = |minutes: i64| {
            let retry = (now + chrono::Duration::seconds(minutes * 60 + 30)).timestamp_millis();
            circuit_state(&json!({ "nextRetryAt": retry }), None)
        };
        assert_eq!(waits(25), "Paused; asked again in 25 min");
    }

    #[test]
    fn a_feeds_page_says_what_the_filters_leave_out() {
        let raw = json!({ "channels": {
            "Deals": { "RSS": ["https://a.example/feed"], "Webhook": "https://a.example/hook",
                "Filters": { "Include": ["ssd", "<b>"], "Exclude": ["used"] } },
            "All": { "RSS": ["https://a.example/feed"], "Webhook": "https://a.example/hook" }
        } });
        let channels = config::from_value(&raw, &config::Env::new())
            .unwrap()
            .channels;
        let entries = [
            json!({ "title": "SSD 2 TB" }),
            json!({ "title": "Used SSD" }),
            json!({ "title": "Mouse <i>" }),
        ];
        let feed = "https://a.example/feed";
        let page = filtered_html(&channels, feed, &entries);
        assert!(
            page.contains("<strong>Deals</strong> <span>1 / 3</span>"),
            "{page}"
        );
        assert!(
            page.contains("<td>Used SSD</td><td><span>left out by Exclude</span> <code>&quot;used&quot;</code></td>"),
            "{page}"
        );
        assert!(
            page.contains("<td>Mouse &lt;i&gt;</td><td><span>no Include fits</span></td>"),
            "{page}"
        );
        assert!(!page.contains("All"), "a channel without filters: {page}");
        assert_eq!(filtered_html(&channels, feed, &[]), "");
        assert_eq!(filtered_html(&channels[1..], feed, &entries), "");
    }

    #[test]
    fn channel_form_round_trip_keeps_order_and_unknown_keys() {
        let raw = json!({
            "Webhook": "${HOOK}", "Thread": "42", "RSS": ["https://a.example/feed"],
            "Telegram": { "ChatID": "@x" }, "TimeChecker": 60,
            "Filters": { "Include": ["patch"], "MaxAgeHours": 24, "MaxPrice": 49.99, "SkipExpired": true, "ShowMatch": true }
        });
        let form = ChannelForm::from_value("channels", "0", &raw);
        assert_eq!(form.sources, "https://a.example/feed");
        assert_eq!(form.include, "patch");
        assert_eq!(form.limits, ["24", "49.99", ""]);
        // A rule of several fields stays in the box of other settings.
        let rule = json!({ "RSS": ["https://a.example/feed"], "Filters": {
            "Include": ["patch", { "title": "deck", "author": "Valve" }] } });
        let other = ChannelForm::from_value("channels", "0", &rule);
        assert!(other.include.is_empty() && other.extra.contains("\"author\""));
        assert_eq!(other.build(Some(&rule)).unwrap(), rule);
        for (written, limit) in [
            ("60", Some(json!(60))),
            ("12,5", Some(json!(12.5))),
            ("x", None),
            ("0", None),
        ] {
            let mut form = ChannelForm::from_value("channels", "0", &raw);
            form.limits[2] = written.into();
            let built = form.build(Some(&raw));
            assert_eq!(
                built.ok().map(|new| new["Filters"]["MinDiscount"].clone()),
                limit
            );
        }
        assert!(form.extra.contains("Telegram"));
        let built = form.build(Some(&raw)).unwrap();
        assert_eq!(built, raw);
        let keys: Vec<&String> = built.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "Webhook",
                "Thread",
                "RSS",
                "Telegram",
                "TimeChecker",
                "Filters"
            ]
        );
    }

    #[test]
    fn the_form_shows_switches_and_quiet_hours() {
        let raw = json!({
            "RSS": ["https://a.example/feed"], "Webhook": "${HOOK}", "OgImage": true, "Silent": false,
            "FullText": "maybe",
            "QuietHours": { "From": "23:00", "To": "07:00", "UtcOffset": "+01:00", "Silent": true },
        });
        let mut form = ChannelForm::from_value("channels", "0", &raw);
        assert_eq!(form.switches, ["0", "1", "", "", "", ""]);
        assert_eq!(
            (form.quiet.from.as_str(), form.quiet.mode.as_str()),
            ("23:00", "silent")
        );
        assert!(form.extra.contains("maybe") && !form.extra.contains("QuietHours"));
        let html = channel_form_html(&form, "r", &[], "");
        assert!(
            html.contains("<option value=\"0\" selected>Off</option>"),
            "{html}"
        );
        assert!(
            html.contains("type=\"time\" name=\"quiet_from\" value=\"23:00\""),
            "{html}"
        );
        assert_eq!(form.build(Some(&raw)).unwrap(), raw);
        // The third way of `FullText`, and Polish for all that the form says.
        let short = json!({ "RSS": ["https://a.example/feed"], "FullText": "short" });
        let of_short = ChannelForm::from_value("channels", "0", &short);
        assert_eq!(of_short.switches, ["", "", "short", "", "", ""]);
        assert!(of_short.extra.is_empty());
        assert_eq!(of_short.build(Some(&short)).unwrap(), short);
        assert!(channel_form_html(&of_short, "r", &[], "").contains("\"short\" selected"));
        assert_eq!(
            crate::dashboard::i18n::untranslated(&html),
            ["a.example/feed", "JSON"]
        );
        // On, or so many characters, which stay in the box.
        for (fold, switch) in [(json!(true), "1"), (json!(900), "")] {
            let raw = json!({ "RSS": ["https://a.example/feed"], "FoldText": fold });
            let form = ChannelForm::from_value("channels", "0", &raw);
            assert_eq!(form.switches[3], switch);
            assert_eq!(form.extra.contains("900"), switch.is_empty());
            assert_eq!(form.build(Some(&raw)).unwrap(), raw);
        }
        // The sender; what is no text stays in the box.
        let signed = json!({ "RSS": ["https://a.example/feed"], "Username": "{site}",
                             "AvatarUrl": "https://i.example/?d={site}&s=1" });
        let of_signed = ChannelForm::from_value("channels", "0", &signed);
        assert_eq!(of_signed.sender[0], "{site}");
        assert!(of_signed.extra.is_empty());
        assert_eq!(of_signed.build(Some(&signed)).unwrap(), signed);
        let odd = json!({ "RSS": ["https://a.example/feed"], "Username": 5 });
        let of_odd = ChannelForm::from_value("channels", "0", &odd);
        assert!(of_odd.extra.contains("Username"));
        assert_eq!(of_odd.build(Some(&odd)).unwrap(), odd);
        // Times of a digest: one, some, or what stays in the box.
        for set in [json!("18:00"), json!(["08:00", "Fri 18:00"])] {
            let raw = json!({ "RSS": ["https://a.example/feed"], "DigestAt": set });
            let form = ChannelForm::from_value("channels", "0", &raw);
            assert!(form.extra.is_empty() && !form.digest_at.is_empty());
            assert_eq!(form.build(Some(&raw)).unwrap(), raw);
        }
        let zone = json!({ "RSS": ["https://a.example/feed"],
                           "DigestAt": { "At": "18:00", "UtcOffset": "+01:00" } });
        let mut of_zone = ChannelForm::from_value("channels", "0", &zone);
        assert!(of_zone.extra.contains("UtcOffset"));
        assert_eq!(of_zone.build(Some(&zone)).unwrap(), zone);
        of_zone.extra = String::new();
        of_zone.digest_at = "at six".into();
        assert!(
            of_zone
                .build(Some(&zone))
                .unwrap_err()
                .contains("Fri 18:00")
        );
        // Tags of a forum: as they were written, or as a list.
        form.forum_tags = "12, 34".into();
        let built = form.build(Some(&raw)).unwrap();
        assert_eq!(built["ForumTags"], json!(["12", "34"]));
        for tags in [json!("12, 34"), json!([12, "34"]), json!(12)] {
            let with_tags = json!({ "RSS": ["https://a.example/feed"], "ForumTags": tags });
            let form = ChannelForm::from_value("channels", "0", &with_tags);
            assert!(form.extra.is_empty(), "{}", form.extra);
            assert_eq!(form.build(Some(&with_tags)).unwrap(), with_tags);
        }
        let odd = json!({ "RSS": ["https://a.example/feed"], "ForumTags": ["news"] });
        assert!(
            ChannelForm::from_value("channels", "0", &odd)
                .extra
                .contains("news")
        );
        form.forum_tags = "12, news".into();
        assert!(form.build(Some(&raw)).unwrap_err().contains("Forum tags"));
        form.forum_tags = String::new();
        // Back to the defaults: the keys go away.
        form.switches = Default::default();
        form.quiet = QuietForm::default();
        form.extra = String::new();
        let built = form.build(Some(&raw)).unwrap();
        assert_eq!(
            built,
            json!({ "RSS": ["https://a.example/feed"], "Webhook": "${HOOK}" })
        );
        form.quiet.from = "23:00".into();
        assert!(form.build(None).unwrap_err().contains("Quiet hours"));
        form.quiet.to = "07:00".into();
        form.quiet.mode = "digest".into();
        assert_eq!(
            form.build(None).unwrap()["QuietHours"],
            json!({ "From": "23:00", "To": "07:00", "Digest": true })
        );
        form.quiet.collect = "1".into();
        let both = json!({ "From": "23:00", "To": "07:00", "Digest": true, "Collect": true });
        assert_eq!(form.build(None).unwrap()["QuietHours"], both);
        let shown = QuietForm::from_value(&both).unwrap();
        assert_eq!(
            (shown.mode.as_str(), shown.collect.as_str()),
            ("digest", "1")
        );
        form.quiet.mode = "silent".into();
        assert_eq!(
            form.build(None).unwrap()["QuietHours"],
            json!({ "From": "23:00", "To": "07:00", "Silent": true })
        );
        // What the fields cannot show stays in the JSON box, and is kept.
        for odd in [
            json!(false),
            json!({ "From": "7:00", "To": "08:00" }),
            json!({ "From": "23:00", "To": "07:00", "Digest": true, "Silent": true }),
            json!({ "From": "23:00", "To": "07:00", "Collect": true, "Silent": true }),
            json!({ "From": "23:00", "To": "07:00", "Days": [1] }),
        ] {
            let raw = json!({ "RSS": ["https://a.example/feed"], "QuietHours": odd });
            let form = ChannelForm::from_value("channels", "0", &raw);
            assert!(form.extra.contains("QuietHours"));
            assert_eq!(form.build(Some(&raw)).unwrap(), raw);
        }
    }

    #[test]
    fn channel_form_edits() {
        let raw = json!("https://a.example/feed");
        let mut form = ChannelForm::from_value("channels", "1", &raw);
        form.sources =
            "https://a.example/feed\nhttps://b.example/rss\nhttps://b.example/rss\n".into();
        form.time_checker = "15".into();
        form.webhook = "https://discord.com/api/webhooks/1/x".into();
        let built = form.build(Some(&raw)).unwrap();
        assert_eq!(
            built["Feeds"],
            json!(["https://a.example/feed", "https://b.example/rss"])
        );
        assert_eq!(built["TimeChecker"], json!(15));
        form.time_checker = "soon".into();
        assert!(form.build(Some(&raw)).is_err());
        form.time_checker = String::new();
        form.extra = "{\"Webhook\":\"dup\"}".into();
        assert!(form.build(Some(&raw)).unwrap_err().contains("both"));
        form.extra = String::new();
        form.sources = "ftp://x".into();
        assert!(form.build(None).is_err());
    }

    #[test]
    fn placing_and_removing_channels() {
        let mut config = json!({ "Settings": {}, "channels": [{ "RSS": ["https://a/1"] }], "channelsNamed": { "One": { "RSS": ["https://a/2"] } } });
        place(
            &mut config,
            None,
            "channels",
            "",
            json!({ "RSS": ["https://a/3"] }),
        )
        .unwrap();
        assert_eq!(config["channels"].as_array().unwrap().len(), 2);
        place(
            &mut config,
            Some(("channels", "0")),
            "channels",
            "",
            json!({ "RSS": ["https://a/9"] }),
        )
        .unwrap();
        assert_eq!(config["channels"][0]["RSS"][0], "https://a/9");
        assert!(
            place(
                &mut config,
                None,
                "channelsNamed",
                "One",
                json!({ "RSS": ["https://a/4"] })
            )
            .is_err()
        );
        assert!(
            place(
                &mut config,
                None,
                "Settings",
                "",
                json!({ "RSS": ["https://a/4"] })
            )
            .is_err()
        );
        assert!(
            place(
                &mut config,
                None,
                "news",
                "",
                json!({ "RSS": ["https://a/4"] })
            )
            .is_err()
        );
        place(
            &mut config,
            Some(("channels", "1")),
            "channelsNamed",
            "Two",
            json!({ "RSS": ["https://a/3"] }),
        )
        .unwrap();
        assert_eq!(config["channels"].as_array().unwrap().len(), 1);
        assert_eq!(config["channelsNamed"]["Two"]["RSS"][0], "https://a/3");
        remove(&mut config, "channelsNamed", "One").unwrap();
        assert!(config["channelsNamed"].get("One").is_none());
        assert!(remove(&mut config, "channels", "5").is_err());
    }

    #[test]
    fn diagnostics_names_and_markdown() {
        assert!(valid_diag_name("summary-2026-11-17.md"));
        assert!(valid_diag_name("events-2026-11-17.txt"));
        assert!(!valid_diag_name("../config.json"));
        assert!(!valid_diag_name("events-2026-11-17.md"));
        let md = "# T\n\n| a | b |\n|---|---|\n| <x> | `y` |\n\n- **bold** item\n";
        let out = summary_html(md);
        assert!(
            out.contains("<th>a</th>")
                && out.contains("<td>&lt;x&gt;</td>")
                && out.contains("<code>y</code>")
        );
        assert!(out.contains("<li><strong>bold</strong> item</li>"));
        assert!(!out.contains("<x>"));
    }
}
