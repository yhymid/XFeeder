//! What everybody sees of the dashboard: Start, Channels, Posts, Settings and
//! adding a site. Few things on a page, in plain words, on black. What only
//! somebody who runs a server needs is in the Developer section, the pages of
//! `ui.rs`, which is hidden until it is turned on in Settings.
//! docs/dashboard-design.md says what of this is from whom.
//!
//! `XFEEDER_DASHBOARD_LAYOUT=classic`: none of it, the pages of `ui.rs` as
//! they were.

mod update_page;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::Response;
use serde_json::{Map, Value, json};

use super::i18n::{self, Lang};
use super::ui::{self, Req, enc, esc, hidden, html, redirect, redirect_with_cookie};
use super::{
    Server, VERSION, read_json, read_text, replace_secret, revision, runtime_channels, worker_runs,
    write_private,
};
use crate::config::{self, Channel};
use crate::feed_store::Keep;
use crate::js;
use crate::sent::Listed;
use crate::words::form;

pub(super) use update_page::Cache as News;

/// The cookie that shows the Developer section.
const DEVELOPER: &str = "xf_developer";
/// A site that is away for less is nothing to repair.
const AWAY_MS: i64 = 24 * 3_600_000;
/// So many things to repair on Start, and so many of the last posts.
const REPAIRS: usize = 3;
const LAST_POSTS: usize = 8;
/// On a wide screen, where they are beside the rest.
const LAST_POSTS_WIDE: usize = 11;
/// Of a channel with hundreds of sites these are there at once.
const SITES: usize = 40;

// --------------------------------------------------------------- language --

#[derive(Clone, Copy)]
pub(super) struct Say(Lang);

impl Say {
    pub(super) fn of(req: &Req) -> Self {
        Self(req.lang())
    }

    pub(super) fn s<'a>(self, english: &'a str, polish: &'a str) -> &'a str {
        match self.0 {
            Lang::En => english,
            Lang::Pl => polish,
        }
    }

    /// "1 post", "3 posty", "5 postów".
    fn count(self, count: usize, english: [&str; 2], polish: [&str; 3]) -> String {
        let polish = form(count, polish[0], polish[1], polish[2]);
        format!(
            "{count} {}",
            self.s(english[usize::from(count != 1)], polish)
        )
    }

    /// Of one, Polish says no number: "minutę temu".
    fn since(self, count: usize, english: [&str; 2], polish: [&str; 3]) -> String {
        match (count, self.0) {
            (1, Lang::Pl) => polish[0].to_string(),
            _ => self.count(count, english, polish),
        }
    }

    fn posts(self, count: usize) -> String {
        self.count(count, ["post", "posts"], ["post", "posty", "postów"])
    }

    fn sites(self, count: usize) -> String {
        self.count(count, ["site", "sites"], ["strona", "strony", "stron"])
    }

    /// "5 minutes ago", "wczoraj", "12.11.2026".
    fn ago(self, ms: i64) -> String {
        let minutes = (chrono::Utc::now().timestamp_millis() - ms) / 60_000;
        let count = |per: i64, english, polish| {
            self.since(usize::try_from(minutes / per).unwrap_or(0), english, polish)
        };
        match minutes {
            ..=0 => self.s("just now", "przed chwilą").to_string(),
            1..=59 => count(
                1,
                ["minute ago", "minutes ago"],
                ["minutę temu", "minuty temu", "minut temu"],
            ),
            60..=1_439 => count(
                60,
                ["hour ago", "hours ago"],
                ["godzinę temu", "godziny temu", "godzin temu"],
            ),
            1_440..=2_879 => self.s("yesterday", "wczoraj").to_string(),
            2_880..=43_199 => count(
                1_440,
                ["day ago", "days ago"],
                ["dzień temu", "dni temu", "dni temu"],
            ),
            _ => local(ms).map_or_else(String::new, |at| {
                at.format(self.s("%-d %B %Y", "%-d.%m.%Y")).to_string()
            }),
        }
    }

    /// "at 18:00", "jutro o 7:00", "2.01 o 18:00".
    fn clock(self, ms: i64) -> String {
        let Some(at) = local(ms) else {
            return String::new();
        };
        let time = format!("{} {}", self.s("at", "o"), at.format("%-H:%M"));
        let today = chrono::Local::now().date_naive();
        match (at.date_naive() - today).num_days() {
            0 => time,
            1 => format!("{} {time}", self.s("tomorrow", "jutro")),
            _ => format!("{} {time}", at.format(self.s("on %-d %B", "%-d.%m"))),
        }
    }

    /// "3 days", for how long something is so.
    fn time(self, ms: i64) -> String {
        let hours = usize::try_from(ms / 3_600_000).unwrap_or(0);
        match hours {
            0..=47 => self.count(hours, ["hour", "hours"], ["godziny", "godzin", "godzin"]),
            _ => self.count(hours / 24, ["day", "days"], ["dnia", "dni", "dni"]),
        }
    }
}

fn local(ms: i64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::from_timestamp_millis(ms).map(|at| at.with_timezone(&chrono::Local))
}

fn at(date: &Value) -> Option<i64> {
    let date = chrono::DateTime::parse_from_rfc3339(date.as_str()?).ok()?;
    Some(date.timestamp_millis())
}

// ------------------------------------------------------------------- page --

fn is_developer(headers: &HeaderMap) -> bool {
    i18n::cookie(headers, DEVELOPER).as_deref() == Some("1")
}

/// Signs of the places, drawn with lines of 24 x 24.
const START: &str = "<path d=\"M4 11l8-7 8 7v9h-5.5v-5.5h-5V20H4z\"/>";
const CHANNELS: &str = "<path d=\"M9.5 4l-2 16M16.5 4l-2 16M4.5 9h16M3.5 15h16\"/>";
const POSTS: &str = "<path d=\"M4 5h16v11h-9l-4.5 4v-4H4z\"/>";
const SETTINGS: &str = "<path d=\"M4 8h8M18 8h2M4 16h2M12 16h8\"/><circle cx=\"15\" cy=\"8\" r=\"3\"/><circle cx=\"9\" cy=\"16\" r=\"3\"/>";
const CODE: &str = "<path d=\"M8 7l-5 5 5 5M16 7l5 5-5 5\"/>";
const CROSS: &str =
    "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M6 6l12 12M18 6L6 18\"/></svg>";

/// Where one can go, on every page of the dashboard. Developer is there when
/// it is turned on, and on its own pages.
pub(super) fn places(req: &Req) -> String {
    let say = Say::of(req);
    let within = |part: &str| {
        let rest = req.path.strip_prefix(part);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let here = match req.path {
        "/" | "/repairs" => "/",
        _ if within("/add") => "/",
        "/channels" | "/hello" => "/channels",
        _ if within("/c") => "/channels",
        "/posts" => "/posts",
        _ if within("/settings") => "/settings",
        _ => "/developer",
    };
    let mut all = vec![
        ("/", START, say.s("Start", "Start")),
        ("/channels", CHANNELS, say.s("Channels", "Kanały")),
        ("/posts", POSTS, say.s("Posts", "Posty")),
        ("/settings", SETTINGS, say.s("Settings", "Ustawienia")),
    ];
    if is_developer(req.headers) || here == "/developer" {
        all.push(("/developer", CODE, "Developer"));
    }
    let mut out = format!(
        "<nav class=\"places\" aria-label=\"{}\">",
        say.s("Pages", "Strony")
    );
    for (to, sign, name) in all {
        let _ = write!(
            out,
            "<a href=\"{to}\"{}><svg viewBox=\"0 0 24 24\" aria-hidden=\"true\">{sign}</svg><span>{name}</span></a>",
            if to == here {
                " aria-current=\"page\""
            } else {
                ""
            }
        );
    }
    out + "</nav>"
}

/// What the last press did (`ok`, `error`), and a button that takes it back
/// (`undo`: the revision of config.json that it left).
fn said(req: &Req, say: Say) -> String {
    let mut out = String::new();
    for (key, class) in [("ok", "said"), ("error", "said wrong")] {
        let text: String = req.q(key).chars().take(400).collect();
        if text.is_empty() {
            continue;
        }
        // (The forms of the Developer section answer in English.)
        let text = match say.0 {
            Lang::Pl => i18n::translate_text(&text).unwrap_or(text),
            Lang::En => text,
        };
        let _ = write!(
            out,
            "<div class=\"{class}\" role=\"status\"><span>{}</span>",
            esc(&text)
        );
        if key == "ok" && !req.q("undo").is_empty() {
            let mut query: Vec<String> = req
                .query
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "ok" | "error" | "undo"))
                .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
                .collect();
            query.sort();
            let back = match query.is_empty() {
                true => req.path.to_string(),
                false => format!("{}?{}", req.path, query.join("&")),
            };
            let _ = write!(
                out,
                "<form method=\"post\" action=\"/undo\">{}{}<button class=\"button small\">{}</button></form>",
                hidden("rev", req.q("undo")),
                hidden("back", &back),
                say.s("Undo", "Cofnij")
            );
        }
        out.push_str("</div>");
    }
    out
}

fn page(req: &Req, status: StatusCode, title: &str, body: &str) -> Response {
    let say = Say::of(req);
    let out = format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\">\
         <meta name=\"theme-color\" content=\"#000000\"><title>{}</title>\
         {}<link rel=\"stylesheet\" href=\"/simple.css\"><link rel=\"icon\" href=\"/favicon.svg\">\
         <link rel=\"manifest\" href=\"/app.webmanifest\"></head><body>{}<main>{}{body}</main></body></html>",
        say.0.code(),
        esc(title),
        ui::NAV_STYLES,
        if req.authorized {
            places(req)
        } else {
            String::new()
        },
        said(req, say),
    );
    html(status, out)
}

/// The page before all others when the dashboard has a password.
pub(super) fn login(req: &Req, wrong: &str) -> Response {
    let say = Say::of(req);
    let title = say.s("Log in", "Zaloguj się");
    let said = match wrong {
        "" => "",
        wrong if wrong.starts_with("Too many") => say.s(
            "Too many tries. Wait a minute.",
            "Za dużo prób. Poczekaj minutę.",
        ),
        _ => say.s("This is not the password.", "To nie jest to hasło."),
    };
    let (status, wrong) = match said {
        "" => (StatusCode::OK, String::new()),
        said => (
            StatusCode::UNAUTHORIZED,
            format!("<p class=\"said wrong\" role=\"alert\">{said}</p>"),
        ),
    };
    let body = format!(
        "<h1>{title}</h1>{wrong}<form class=\"ask\" method=\"post\" action=\"/login\">\
         <input name=\"name\" value=\"xfeeder\" autocomplete=\"username\" hidden><label>{}\
         <input type=\"password\" name=\"password\" autocomplete=\"current-password\" required autofocus></label>\
         <button class=\"button main\">{title}</button></form>",
        say.s("Password of this panel", "Hasło do tego panelu"),
    );
    page(req, status, title, &body)
}

/// A form that another site sent here.
pub(super) fn from_elsewhere(req: &Req) -> Response {
    let say = Say::of(req);
    let title = say.s("Nothing was changed", "Nic nie zostało zmienione");
    let why = say.s(
        "This was not pressed in this panel. Open it again and press there.",
        "To nie zostało naciśnięte w tym panelu. Otwórz go jeszcze raz i naciśnij tam.",
    );
    nowhere(req, StatusCode::FORBIDDEN, title, why)
}

pub(super) fn not_found(req: &Req) -> Response {
    let say = Say::of(req);
    let title = say.s("There is no such page", "Nie ma takiej strony");
    nowhere(req, StatusCode::NOT_FOUND, title, "")
}

fn nowhere(req: &Req, status: StatusCode, title: &str, why: &str) -> Response {
    let body = format!(
        "<h1>{title}</h1><p>{why}</p><p><a class=\"button main\" href=\"/\">{}</a></p>",
        Say::of(req).s("Go to the start", "Przejdź na start")
    );
    page(req, status, title, &body)
}

/// For the home screen of a phone: black, without the browser around it.
const MANIFEST: &str = r##"{"name":"XFeeder","short_name":"XFeeder","start_url":"/","display":"standalone","background_color":"#000000","theme_color":"#000000","icons":[{"src":"/favicon.svg","sizes":"any","type":"image/svg+xml"}]}"##;

/// A phone gets no parts that only a wide screen shows: they would be hidden,
/// and still be made and sent. (Every browser of a phone has the word.)
fn is_phone(req: &Req) -> bool {
    let agent = req.headers.get(header::USER_AGENT);
    agent.is_some_and(|agent| agent.to_str().is_ok_and(|agent| agent.contains("Mobi")))
}

/// Two parts of a page: one below the other, and on a wide screen side by side.
fn halves(one: &str, other: &str) -> String {
    format!("<div class=\"halves\"><div>{one}</div><div>{other}</div></div>")
}

/// A list and what was chosen in it. A narrow screen has only the latter.
fn beside(list: &str, chosen: &str) -> String {
    format!(
        "<div class=\"beside\"><div class=\"list wide\">{list}</div><div class=\"one\">{chosen}</div></div>"
    )
}

fn back(to: &str, name: &str) -> String {
    format!("<a class=\"back\" href=\"{}\">{}</a>", esc(to), esc(name))
}

fn switch(name: &str, on: bool) -> String {
    format!(
        "<button class=\"switch\" role=\"switch\" aria-checked=\"{on}\" aria-label=\"{}\"></button>",
        esc(name)
    )
}

/// A row that leads somewhere, with what is set there.
fn row(to: &str, name: &str, set: &str) -> String {
    format!(
        "<li><a class=\"row\" href=\"{}\"><b>{}</b><span>{}</span></a></li>",
        esc(to),
        esc(name),
        esc(set)
    )
}

/// A row that is turned on or off. `fields`: what the form sends besides.
fn switch_row(action: &str, fields: &str, name: &str, what: &str, on: bool) -> String {
    format!(
        "<li><div class=\"row\"><b>{0}</b><span>{1}</span></div><form method=\"post\" action=\"{action}\">{fields}{2}{3}</form></li>",
        esc(name),
        esc(what),
        hidden("to", if on { "0" } else { "1" }),
        switch(name, on),
    )
}

// ----------------------------------------------------------------- config --

struct Loaded<'a> {
    path: &'a Path,
    text: String,
    value: Value,
    /// As the worker reads them; not every page asks.
    channels: OnceLock<Vec<Channel>>,
    /// config.json is no JSON: nothing is to be written over it.
    broken: bool,
}

/// One channel: its place in config.json and what it is there.
struct Place<'a> {
    group: String,
    key: String,
    name: String,
    channel: Option<&'a Channel>,
}

impl Place<'_> {
    fn query(&self) -> String {
        query_of(&self.group, &self.key)
    }

    fn fields(&self, rev: &str) -> String {
        hidden("group", &self.group) + &hidden("key", &self.key) + &hidden("rev", rev)
    }
}

fn query_of(group: &str, key: &str) -> String {
    format!("group={}&key={}", enc(group), enc(key))
}

impl<'a> Loaded<'a> {
    fn of(server: &'a Server) -> Self {
        let text = read_text(&server.paths.config);
        let parsed = serde_json::from_str::<Value>(&text);
        let broken = parsed.is_err() && !text.trim().is_empty();
        let value = parsed.unwrap_or_else(|_| json!({}));
        Self {
            path: &server.paths.config,
            text,
            value,
            channels: OnceLock::new(),
            broken,
        }
    }

    fn channels(&self) -> &[Channel] {
        self.channels.get_or_init(|| {
            config::load(self.path)
                .map_or_else(|_| runtime_channels(&self.value), |config| config.channels)
        })
    }

    fn rev(&self) -> String {
        revision(&self.text)
    }

    fn places(&self) -> Vec<Place<'_>> {
        ui::channel_entries(&self.value)
            .into_iter()
            .map(|(group, key, _)| self.place(group, key))
            .collect()
    }

    fn place(&self, group: String, key: String) -> Place<'_> {
        let channel = ui::resolved(self.channels(), &self.value, &group, &key);
        let named = self.value.get(&group).is_some_and(Value::is_object);
        let own = channel.and_then(|channel| channel.display.clone());
        let name = own.unwrap_or_else(|| ui::channel_label(&group, &key, named));
        Place {
            group,
            key,
            name,
            channel,
        }
    }

    /// The channel of a request.
    fn asked(&self, group: &str, key: &str) -> Option<Place<'_>> {
        ui::find_channel(&self.value, group, key)?;
        Some(self.place(group.to_string(), key.to_string()))
    }
}

/// Writes config.json and goes on at `to`, where the page says what was done
/// and offers to take it back.
fn save(server: &Server, loaded: &Loaded, next: &Value, to: &str, done: &str) -> Response {
    match server.store(next, &loaded.text, true) {
        // (Before the very first settings there is nothing to go back to.)
        Ok(()) if loaded.text.trim().is_empty() => redirect(to, done, false),
        Ok(()) => {
            let rev = revision(&read_text(&server.paths.config));
            let (path, anchor) = to.split_once('#').unwrap_or((to, ""));
            let and = if path.contains('?') { '&' } else { '?' };
            let mut to = format!("{path}{and}undo={rev}&ok={}", enc(done));
            if !anchor.is_empty() {
                let _ = write!(to, "#{anchor}");
            }
            redirect(&to, "", false)
        }
        Err(problems) => redirect(to, &problems.errors.join("; "), true),
    }
}

fn gone(say: Say) -> Response {
    let text = say.s(
        "This channel is no longer there.",
        "Tego kanału już nie ma.",
    );
    redirect("/channels", text, true)
}

fn changed_meanwhile(to: &str, say: Say) -> Response {
    let text = say.s(
        "Something else was changed in the meantime. Try once more.",
        "W międzyczasie coś się zmieniło. Spróbuj jeszcze raz.",
    );
    redirect(to, text, true)
}

/// Changes one channel. `moves`: what its history hangs on (where it posts,
/// what it reads), so that nothing old is posted again for it.
fn change(
    server: &Server,
    req: &Req,
    to: &str,
    done: &str,
    moves: bool,
    how: impl FnOnce(&mut Map<String, Value>),
) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let (group, key) = (req.f("group"), req.f("key"));
    // (In a list a channel is known by its number only.)
    let numbered = loaded.value.get(group).is_some_and(Value::is_array);
    if loaded.broken || (numbered && req.f("rev") != loaded.rev()) {
        return changed_meanwhile(to, say);
    }
    let Some(raw) = ui::find_channel(&loaded.value, group, key) else {
        return gone(say);
    };
    let mut channel = ui::channel_data(&raw);
    how(&mut channel);
    let mut channel = Value::Object(channel);
    if moves {
        ui::keep_delivery_key(server, &loaded.value, Some((group, key)), &mut channel);
    }
    let mut next = loaded.value.clone();
    if let Err(message) = ui::place(&mut next, Some((group, key)), group, key, channel) {
        return redirect(to, &message, true);
    }
    save(server, &loaded, &next, to, done)
}

/// `POST /undo`: config.json as it was before the last change, when nothing
/// was changed since.
fn undo(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let back = i18n::safe_back(req.f("back"));
    let kept = server.paths.config.with_extension("json.bak");
    let _alone = server.alone();
    let (now, before) = (read_text(&server.paths.config), read_text(&kept));
    if revision(&now) != req.f("rev") || serde_json::from_str::<Value>(&before).is_err() {
        let text = say.s(
            "Something was changed since, so this is no longer taken back.",
            "Od tamtej pory coś się zmieniło, więc tego już nie cofnę.",
        );
        return redirect(back, text, true);
    }
    let written =
        write_private(&server.paths.config, &before).and_then(|()| write_private(&kept, &now));
    match written {
        Ok(()) => redirect(back, say.s("Taken back.", "Cofnięte."), false),
        Err(error) => redirect(back, &crate::diag::sanitize_text(&error.to_string()), true),
    }
}

// ----------------------------------------------------------------- router --

/// The answer to a request for one of these pages; `None` when it is one of
/// the Developer section's.
pub(super) async fn handle(server: &Server, req: &Req<'_>) -> Option<Response> {
    let post = *req.method == Method::POST;
    Some(match (post, req.path) {
        (false, "/") => start(server, req).await,
        (false, "/repairs") => repairs(server, req).await,
        (true, "/repairs/again") => try_again(server, req),
        (true, "/repairs/remove") => remove_everywhere(server, req),
        (true, "/start") => turn_on(server, req).await,
        (true, "/undo") => undo(server, req),
        (false, "/channels") => channels(server, req).await,
        (false, "/c") => channel(server, req).await,
        (true, "/c/on") => channel_on(server, req),
        (true, "/c/switch") => channel_switch(server, req),
        (true, "/c/remove") => site_remove(server, req),
        (_, "/c/quiet") => quiet_hours(server, req),
        (_, "/c/words" | "/c/without") => words(server, req),
        (_, "/c/ping") => who_to_ping(server, req),
        (_, "/c/once") => once_a_day(server, req),
        (_, "/c/often") => how_often(server, req),
        (_, "/c/delete") => channel_delete(server, req),
        (false, "/posts") => posts(server, req),
        (false, "/settings") => settings(server, req),
        (true, "/settings/switch") => settings_switch(server, req),
        (_, "/settings/quiet") => quiet_hours(server, req),
        (true, "/settings/language") => posts_language(server, req),
        (false, "/settings/update") => update_page::show(server, req).await,
        (true, path) if path.starts_with("/settings/update/") => {
            update_page::press(server, req).await
        }
        (false, "/developer") => developer(req),
        (false, "/add") => add(server, req, ""),
        (true, "/add") => look(server, req).await,
        (true, "/add/save") => add_save(server, req),
        (false, "/hello") => hello(server, req, ""),
        (true, "/hello") => connect(server, req).await,
        _ => return None,
    })
}

/// What these pages have besides their own: open to all, as the styles are.
pub(super) fn asset(path: &str) -> Option<Response> {
    Some(match path {
        "/simple.css" => ui::asset("text/css; charset=utf-8", include_str!("simple.css")),
        "/nav.css" => ui::asset("text/css; charset=utf-8", include_str!("nav.css")),
        "/app.webmanifest" => ui::asset("application/manifest+json", MANIFEST),
        _ => return None,
    })
}

// ------------------------------------------------------------------ sites --

/// The posts that a page looks through.
fn last_posts(server: &Server) -> Vec<Listed> {
    crate::sent::listed(&crate::sent::path_for(&server.paths.cache), 2_000)
}

type Feeds = Arc<BTreeMap<String, Value>>;

/// How all feeds are, without their entries. The file of 450 feeds has 38 MB
/// and takes 0.1 s to read, so it is read again only when it is another one.
#[derive(Default)]
pub(super) struct Health(Mutex<Option<((SystemTime, u64), Feeds)>>);

impl Health {
    fn of(&self, server: &Server) -> Feeds {
        let path = crate::state::feed_state_path(&server.paths.cache);
        let file = std::fs::metadata(path).ok();
        let file = file.and_then(|file| Some((file.modified().ok()?, file.len())));
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((from, feeds)) = &*known
            && Some(*from) == file
        {
            return feeds.clone();
        }
        let feeds = Arc::new(ui::feed_snapshots(server, |_| Keep::Nothing));
        *known = file.map(|file| (file, feeds.clone()));
        feeds
    }
}

/// What a site is called, and when it had something new or since when it does
/// not answer.
struct Site {
    url: String,
    name: String,
    /// The class of the line below the name, and the line.
    state: (&'static str, String),
    away_since: Option<i64>,
    nothing_there: bool,
    problem: String,
}

fn host(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?.trim_start_matches("www.");
    Some(host.to_string())
}

/// "Minecraft" of a game's feed on Steam, "yhymid/XFeeder" on GitHub, the name
/// of a channel on YouTube; of all others the address of the site.
fn site_name(url: &str, saved: &Value, posts: &[Listed]) -> String {
    let entries = saved["items"].as_array().map_or(&[][..], Vec::as_slice);
    let posted = posts.iter().find(|post| post.source == url);
    if let Some(name) = posted.map(Listed::subject).filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    if let Some(name) = crate::subject::of_feed(url, entries) {
        return name;
    }
    if let Some(name) = js::trimmed_str(&saved["calendar"]["name"]) {
        return js::prefix16(name, 60).to_string();
    }
    let parts: Vec<&str> = url.split('/').skip(2).collect();
    match parts[..] {
        ["api.github.com", "repos", owner, name, ..] | ["github.com", owner, name, ..] => {
            return format!("{owner}/{name}");
        }
        _ => {}
    }
    // (What a program asks may be elsewhere than what people read.)
    let read = entries.first().map(crate::sender::site);
    let own = host(url);
    read.filter(|read| !read.is_empty())
        .or(own)
        .unwrap_or_else(|| crate::diag::sanitize_url(url))
}

/// What tells an address from the others of its site: "gry" of
/// `pepper.pl/rss/grupa/gry`, "cat=5" of `a.example/feed?cat=5`.
fn part_of_site(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let part = |part: &str| -> Option<String> {
        let part = match part.rsplit_once('.') {
            Some((name, "xml" | "rss" | "atom" | "json" | "php" | "html")) => name,
            _ => part,
        };
        let said = !matches!(part, "" | "feed" | "feeds" | "rss" | "atom" | "index");
        said.then(|| crate::text::percent_decode_lossy(part))
    };
    let query = || url.query().map(crate::text::percent_decode_lossy);
    url.path().rsplit('/').find_map(part).or_else(query)
}

/// Several addresses of one site in a channel: each name says which it is.
fn told_apart(mut sites: Vec<Site>) -> Vec<Site> {
    let names: Vec<String> = sites.iter().map(|site| site.name.clone()).collect();
    for site in &mut sites {
        if names.iter().filter(|name| **name == site.name).count() > 1
            && let Some(part) = part_of_site(&site.url)
        {
            site.name = format!("{}, {part}", site.name);
        }
    }
    sites
}

fn site(say: Say, url: &str, saved: &Value, posts: &[Listed]) -> Site {
    let now = chrono::Utc::now().timestamp_millis();
    let health = &saved["health"];
    let failures = health["consecutiveFailures"].as_u64().unwrap_or(0);
    let since = health["failingSince"].as_i64().filter(|at| *at > 0);
    let since = since.filter(|at| failures > 0 && now - at >= AWAY_MS);
    let nothing_there = failures == 0 && crate::feed::is_feedless(saved);
    let entries = saved["items"].as_array().map_or(&[][..], Vec::as_slice);
    let newest = entries.iter().filter_map(|entry| at(&entry["isoDate"]));
    let newest = newest.filter(|at| *at <= now).max();
    // (Builds of a game, who is live: their entries are kept elsewhere.)
    let posted = || posts.iter().find(|post| post.source == url);
    let newest = newest.or_else(|| posted().map(|post| post.sent_at));
    // (Of a calendar.)
    let event = &saved["calendar"];
    let event = event["at"]
        .as_i64()
        .filter(|at| *at > now)
        .zip(event["title"].as_str());
    let state = if let Some(since) = since {
        let time = say.time(now - since);
        let said = say.s("has not answered for", "nie odpowiada od");
        ("stop", format!("{said} {time}"))
    } else if nothing_there {
        let said = say.s("nothing to follow here", "nie ma tu czego śledzić");
        ("stop", said.to_string())
    } else if let Some((at, title)) = event {
        let said = say.s("next", "następne");
        let title = js::prefix16(title, 80);
        ("", format!("{said} {}: {title}", say.clock(at)))
    } else if let Some(newest) = newest {
        let said = say.s("something new", "nowy wpis");
        ("", format!("{said} {}", say.ago(newest)))
    } else if entries.is_empty() && saved["answers"] != true {
        let said = say.s("not looked at yet", "jeszcze niesprawdzona");
        ("", said.to_string())
    } else {
        ("", say.s("works", "działa").to_string())
    };
    Site {
        url: url.to_string(),
        name: site_name(url, saved, posts),
        state,
        away_since: since,
        nothing_there,
        problem: js::to_string_or_empty(&saved["problem"]),
    }
}

// ------------------------------------------------------------------ start --

/// Something that only somebody can put right.
enum Repair {
    /// Discord does not know the address of a channel any more, or the channel
    /// never had one.
    Nowhere {
        name: String,
        query: String,
        gone: bool,
    },
    Site {
        site: Site,
        channels: Vec<String>,
    },
}

async fn to_repair(
    server: &Server,
    loaded: &Loaded<'_>,
    posts: &[Listed],
    say: Say,
) -> Vec<Repair> {
    let mut found = Vec::new();
    // What the worker was told by those it posts to.
    let told = read_json(&crate::telemetry::runtime_path(&server.paths.config));
    let mut used: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let places = loaded.places();
    for place in &places {
        let Some(channel) = place.channel.filter(|channel| channel.enabled) else {
            continue;
        };
        let mut gone = told["refused"][channel.label()]["webhook"].is_string();
        if gone && ui::is_discord_webhook(&channel.webhook) {
            // (The worker knows it from its last post. Meanwhile somebody may
            // have given another address.)
            let now = ui::webhook_info(channel.webhook.clone()).await;
            gone = !matches!(now, ui::Hook::Ok { .. });
        }
        if gone || !has_target(channel) {
            found.push(Repair::Nowhere {
                name: place.name.clone(),
                query: place.query(),
                gone,
            });
        }
        for feed in &channel.feeds {
            if !channel.borrowed.contains_key(feed) {
                used.entry(feed).or_default().push(place.name.clone());
            }
        }
    }
    let saved = server.health.of(server);
    let mut sites: Vec<(Site, Vec<String>)> = Vec::new();
    for (url, channels) in used {
        let Some(saved) = saved.get(url) else {
            continue;
        };
        let site = site(say, url, saved, posts);
        if site.away_since.is_some() || site.nothing_there {
            sites.push((site, channels));
        }
    }
    // Those first that went last: they are the news.
    sites.sort_by_key(|(site, _)| std::cmp::Reverse(site.away_since.unwrap_or(0)));
    let sites = sites
        .into_iter()
        .map(|(site, channels)| Repair::Site { site, channels });
    found.extend(sites);
    found
}

fn has_target(channel: &Channel) -> bool {
    channel.has_webhook()
        || channel.telegram.as_ref().is_some_and(|t| t.is_target())
        || channel.slack.is_some()
        || channel.mattermost.is_some()
        || channel.json_webhook.is_some()
}

fn repair_html(say: Say, repair: &Repair) -> String {
    match repair {
        Repair::Nowhere { name, query, gone } => {
            let said = match gone {
                true => say.s(
                    "Discord no longer knows the address of this channel, so nothing arrives.",
                    "Discord nie zna już adresu tego kanału, więc nic nie dochodzi.",
                ),
                false => say.s(
                    "This channel has no place to send posts to.",
                    "Ten kanał nie ma gdzie wysyłać postów.",
                ),
            };
            format!(
                "<p><b>{}</b><br>{said}</p><div class=\"pair\"><a class=\"button\" href=\"/hello?{}\">{}</a></div>",
                esc(name),
                esc(query),
                say.s("Give a new address", "Podaj nowy adres")
            )
        }
        Repair::Site { site, channels } => {
            let mut more = String::new();
            let why = why(say, &site.problem);
            if !why.is_empty() {
                let _ = write!(more, "{}. ", capital(&why));
            }
            let from = match channels.len() {
                1 => say.s("Channel", "Kanał"),
                _ => say.s("Channels", "Kanały"),
            };
            let _ = write!(more, "{from}: {}.", channels.join(", "));
            let url = hidden("url", &site.url);
            format!(
                "<p><b>{}</b> {}.<br><span class=\"quiet\">{}</span></p><div class=\"pair\">\
                 <form method=\"post\" action=\"/repairs/again\">{url}<button class=\"button\">{}</button></form>\
                 <form method=\"post\" action=\"/repairs/remove\">{url}<button class=\"button stop\">{}</button></form></div>",
                esc(&site.name),
                esc(&site.state.1),
                esc(&more),
                say.s("Try now", "Spróbuj teraz"),
                say.s("Remove site", "Usuń stronę"),
            )
        }
    }
}

/// Why a site does not answer, without the number that it said.
fn why(say: Say, problem: &str) -> String {
    let why = crate::trouble::why(problem, |en, pl| say.s(en, pl));
    let number = why.split_once(", ").filter(|(number, _)| {
        number.len() == 3 && number.bytes().all(|digit| digit.is_ascii_digit())
    });
    number.map_or(why.clone(), |(_, words)| words.to_string())
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

fn post_row(say: Say, post: &Listed, labels: &HashMap<String, String>, when: &str) -> String {
    let title = match post.title() {
        "" => say.s("Without a title", "Bez tytułu"),
        title => title,
    };
    let link = post.link();
    let from = labels.get(&post.channel).map_or("", String::as_str);
    let below: Vec<&str> = [from, when]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    let said = format!(
        "<b>{}</b><span><i>{}</i></span>",
        esc(title),
        // (The comma is the style sheet's: a table has none.)
        below
            .iter()
            .map(|part| esc(part))
            .collect::<Vec<_>>()
            .join("</i><i>")
    );
    match link.starts_with("https://") || link.starts_with("http://") {
        true => format!(
            "<li><a class=\"row\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{said}</a></li>",
            esc(link)
        ),
        false => format!("<li><div class=\"row\">{said}</div></li>"),
    }
}

/// config.json cannot be read: nothing on these pages can go on from it.
fn broken(req: &Req) -> Response {
    let say = Say::of(req);
    let body = format!(
        "<h1 class=\"state stop\">{}</h1><p>{}</p><p><a class=\"button main\" href=\"/advanced\">{}</a></p>",
        say.s("The settings file has a mistake", "Plik ustawień ma błąd"),
        say.s(
            "XFeeder goes on with the settings from before. Somebody edited config.json, and it can no longer be read.",
            "XFeeder działa na ustawieniach sprzed zmiany. Ktoś edytował config.json i nie da się go już odczytać.",
        ),
        say.s("Open the file", "Otwórz plik"),
    );
    page(req, StatusCode::OK, "XFeeder", &body)
}

async fn start(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    if loaded.broken {
        return broken(req);
    }
    let sends = loaded
        .channels()
        .iter()
        .any(|channel| !channel.feeds.is_empty());
    if loaded.places().is_empty() {
        return hello(server, req, "");
    }
    let posts = last_posts(server);
    let wrong = to_repair(server, &loaded, &posts, say).await;
    let ready = worker_runs(&server.paths);
    let (class, head) = match (ready, wrong.len()) {
        (false, _) => (
            " stop",
            say.s("XFeeder is off", "XFeeder jest wyłączony")
                .to_string(),
        ),
        (true, 0) => ("", say.s("All is well", "Wszystko działa").to_string()),
        (true, count) => {
            let things = say.count(
                count,
                ["thing to repair", "things to repair"],
                ["rzecz do naprawy", "rzeczy do naprawy", "rzeczy do naprawy"],
            );
            (
                " wait",
                format!("{}{things}", say.s("It works. ", "Działa. ")),
            )
        }
    };
    let midnight = chrono::Local::now()
        .date_naive()
        .and_time(chrono::NaiveTime::MIN);
    let midnight = midnight.and_local_timezone(chrono::Local).earliest();
    let midnight = midnight.map_or(i64::MAX, |at| at.timestamp_millis());
    let today = posts.iter().filter(|post| post.sent_at >= midnight).count();
    let last = posts.first().map(|post| say.ago(post.sent_at));
    let sent = match (today, last) {
        (_, None) => match counted(server) {
            0 => say
                .s("Nothing sent yet.", "Jeszcze nic nie wysłał.")
                .to_string(),
            count => format!(
                "{} {}.",
                say.s("Sent in the last day:", "Przez ostatnią dobę wysłał"),
                say.posts(count)
            ),
        },
        (0, Some(last)) => format!(
            "{} {last}.",
            say.s(
                "Nothing sent today. The last post was",
                "Dziś nic nie wysłał. Ostatni post"
            )
        ),
        (today, Some(last)) => format!(
            "{} {}, {} {last}.",
            say.s("Sent today:", "Dziś wysłał"),
            say.posts(today),
            say.s("the last one", "ostatni")
        ),
    };
    let mut body = format!(
        "<h1 class=\"state{class}\">{}</h1><p class=\"quiet\">{}</p>",
        esc(&head),
        esc(&sent)
    );
    if !ready {
        body.push_str(&match server.worker_control {
            true => format!(
                "<form method=\"post\" action=\"/start\"><p><button class=\"button main\">{}</button></p></form>",
                say.s("Turn it on", "Włącz")
            ),
            false => format!(
                "<p>{}</p>",
                say.s(
                    "Start it where it is installed. Until then nothing is sent.",
                    "Uruchom go tam, gdzie jest zainstalowany. Do tego czasu nic nie wyśle.",
                )
            ),
        });
    }
    let main = if ready { " main" } else { "" };
    let _ = write!(
        body,
        "<p{}><a class=\"button{main}\" href=\"/add\">{}</a></p>",
        if is_phone(req) {
            ""
        } else {
            " class=\"narrow\""
        },
        say.s("Add a site", "Dodaj stronę")
    );
    if !is_phone(req) {
        // With a mouse the address goes in on the first page.
        let _ = write!(
            body,
            "<form class=\"ask inline\" method=\"post\" action=\"/add\"><label>{}{}</label><button class=\"button{main}\">{}</button></form>",
            say.s("A new site, game or channel", "Nowa strona, gra albo kanał"),
            address_field(say, ""),
            say.s("Add", "Dodaj")
        );
    }
    if !sends {
        let _ = write!(
            body,
            "<p class=\"quiet\">{}</p>",
            say.s(
                "No channel follows anything yet. Add the first site.",
                "Żaden kanał jeszcze niczego nie śledzi. Dodaj pierwszą stronę.",
            )
        );
    }
    if !wrong.is_empty() {
        let _ = write!(body, "<h2>{}</h2>", say.s("To repair", "Do naprawy"));
        body.extend(
            wrong
                .iter()
                .take(REPAIRS)
                .map(|repair| repair_html(say, repair)),
        );
        if wrong.len() > REPAIRS {
            let _ = write!(
                body,
                "<p><a class=\"button\" href=\"/repairs\">{} ({})</a></p>",
                say.s("Show all", "Pokaż wszystkie"),
                wrong.len()
            );
        }
    }
    if !posts.is_empty() {
        let labels = ui::channel_labels(server, &loaded.value);
        let mut sent = format!(
            "<h2>{}</h2><ul class=\"rows posts\">",
            say.s("Sent lately", "Ostatnio wysłane")
        );
        let count = match is_phone(req) {
            true => LAST_POSTS,
            false => LAST_POSTS_WIDE,
        };
        for post in posts.iter().take(count) {
            sent.push_str(&post_row(say, post, &labels, &say.ago(post.sent_at)));
        }
        let _ = write!(
            sent,
            "</ul><p><a class=\"button\" href=\"/posts\">{}</a></p>",
            say.s("All posts", "Wszystkie posty")
        );
        body = halves(&body, &sent);
    }
    page(req, StatusCode::OK, "XFeeder", &body)
}

/// Posts of the last day wherever they went (`sent.json` has Discord's).
fn counted(server: &Server) -> usize {
    let activity = super::structured_activity(&server.paths.config, 1);
    let count = activity["summary"]["deliveries24h"].as_u64();
    count.map_or(0, |count| usize::try_from(count).unwrap_or(0))
}

async fn repairs(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let posts = last_posts(server);
    let wrong = to_repair(server, &loaded, &posts, say).await;
    let title = say.s("To repair", "Do naprawy");
    let mut body = back("/", "Start") + &format!("<h1>{title}</h1>");
    if wrong.is_empty() {
        let _ = write!(
            body,
            "<p>{}</p>",
            say.s("Nothing. All is well.", "Nic. Wszystko działa.")
        );
    }
    body.extend(wrong.iter().map(|repair| repair_html(say, repair)));
    page(req, StatusCode::OK, title, &body)
}

/// Back to where a button of [`repair_html`] was pressed.
fn from_repairs(req: &Req) -> &'static str {
    let referer = req.headers.get(header::REFERER);
    let referer = referer.and_then(|from| from.to_str().ok()).unwrap_or("");
    match referer
        .split('?')
        .next()
        .unwrap_or("")
        .ends_with("/repairs")
    {
        true => "/repairs",
        false => "/",
    }
}

fn try_again(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let request = crate::requests::Request::Enable {
        feed: req.f("url").trim().to_string(),
    };
    let to = from_repairs(req);
    match crate::requests::submit(&ui::requests_dir(server), &request) {
        Ok(()) => redirect(
            to,
            say.s(
                "It is asked again. In a minute or two you will know.",
                "Pytam jeszcze raz. Za minutę lub dwie będzie wiadomo.",
            ),
            false,
        ),
        Err(error) => redirect(to, &crate::diag::sanitize_text(&error.to_string()), true),
    }
}

fn remove_everywhere(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let to = from_repairs(req);
    let url = req.f("url").trim();
    let mut next = loaded.value.clone();
    for (group, key, raw) in ui::channel_entries(&loaded.value) {
        let mut channel = ui::channel_data(&raw);
        if !without_site(&mut channel, url) {
            continue;
        }
        let mut channel = Value::Object(channel);
        ui::keep_delivery_key(server, &loaded.value, Some((&group, &key)), &mut channel);
        if let Err(message) = ui::place(&mut next, Some((&group, &key)), &group, &key, channel) {
            return redirect(to, &message, true);
        }
    }
    if loaded.broken || next == loaded.value {
        return changed_meanwhile(to, say);
    }
    save(server, &loaded, &next, to, &removed(say, url))
}

fn removed(say: Say, url: &str) -> String {
    let name = host(url).unwrap_or_else(|| url.to_string());
    format!("{} {name}.", say.s("Removed:", "Usunięte:"))
}

async fn turn_on(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    if let Err((_, message)) = server.worker_run("start").await {
        return redirect("/", &message, true);
    }
    // (The page should not say "off" to somebody who has just turned it on.)
    for _ in 0..80 {
        if worker_runs(&server.paths) {
            return redirect(
                "/",
                say.s("XFeeder is on.", "XFeeder jest włączony."),
                false,
            );
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let text = say.s(
        "It is starting. Look again in a moment.",
        "Włącza się. Zajrzyj tu za chwilę.",
    );
    redirect("/", text, false)
}

// --------------------------------------------------------------- channels --

async fn channels(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    if loaded.broken {
        return broken(req);
    }
    let places = loaded.places();
    let Some(first) = places.first() else {
        return hello(server, req, "");
    };
    let posts = last_posts(server);
    let title = say.s("Channels", "Kanały");
    if is_phone(req) {
        let list = channel_list(say, &loaded, &posts, None);
        return page(req, StatusCode::OK, title, &list);
    }
    // On a wide screen the first one is open.
    let one = one_channel(server, req, &loaded, first, &posts).await;
    let body = format!(
        "<div class=\"beside three\"><div class=\"list\">{}</div><div class=\"one wide\">{one}</div><div class=\"wide\">{}</div></div>",
        channel_list(say, &loaded, &posts, Some(first)),
        sent_there(say, first, &posts)
    );
    page(req, StatusCode::OK, title, &body)
}

/// All channels. `open`: the one that stands beside the list.
fn channel_list(say: Say, loaded: &Loaded, posts: &[Listed], open: Option<&Place>) -> String {
    let rev = loaded.rev();
    let mut last: HashMap<&str, i64> = HashMap::new();
    for post in posts.iter().rev() {
        last.insert(&post.channel, post.sent_at);
    }
    let mut body = format!(
        "<h1>{}</h1><p class=\"quiet narrow\">{}</p><ul class=\"rows\">",
        say.s("Channels", "Kanały"),
        say.s(
            "Here you decide what goes to Discord.",
            "Tu decydujesz, co trafia na Discorda.",
        )
    );
    for (number, place) in loaded.places().iter().enumerate() {
        let enabled = place.channel.is_none_or(|channel| channel.enabled);
        let sites = place.channel.map_or(0, |channel| channel.feeds.len());
        let posted = place.channel.and_then(|channel| {
            let mut keys = keys_of(channel);
            keys.find_map(|key| last.get(key))
        });
        let when = match (enabled, posted) {
            (false, _) => say.s("off", "wyłączony").to_string(),
            (true, Some(at)) => format!("{} {}", say.s("last post", "post"), say.ago(*at)),
            // (Only what went to Discord is kept with its time.)
            (true, None) if place.channel.is_some_and(|channel| !channel.has_webhook()) => {
                String::new()
            }
            (true, None) => say.s("no posts yet", "jeszcze bez postów").to_string(),
        };
        let about = [say.sites(sites), when].into_iter();
        let about: Vec<String> = about.filter(|part| !part.is_empty()).collect();
        let is_open =
            open.is_some_and(|open| (&open.group, &open.key) == (&place.group, &place.key));
        let back = match open {
            Some(open) => format!("/c?{}#c{number}", open.query()),
            None => format!("/channels#c{number}"),
        };
        let _ = write!(
            body,
            "<li id=\"c{number}\"><a class=\"row\" href=\"/c?{}#c{number}\"{}><b>{}</b><span>{}</span></a>\
             <form method=\"post\" action=\"/c/on\">{}{}{}{}</form></li>",
            esc(&place.query()),
            if is_open {
                " aria-current=\"true\""
            } else {
                ""
            },
            esc(&place.name),
            esc(&about.join(", ")),
            place.fields(&rev),
            hidden("back", &back),
            hidden("to", if enabled { "0" } else { "1" }),
            switch(
                &format!("{} {}", say.s("Channel", "Kanał"), place.name),
                enabled
            ),
        );
    }
    let _ = write!(
        body,
        "</ul><p><a class=\"button\" href=\"/hello\">{}</a></p>",
        say.s("Add a channel", "Dodaj kanał")
    );
    body
}

/// The names that the posts of a channel have.
fn keys_of(channel: &Channel) -> impl Iterator<Item = &str> {
    let keys = [Some(&channel.cache_key), channel.legacy_cache_key.as_ref()];
    keys.into_iter().flatten().map(String::as_str)
}

/// What a channel sent lately, for the third column.
fn sent_there(say: Say, place: &Place, posts: &[Listed]) -> String {
    let Some(channel) = place.channel.filter(|channel| channel.has_webhook()) else {
        return String::new();
    };
    let its = |post: &&Listed| keys_of(channel).any(|key| key == post.channel);
    let mut its = posts.iter().filter(its).take(LAST_POSTS).peekable();
    let title = say.s("Sent lately", "Ostatnio wysłane");
    if its.peek().is_none() {
        let none = say.s("Nothing yet.", "Jeszcze nic.");
        return format!("<h2>{title}</h2><p class=\"quiet\">{none}</p>");
    }
    let nobody = HashMap::new();
    let rows = its.map(|post| post_row(say, post, &nobody, &say.ago(post.sent_at)));
    format!(
        "<h2>{title}</h2><ul class=\"rows posts\">{}</ul><p><a class=\"button\" href=\"/posts?channel={}\">{}</a></p>",
        rows.collect::<String>(),
        esc(&enc(&place.name)),
        say.s("All of this channel", "Wszystkie z tego kanału")
    )
}

/// Where a channel sends its posts, in words.
fn target(say: Say, channel: &Channel, hook: Option<&str>) -> String {
    let mut to = Vec::new();
    if channel.has_webhook() {
        to.push(match hook {
            Some(name) => format!("Discord, {name}"),
            None => "Discord".to_string(),
        });
    }
    if channel.telegram.as_ref().is_some_and(|t| t.is_target()) {
        to.push("Telegram".into());
    }
    if channel.slack.is_some() {
        to.push("Slack".into());
    }
    if channel.mattermost.is_some() {
        to.push("Mattermost".into());
    }
    if channel.json_webhook.is_some() {
        to.push(say.s("another service", "inna usługa").into());
    }
    match to.is_empty() {
        true => say.s("nowhere yet", "jeszcze nigdzie").to_string(),
        false => to.join(", "),
    }
}

/// What a channel has under a key, itself or from its defaults.
fn set<'a>(channel: &'a Channel, root: &'a Value, key: &str) -> &'a Value {
    let own = js::get(&channel.raw, key);
    match own.is_null() {
        true => default_of(root, key),
        false => own,
    }
}

fn default_of<'a>(root: &'a Value, key: &str) -> &'a Value {
    let mut all = ["ChannelDefaults", "DefaultChannel"]
        .into_iter()
        .map(|name| js::get(js::get(root, name), key));
    all.find(|value| !value.is_null()).unwrap_or(&Value::Null)
}

fn is_on(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
}

/// "23:00–7:00"
fn hours(value: &Value) -> Option<String> {
    let time = |key: &str| {
        let time = js::trimmed_str(js::get(value, key))?;
        Some(time.strip_prefix('0').unwrap_or(time).to_string())
    };
    Some(format!("{}–{}", time("From")?, time("To")?))
}

/// The words of `Include` or `Exclude`, when they are nothing but words:
/// patterns and rules for single fields are for the full form.
fn plain_words(filters: &Value, key: &str) -> Option<Vec<String>> {
    let list = match js::get(filters, key) {
        Value::Null => return Some(Vec::new()),
        Value::String(one) => vec![Value::String(one.clone())],
        Value::Array(list) => list.clone(),
        _ => return None,
    };
    let word = |value: &Value| {
        let word = value.as_str()?.trim();
        let pattern = word.len() > 1 && word.starts_with('/') && word[1..].contains('/');
        (!pattern && !word.contains(',')).then(|| word.to_string())
    };
    list.iter().map(word).collect()
}

/// The ID of a role, as it is or as Discord writes a mention of it.
fn role_id(text: &str) -> Option<String> {
    let text = text.trim();
    let id = text
        .strip_prefix("<@&")
        .and_then(|text| text.strip_suffix('>'))
        .unwrap_or(text);
    let whole = (15..=21).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    whole.then(|| id.to_string())
}

/// Who a channel mentions and for which words, when it is no more than its
/// page asks for: nobody (empty), `@here`, `@everyone` or the ID of one role.
/// Several, people, prices and the like are for the full form.
fn plain_ping(ping: &Value) -> Option<(String, Vec<String>)> {
    let named = |value: &Value| match js::to_string_or_empty(value).trim() {
        all @ ("@here" | "@everyone") => Some(all.to_string()),
        role => role_id(role),
    };
    match ping {
        Value::Null | Value::Bool(false) => Some((String::new(), Vec::new())),
        Value::String(_) | Value::Number(_) => Some((named(ping)?, Vec::new())),
        Value::Array(list) if list.len() == 1 => plain_ping(&list[0]),
        Value::Object(rule) => {
            let known = ["Roles", "Everyone", "Here", "Include"];
            if rule
                .iter()
                .any(|(key, set)| !set.is_null() && !known.contains(&key.as_str()))
            {
                return None;
            }
            let mut who = match js::get(ping, "Roles") {
                Value::Null => Vec::new(),
                Value::Array(roles) => roles.iter().map(named).collect::<Option<Vec<_>>>()?,
                role => vec![named(role)?],
            };
            for (key, all) in [("Here", "@here"), ("Everyone", "@everyone")] {
                who.extend(is_on(js::get(ping, key)).then(|| all.to_string()));
            }
            let words = plain_words(ping, "Include")?;
            match who.len() {
                0 => Some((String::new(), Vec::new())),
                1 => Some((who.remove(0), words)),
                _ => None,
            }
        }
        _ => None,
    }
}

async fn channel(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let Some(place) = loaded.asked(req.q("group"), req.q("key")) else {
        return gone(say);
    };
    if place.channel.is_none() {
        return gone(say);
    }
    let posts = last_posts(server);
    let mut body = one_channel(server, req, &loaded, &place, &posts).await;
    if !is_phone(req) {
        body = format!(
            "<div class=\"beside three\"><div class=\"list wide\">{}</div><div class=\"one\">{body}</div><div class=\"wide\">{}</div></div>",
            channel_list(say, &loaded, &posts, Some(&place)),
            sent_there(say, &place, &posts)
        );
    }
    page(req, StatusCode::OK, &place.name, &body)
}

/// A channel: its sites, and the eight things to set.
async fn one_channel(
    server: &Server,
    req: &Req<'_>,
    loaded: &Loaded<'_>,
    place: &Place<'_>,
    posts: &[Listed],
) -> String {
    let say = Say::of(req);
    let Some(channel) = place.channel else {
        return String::new();
    };
    let rev = loaded.rev();
    let fields = place.fields(&rev);
    let query = place.query();
    let here = format!("/c?{query}");
    let feeds: Vec<&str> = channel.feeds.iter().map(String::as_str).collect();
    let all = req.q("all") == "1";
    let shown = if all {
        feeds.len()
    } else {
        feeds.len().min(SITES)
    };
    let saved = ui::feed_snapshots(
        server,
        ui::keep_of(Keep::Plain, feeds[..shown].iter().copied()),
    );
    let hook = match ui::is_discord_webhook(&channel.webhook) {
        true => match ui::webhook_info(channel.webhook.clone()).await {
            ui::Hook::Ok { name, .. } => Some(name).filter(|name| !name.is_empty()),
            ui::Hook::Gone => Some(
                say.s("no longer known there", "adres już nie działa")
                    .into(),
            ),
            ui::Hook::Failed(_) => None,
        },
        false => None,
    };
    let mut body = format!(
        "<div class=\"narrow\">{}</div><div class=\"head\"><h1>{}</h1><form method=\"post\" action=\"/c/on\">{fields}{}{}{}</form></div><p class=\"quiet\">{}</p>",
        back("/channels", say.s("Channels", "Kanały")),
        esc(&place.name),
        hidden("back", &here),
        hidden("to", if channel.enabled { "0" } else { "1" }),
        switch(
            &format!("{} {}", say.s("Channel", "Kanał"), place.name),
            channel.enabled
        ),
        match (channel.enabled, next_message(channel)) {
            (false, _) => say
                .s(
                    "Off. Nothing is sent until you turn it on.",
                    "Wyłączony. Nic nie wysyła, dopóki go nie włączysz.",
                )
                .to_string(),
            (true, None) => say
                .s(
                    "On. What is new is sent.",
                    "Włączony. Nowe wpisy są wysyłane.",
                )
                .to_string(),
            (true, Some(at)) => format!(
                "{} {}.",
                say.s(
                    "On. The next message comes",
                    "Włączony. Następna wiadomość przyjdzie"
                ),
                say.clock(at)
            ),
        },
    );
    // Its sites.
    let _ = write!(body, "<h2>{}</h2>", say.s("Sites", "Strony"));
    if feeds.is_empty() {
        let _ = write!(
            body,
            "<p class=\"quiet\">{}</p>",
            say.s("None yet.", "Jeszcze żadnej.")
        );
    }
    body.push_str("<ul class=\"sites\">");
    let nothing = Value::Null;
    let sites = feeds[..shown].iter().map(|url| {
        let saved = saved.get(*url).unwrap_or(&nothing);
        site(say, url, saved, posts)
    });
    for site in told_apart(sites.collect()) {
        let name = format!("{} {}", say.s("Remove", "Usuń"), site.name);
        let borrowed = channel.borrowed.contains_key(&site.url);
        let _ = write!(
            body,
            "<li><div><b>{}</b><span class=\"{}\">{}</span></div>{}</li>",
            esc(&site.name),
            site.state.0,
            esc(&site.state.1),
            match borrowed {
                // (It is another channel's.)
                true => String::new(),
                false => format!(
                    "<form method=\"post\" action=\"/c/remove\">{fields}{}<button class=\"remove\" aria-label=\"{}\">{CROSS}</button></form>",
                    hidden("site", &site.url),
                    esc(&name)
                ),
            }
        );
    }
    body.push_str("</ul>");
    body.push_str("<div class=\"pair\">");
    if shown < feeds.len() {
        let _ = write!(
            body,
            "<a class=\"button\" href=\"{}&amp;all=1\">{} ({})</a>",
            esc(&here),
            say.s("Show all", "Pokaż wszystkie"),
            feeds.len()
        );
    }
    let _ = write!(
        body,
        "<a class=\"button\" href=\"/add?{}\">{}</a></div>",
        esc(&query),
        say.s("Add a site", "Dodaj stronę")
    );
    // How it sends.
    let root = &loaded.value;
    let filters = set(channel, root, "Filters");
    let words = |key: &str, none: &str| match plain_words(filters, key) {
        Some(words) if words.is_empty() => none.to_string(),
        Some(words) => words.join(", "),
        None => say
            .s(
                "set in the full settings",
                "ustawione w pełnych ustawieniach",
            )
            .to_string(),
    };
    let once = match set(channel, root, "DigestAt") {
        Value::Null | Value::Bool(false) => {
            say.s("no, at once", "nie, posty idą od razu").to_string()
        }
        Value::String(at) if at.starts_with(|c: char| c.is_ascii_digit()) => {
            format!("{} {at}", say.s("at", "o"))
        }
        list => ui::strings(list).join(", "),
    };
    let quiet = hours(set(channel, root, "QuietHours"));
    let toggles = [
        (
            "Silent",
            say.s("Without a sound", "Bez dźwięku"),
            say.s("Posts come silently", "Post przychodzi po cichu"),
        ),
        (
            "FullText",
            say.s("Whole articles", "Całe artykuły"),
            say.s("Not only how they begin", "Zamiast samego początku tekstu"),
        ),
        (
            "FoldText",
            say.s("Fold long texts", "Zwijaj długie teksty"),
            say.s("“Read more” shows the rest", "Resztę pokaże „Czytaj dalej”"),
        ),
    ];
    let _ = write!(
        body,
        "<h2 id=\"how\">{}</h2><ul class=\"rows options\">",
        say.s("How it sends", "Jak wysyłać")
    );
    for (key, name, what) in toggles {
        let fields = fields.clone() + &hidden("what", key);
        let on = is_on(set(channel, root, key));
        body.push_str(&switch_row("/c/switch", &fields, name, what, on));
    }
    if channel.has_webhook() {
        let now = match plain_ping(set(channel, root, "Ping")) {
            Some((who, words)) => {
                let who = match who.as_str() {
                    "" => say.s("nobody", "nikogo"),
                    "@here" => say.s("everybody who is online", "wszystkich, którzy są online"),
                    "@everyone" => say.s("everybody", "wszystkich"),
                    _ => say.s("one role", "jedną rolę"),
                };
                match words.is_empty() {
                    true => who.to_string(),
                    false => format!("{who}: {}", words.join(", ")),
                }
            }
            None => words("", ""),
        };
        let name = say.s("Who to ping", "Kogo pingować");
        body.push_str(&row(&format!("/c/ping?{query}"), name, &now));
    }
    let off = say.s("off", "wyłączona");
    for (to, name, now) in [
        (
            "quiet",
            say.s("Quiet at night", "Cisza nocna"),
            quiet.unwrap_or_else(|| off.to_string()),
        ),
        (
            "words",
            say.s("Only with these words", "Tylko wpisy ze słowami"),
            words("Include", say.s("everything", "wszystkie wpisy")),
        ),
        (
            "without",
            say.s("Never with these words", "Pomijaj wpisy ze słowami"),
            words("Exclude", say.s("nothing is left out", "nic nie pomija")),
        ),
        (
            "once",
            say.s("One message a day", "Jedna wiadomość dziennie"),
            once,
        ),
        (
            "often",
            say.s("How often to look", "Jak często sprawdzać"),
            every(say, channel.time_checker),
        ),
    ] {
        body.push_str(&row(&format!("/c/{to}?{query}"), name, &now));
    }
    body.push_str(&row(
        &format!("/hello?{query}"),
        say.s("Where it sends", "Gdzie wysyłać"),
        &target(say, channel, hook.as_deref()),
    ));
    body.push_str("</ul><div class=\"pair\">");
    if is_developer(req.headers) {
        let _ = write!(
            body,
            "<a class=\"button\" href=\"/channels/edit?{}\">{}</a>",
            esc(&query),
            say.s("Full settings", "Pełne ustawienia")
        );
    }
    let _ = write!(
        body,
        "<a class=\"button stop\" href=\"/c/delete?{}\">{}</a></div>",
        esc(&query),
        say.s("Delete channel", "Usuń kanał")
    );
    body
}

fn every(say: Say, minutes: u64) -> String {
    match minutes {
        1 => say.s("every minute", "co minutę").to_string(),
        60 => say.s("every hour", "co godzinę").to_string(),
        m if m > 60 && m.is_multiple_of(60) => {
            let hours = say.count(
                usize::try_from(m / 60).unwrap_or(0),
                ["hour", "hours"],
                ["godzinę", "godziny", "godzin"],
            );
            format!("{} {hours}", say.s("every", "co"))
        }
        m => {
            let minutes = say.count(
                usize::try_from(m).unwrap_or(0),
                ["minute", "minutes"],
                ["minutę", "minuty", "minut"],
            );
            format!("{} {minutes}", say.s("every", "co"))
        }
    }
}

/// The page of the channel a form or an address names.
fn channel_of(req: &Req) -> String {
    let from = |key: &str| match req.f(key) {
        "" => req.q(key).to_string(),
        value => value.to_string(),
    };
    format!("/c?{}", query_of(&from("group"), &from("key")))
}

fn channel_on(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let on = req.f("to") == "1";
    let to = i18n::safe_back(req.f("back"));
    let loaded = Loaded::of(server);
    let off_by_default = default_of(&loaded.value, "Enabled") == &json!(false);
    let done = match on {
        true => say.s("Turned on.", "Włączony."),
        false => say.s(
            "Turned off. Nothing is sent now.",
            "Wyłączony. Nic już nie wysyła.",
        ),
    };
    change(server, req, to, done, false, |channel| {
        // On is what a channel without the key is, unless its defaults say no.
        match on && !off_by_default {
            true => _ = channel.shift_remove("Enabled"),
            false => _ = channel.insert("Enabled".into(), json!(on)),
        }
    })
}

fn channel_switch(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let to = channel_of(req) + "#how";
    let what = req.f("what");
    if !["Silent", "FullText", "FoldText"].contains(&what) {
        return redirect(&to, "", true);
    }
    let on = req.f("to") == "1";
    change(
        server,
        req,
        &to,
        say.s("Saved.", "Zapisane."),
        false,
        |channel| {
            channel.insert(what.to_string(), json!(on));
        },
    )
}

/// Takes a site out of a channel, wherever it stands there.
fn without_site(channel: &mut Map<String, Value>, url: &str) -> bool {
    let mut found = false;
    for key in ui::FEED_KEYS {
        match channel.get_mut(key) {
            Some(Value::Array(list)) => {
                let before = list.len();
                list.retain(|site| site.as_str().map(str::trim) != Some(url));
                found |= list.len() < before;
            }
            Some(Value::String(one)) if one.trim() == url => {
                channel.insert(key.to_string(), json!([]));
                found = true;
            }
            _ => {}
        }
    }
    found
}

/// Adds sites to a channel; those it has already are left out. How many are new.
fn with_sites(channel: &mut Map<String, Value>, urls: &[String]) -> usize {
    let has = ui::feed_list(channel);
    let new: Vec<&String> = urls.iter().filter(|url| !has.contains(url)).collect();
    let key = ui::FEED_KEYS
        .into_iter()
        .find(|key| channel.contains_key(*key));
    let key = key.unwrap_or("RSS");
    let mut list = match channel.get(key) {
        Some(Value::Array(list)) => list.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(one) => vec![one.clone()],
    };
    list.extend(new.iter().map(|url| json!(url)));
    channel.insert(key.to_string(), Value::Array(list));
    new.len()
}

fn site_remove(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let url = req.f("site").trim();
    let (to, done) = (channel_of(req), removed(say, url));
    change(server, req, &to, &done, true, |channel| {
        without_site(channel, url);
    })
}

fn channel_delete(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let post = *req.method == Method::POST;
    let from = |key: &str| if post { req.f(key) } else { req.q(key) }.to_string();
    let Some(place) = loaded.asked(&from("group"), &from("key")) else {
        return gone(say);
    };
    if !post {
        let sites = place.channel.map_or(0, |channel| channel.feeds.len());
        let title = say.s("Delete this channel?", "Usunąć ten kanał?");
        let body = format!(
            "{}<h1>{title}</h1><p>{} <b>{}</b> {} {}.</p><div class=\"pair\"><form method=\"post\" action=\"/c/delete\">{}<button class=\"button stop\">{}</button></form><a class=\"button\" href=\"{}\">{}</a></div>",
            back(&channel_of(req), &place.name),
            say.s("The channel", "Kanał"),
            esc(&place.name),
            say.s(
                "stops sending what is new on",
                "przestanie wysyłać nowości, śledzi"
            ),
            esc(&say.sites(sites)),
            place.fields(&loaded.rev()),
            say.s("Delete", "Usuń"),
            esc(&channel_of(req)),
            say.s("Keep it", "Zostaw"),
        );
        return next_to_channels(server, req, &loaded, Some(&place), title, &body);
    }
    if req.f("rev") != loaded.rev() {
        return changed_meanwhile("/channels", say);
    }
    let mut next = loaded.value.clone();
    if let Err(message) = ui::remove(&mut next, &place.group, &place.key) {
        return redirect("/channels", &message, true);
    }
    let done = format!("{} {}.", say.s("Deleted:", "Usunięty kanał:"), place.name);
    save(server, &loaded, &next, "/channels", &done)
}

// --------------------------------------------------------- one question ---

/// A page about a channel: on a wide screen the others stay in sight.
fn next_to_channels(
    server: &Server,
    req: &Req,
    loaded: &Loaded,
    place: Option<&Place>,
    title: &str,
    body: &str,
) -> Response {
    let place = place.filter(|_| !is_phone(req));
    let body = place.map_or_else(
        || body.to_string(),
        |place| {
            let posts = last_posts(server);
            let list = channel_list(Say::of(req), loaded, &posts, Some(place));
            beside(&list, body)
        },
    );
    page(req, StatusCode::OK, title, &body)
}

/// The head of a page that asks one thing about a channel, or about all when
/// no channel is named.
struct Question<'a> {
    say: Say,
    loaded: &'a Loaded<'a>,
    place: Option<Place<'a>>,
}

impl<'a> Question<'a> {
    fn of(req: &Req, loaded: &'a Loaded<'a>) -> Option<Self> {
        let say = Say::of(req);
        let place = match req.path.starts_with("/c/") {
            true => Some(loaded.asked(req.q("group"), req.q("key"))?),
            false => None,
        };
        Some(Self { say, loaded, place })
    }

    fn back(&self) -> String {
        match &self.place {
            Some(place) => back(&format!("/c?{}", place.query()), &place.name),
            None => back("/settings", self.say.s("Settings", "Ustawienia")),
        }
    }

    /// The page, on a wide screen next to the channels.
    fn page(&self, server: &Server, req: &Req, title: &str, body: &str) -> Response {
        next_to_channels(server, req, self.loaded, self.place.as_ref(), title, body)
    }

    fn fields(&self) -> String {
        let rev = self.loaded.rev();
        self.place
            .as_ref()
            .map_or_else(|| hidden("rev", &rev), |place| place.fields(&rev))
    }

    fn now(&self, key: &str) -> &Value {
        let channel = self.place.as_ref().and_then(|place| place.channel);
        match channel {
            Some(channel) => set(channel, &self.loaded.value, key),
            None => default_of(&self.loaded.value, key),
        }
    }

    /// A button below the form that turns it off.
    fn off(&self, path: &str, text: &str) -> String {
        format!(
            "<form method=\"post\" action=\"{path}\">{}{}<p><br><button class=\"button\">{}</button></p></form>",
            self.fields(),
            hidden("off", "1"),
            esc(text)
        )
    }
}

/// Writes what a page of [`Question`] asked, to the channel or to the
/// defaults of all.
fn answer(
    server: &Server,
    req: &Req,
    done: &str,
    how: impl FnOnce(&mut Map<String, Value>),
) -> Response {
    if req.path.starts_with("/c/") {
        return change(server, req, &(channel_of(req) + "#how"), done, false, how);
    }
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    if loaded.broken {
        return changed_meanwhile("/settings", say);
    }
    let mut next = loaded.value.clone();
    let name = match next.get("DefaultChannel") {
        Some(Value::Object(_)) if next.get("ChannelDefaults").is_none() => "DefaultChannel",
        _ => "ChannelDefaults",
    };
    let Some(root) = next.as_object_mut() else {
        return changed_meanwhile("/settings", say);
    };
    let defaults = root.entry(name).or_insert_with(|| json!({}));
    if !defaults.is_object() {
        *defaults = json!({});
    }
    if let Some(defaults) = defaults.as_object_mut() {
        how(defaults);
    }
    save(server, &loaded, &next, "/settings", done)
}

fn time_of_day(said: &str) -> Option<String> {
    let time = said.trim().get(..5)?;
    chrono::NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    Some(time.to_string())
}

fn quiet_hours(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    if *req.method == Method::POST {
        let off = req.f("off") == "1";
        let times = time_of_day(req.f("from")).zip(time_of_day(req.f("to")));
        let to = match req.path.starts_with("/c/") {
            true => channel_of(req),
            false => "/settings".to_string(),
        };
        let done = match (&times, off) {
            (_, true) => say
                .s("Quiet at night is off.", "Cisza nocna wyłączona.")
                .to_string(),
            (Some((from, until)), _) => {
                let hours = hours(&json!({ "From": from, "To": until })).unwrap_or_default();
                format!("{} {hours}.", say.s("Quiet at night:", "Cisza nocna:"))
            }
            _ => {
                let text = say.s("Give both times.", "Podaj obie godziny.");
                return redirect(&to, text, true);
            }
        };
        return answer(server, req, &done, |channel| {
            let Some((from, until)) = times.filter(|_| !off) else {
                // (`false`: none, also where the defaults have some.)
                channel.insert("QuietHours".into(), json!(false));
                return;
            };
            let mut quiet = match channel.get("QuietHours") {
                Some(Value::Object(quiet)) => quiet.clone(),
                // What comes in at night is kept for the morning.
                _ => Map::from_iter([("Collect".to_string(), json!(true))]),
            };
            quiet.insert("From".into(), json!(from));
            quiet.insert("To".into(), json!(until));
            channel.insert("QuietHours".into(), Value::Object(quiet));
        });
    }
    let loaded = Loaded::of(server);
    let Some(ask) = Question::of(req, &loaded) else {
        return gone(say);
    };
    let now = ask.now("QuietHours");
    let time = |key: &str, other: &str| {
        let time = js::trimmed_str(js::get(now, key)).unwrap_or(other);
        format!("{time:0>5}")
    };
    let title = say.s("Quiet at night", "Cisza nocna");
    let mut body = format!(
        "{}<h1>{title}</h1><p>{}</p><form class=\"ask\" method=\"post\" action=\"{}\">{}<div class=\"two\">\
         <label>{}<input type=\"time\" name=\"from\" value=\"{}\" required></label>\
         <label>{}<input type=\"time\" name=\"to\" value=\"{}\" required></label></div>\
         <button class=\"button main\">{}</button></form>",
        ask.back(),
        say.s(
            "Nothing arrives in these hours. What comes in at night you get in the morning.",
            "W tych godzinach nic nie przyjdzie. To, co pojawi się w nocy, dostaniesz rano.",
        ),
        esc(req.path),
        ask.fields(),
        say.s("From", "Od"),
        esc(&time("From", "23:00")),
        say.s("Until", "Do"),
        esc(&time("To", "07:00")),
        say.s("Save", "Zapisz"),
    );
    if is_on(now) {
        let text = say.s("Turn quiet hours off", "Wyłącz ciszę nocną");
        body.push_str(&ask.off(req.path, text));
    }
    ask.page(server, req, title, &body)
}

fn words(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let key = if req.path == "/c/words" {
        "Include"
    } else {
        "Exclude"
    };
    if *req.method == Method::POST {
        let words = req.f("words").split([',', '\n']).map(str::trim);
        let words: Vec<String> = words
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        return answer(server, req, say.s("Saved.", "Zapisane."), |channel| {
            let mut filters = match channel.get("Filters") {
                Some(Value::Object(filters)) => filters.clone(),
                _ => Map::new(),
            };
            match words.is_empty() {
                true => _ = filters.shift_remove(key),
                false => _ = filters.insert(key.into(), json!(words)),
            }
            match filters.is_empty() {
                true => _ = channel.shift_remove("Filters"),
                false => _ = channel.insert("Filters".into(), Value::Object(filters)),
            }
        });
    }
    let loaded = Loaded::of(server);
    let Some(ask) = Question::of(req, &loaded) else {
        return gone(say);
    };
    let (title, what) = match key {
        "Include" => (
            say.s("Only with these words", "Tylko wpisy ze słowami"),
            say.s(
                "Only entries with at least one of these words are sent. An empty field sends everything.",
                "Zostaną wysłane tylko wpisy, w których jest choć jedno z tych słów. Puste pole wysyła wszystko.",
            ),
        ),
        _ => (
            say.s("Never with these words", "Pomijaj wpisy ze słowami"),
            say.s(
                "An entry with one of these words is not sent.",
                "Wpis z choć jednym z tych słów nie zostanie wysłany.",
            ),
        ),
    };
    let body = match plain_words(ask.now("Filters"), key) {
        Some(words) => format!(
            "{}<h1>{title}</h1><p>{what}</p><form class=\"ask\" method=\"post\" action=\"{}\">{}\
             <label>{}<input name=\"words\" value=\"{}\" placeholder=\"GTA 6, Steam Deck\" autocomplete=\"off\"></label>\
             <button class=\"button main\">{}</button></form>",
            ask.back(),
            esc(req.path),
            ask.fields(),
            say.s("Words, with commas between them", "Słowa, po przecinku"),
            esc(&words.join(", ")),
            say.s("Save", "Zapisz"),
        ),
        None => format!(
            "{}<h1>{title}</h1><p>{}</p><p><a class=\"button\" href=\"/channels/edit?{}\">{}</a></p>",
            ask.back(),
            say.s(
                "This channel has rules that are more than words. They are changed in its full settings.",
                "Ten kanał ma reguły bardziej złożone niż słowa. Zmienisz je w pełnych ustawieniach.",
            ),
            esc(&ask.place.as_ref().map_or_else(String::new, Place::query)),
            say.s("Full settings", "Pełne ustawienia"),
        ),
    };
    ask.page(server, req, title, &body)
}

fn who_to_ping(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let mut wrong = "";
    if *req.method == Method::POST {
        let words: Vec<&str> = req
            .f("words")
            .split([',', '\n'])
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .collect();
        let ping = match req.f("who") {
            "here" => Some(match words.is_empty() {
                true => json!("@here"),
                false => json!({ "Here": true, "Include": words }),
            }),
            "everyone" => Some(match words.is_empty() {
                true => json!("@everyone"),
                false => json!({ "Everyone": true, "Include": words }),
            }),
            "role" => role_id(req.f("role")).map(|role| match words.is_empty() {
                true => json!(role),
                false => json!({ "Roles": [role], "Include": words }),
            }),
            _ => Some(Value::Null),
        };
        match ping {
            Some(ping) => {
                // (`false`: nobody, also where the defaults name somebody.)
                let all = !default_of(&loaded.value, "Ping").is_null();
                return answer(server, req, say.s("Saved.", "Zapisane."), |channel| match (
                    ping.is_null(),
                    all,
                ) {
                    (true, false) => _ = channel.shift_remove("Ping"),
                    (true, true) => _ = channel.insert("Ping".into(), json!(false)),
                    (false, _) => _ = channel.insert("Ping".into(), ping),
                });
            }
            None => {
                wrong = say.s(
                    "This is not the ID of a role. It has 17 to 20 digits.",
                    "To nie jest ID roli. Ma ono od 17 do 20 cyfr.",
                );
            }
        }
    }
    let from = |key: &str| match req.f(key) {
        "" => req.q(key),
        value => value,
    };
    let Some(place) = loaded.asked(from("group"), from("key")) else {
        return gone(say);
    };
    let ask = Question {
        say,
        loaded: &loaded,
        place: Some(place),
    };
    let title = say.s("Who to ping", "Kogo pingować");
    let Some((now, words)) = plain_ping(ask.now("Ping")) else {
        let body = format!(
            "{}<h1>{title}</h1><p>{}</p><p><a class=\"button\" href=\"/channels/edit?{}\">{}</a></p>",
            ask.back(),
            say.s(
                "This channel has rules that are more than one ping. They are changed in its full settings.",
                "Ten kanał ma bardziej złożone reguły pingów. Zmienisz je w pełnych ustawieniach.",
            ),
            esc(&ask.place.as_ref().map_or_else(String::new, Place::query)),
            say.s("Full settings", "Pełne ustawienia"),
        );
        return ask.page(server, req, title, &body);
    };
    let role = now.bytes().all(|b| b.is_ascii_digit()) && !now.is_empty();
    // What was sent, when something was wrong with it; else what is set.
    let (who, role, words) = match wrong.is_empty() {
        true => match (now.as_str(), role) {
            (id, true) => ("role", id, words.join(", ")),
            ("", _) => ("none", "", String::new()),
            (all, _) => (all.trim_start_matches('@'), "", words.join(", ")),
        },
        false => (req.f("who"), req.f("role"), req.f("words").to_string()),
    };
    let mut choice = String::new();
    for (value, name) in [
        ("none", say.s("Nobody", "Nikogo")),
        (
            "here",
            say.s("Everybody who is online", "Wszystkich, którzy są online"),
        ),
        (
            "everyone",
            say.s("Everybody on the server", "Wszystkich na serwerze"),
        ),
        ("role", say.s("One role", "Jedną rolę")),
    ] {
        let _ = write!(
            choice,
            "<label class=\"choice\"><input type=\"radio\" name=\"who\" value=\"{value}\"{}>{name}</label>",
            if value == who { " checked" } else { "" },
        );
    }
    let silent = match is_on(ask.now("Silent")) {
        true => format!(
            "<p class=\"quiet\">{}</p>",
            say.s(
                "The posts of this channel come without a sound, so a ping only shows the red number.",
                "Posty tego kanału przychodzą bez dźwięku, więc ping pokaże tylko czerwoną liczbę.",
            )
        ),
        false => String::new(),
    };
    let body = format!(
        "{}<h1>{title}</h1>{}{silent}<form class=\"ask\" method=\"post\" action=\"/c/ping\">{}\
         <fieldset><legend>{}</legend>{choice}</fieldset>\
         <label class=\"role\">{}<input name=\"role\" value=\"{}\" inputmode=\"numeric\" placeholder=\"123456789012345678\" autocomplete=\"off\"><small>{}</small></label>\
         <label class=\"words\">{}<input name=\"words\" value=\"{}\" placeholder=\"Epic, Steam\" autocomplete=\"off\"><small>{}</small></label>\
         <button class=\"button main\">{}</button></form>",
        ask.back(),
        match wrong {
            "" => String::new(),
            wrong => format!("<p class=\"said wrong\">{wrong}</p>"),
        },
        ask.fields(),
        say.s(
            "Who should Discord notify of a new post in this channel?",
            "Kogo Discord ma powiadomić o nowym poście z tego kanału?",
        ),
        say.s("The ID of the role", "ID roli"),
        esc(role),
        say.s(
            "On Discord: Server Settings, Roles, the three dots next to the role, Copy Role ID. Not there? Turn on Developer Mode in Discord's settings, below Advanced.",
            "Na Discordzie: Ustawienia serwera, Role, trzy kropki przy roli, Kopiuj ID roli. Nie ma tego? Włącz tryb dewelopera w ustawieniach Discorda, w Zaawansowanych.",
        ),
        say.s("Only for posts with one of these words", "Tylko przy postach z jednym z tych słów"),
        esc(&words),
        say.s("Left empty: for every post.", "Puste pole: przy każdym poście."),
        say.s("Save", "Zapisz"),
    );
    ask.page(server, req, title, &body)
}

fn once_a_day(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    if *req.method == Method::POST {
        let time = time_of_day(req.f("at")).filter(|_| req.f("off") != "1");
        let done = match &time {
            Some(at) => format!(
                "{} {at}.",
                say.s("One message a day at", "Jedna wiadomość dziennie o")
            ),
            None => say
                .s("Posts come at once again.", "Posty znów idą od razu.")
                .to_string(),
        };
        return answer(server, req, &done, |channel| {
            // (`false`: at once, also where the defaults have a time.)
            channel.insert("DigestAt".into(), time.map_or(json!(false), |at| json!(at)));
        });
    }
    let loaded = Loaded::of(server);
    let Some(ask) = Question::of(req, &loaded) else {
        return gone(say);
    };
    let now = ask.now("DigestAt");
    let title = say.s("One message a day", "Jedna wiadomość dziennie");
    let at = now
        .as_str()
        .and_then(time_of_day)
        .unwrap_or_else(|| "18:00".into());
    let mut body = format!(
        "{}<h1>{title}</h1><p>{}</p><form class=\"ask\" method=\"post\" action=\"/c/once\">{}\
         <label>{}<input type=\"time\" name=\"at\" value=\"{}\" required></label><button class=\"button main\">{}</button></form>",
        ask.back(),
        say.s(
            "Instead of many posts you get one list of everything new.",
            "Zamiast wielu postów dostaniesz jedną listę ze wszystkim, co nowe.",
        ),
        ask.fields(),
        say.s("At what time", "O której"),
        esc(&at),
        say.s("Save", "Zapisz"),
    );
    if is_on(now) {
        let text = say.s("Send posts at once", "Wysyłaj posty od razu");
        body.push_str(&ask.off("/c/once", text));
    }
    ask.page(server, req, title, &body)
}

fn how_often(server: &Server, req: &Req) -> Response {
    const TIMES: [u64; 5] = [5, 15, 30, 60, 180];
    let say = Say::of(req);
    if *req.method == Method::POST {
        let minutes = req.f("minutes").parse().ok();
        let Some(minutes) = minutes.filter(|minutes| TIMES.contains(minutes)) else {
            return redirect(&channel_of(req), "", true);
        };
        let done = format!("{} {}.", say.s("I look", "Sprawdzam"), every(say, minutes));
        return answer(server, req, &done, |channel| {
            channel.insert("TimeChecker".into(), json!(minutes));
        });
    }
    let loaded = Loaded::of(server);
    let Some(ask) = Question::of(req, &loaded) else {
        return gone(say);
    };
    let now = ask.place.as_ref().and_then(|place| place.channel);
    let now = now.map_or(0, |channel| channel.time_checker);
    let title = say.s("How often to look", "Jak często sprawdzać");
    let mut body = format!(
        "{}<h1>{title}</h1><p>{}</p><ul class=\"rows\">",
        ask.back(),
        say.s(
            "More often is sooner on Discord, but some sites do not like to be asked all the time.",
            "Częściej znaczy szybciej na Discordzie, ale niektóre strony nie lubią pytań co chwilę.",
        )
    );
    for minutes in TIMES {
        let _ = write!(
            body,
            "<li><form class=\"whole\" method=\"post\" action=\"/c/often\">{}{}<button class=\"row\"><b>{}</b>{}</button></form></li>",
            ask.fields(),
            hidden("minutes", &minutes.to_string()),
            esc(&capital(&every(say, minutes))),
            match minutes == now {
                true => format!("<span>{}</span>", say.s("as it is now", "tak jest teraz")),
                false => String::new(),
            }
        );
    }
    body.push_str("</ul>");
    if !TIMES.contains(&now) {
        let _ = write!(
            body,
            "<p class=\"quiet\">{} {}.</p>",
            say.s("Now it is", "Teraz"),
            esc(&every(say, now))
        );
    }
    ask.page(server, req, title, &body)
}

// ------------------------------------------------------------------ posts --

/// So many posts of the page; more come with a search.
const POSTS_SHOWN: usize = 100;

fn posts(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let labels = ui::channel_labels(server, &loaded.value);
    let query = req.q("q").trim().to_string();
    let only = req.q("channel").trim().to_string();
    let words = query.to_lowercase();
    let words: Vec<&str> = words.split_whitespace().collect();
    let all = last_posts(server);
    let fits = |post: &&Listed| {
        let from = labels.get(&post.channel).map_or("", String::as_str);
        let said = format!("{} {from}", post.title()).to_lowercase();
        (only.is_empty() || only == from) && words.iter().all(|word| said.contains(word))
    };
    let title = say.s("Posts", "Posty");
    let mut body = format!(
        "<h1 class=\"narrow\">{title}</h1><form class=\"ask\" method=\"get\" action=\"/posts\">{}<label>{}<input type=\"search\" name=\"q\" value=\"{}\" autocomplete=\"off\" enterkeyhint=\"search\"></label></form>",
        match only.is_empty() {
            true => String::new(),
            false => hidden("channel", &only),
        },
        say.s("Search", "Szukaj"),
        esc(&query)
    );
    if !only.is_empty() {
        let _ = write!(
            body,
            "<p class=\"quiet narrow\"><br>{} {}. <a href=\"/posts\">{}</a></p>",
            say.s("Channel", "Kanał"),
            esc(&only),
            say.s("Show all posts", "Pokaż wszystkie posty")
        );
    }
    let mut day = None;
    let mut shown = 0;
    let today = chrono::Local::now().date_naive();
    for post in all.iter().filter(fits).take(POSTS_SHOWN) {
        let Some(at) = local(post.sent_at) else {
            continue;
        };
        if day != Some(at.date_naive()) {
            if day.is_some() {
                body.push_str("</ul>");
            }
            day = Some(at.date_naive());
            let name = match (today - at.date_naive()).num_days() {
                0 => say.s("Today", "Dziś").to_string(),
                1 => say.s("Yesterday", "Wczoraj").to_string(),
                _ => at.format(say.s("%-d %B", "%-d.%m")).to_string(),
            };
            let name = esc(&name);
            let _ = write!(body, "<h2>{name}</h2><ul class=\"rows posts table\">");
        }
        body.push_str(&post_row(
            say,
            post,
            &labels,
            &at.format("%H:%M").to_string(),
        ));
        shown += 1;
    }
    if day.is_some() {
        body.push_str("</ul>");
    }
    if shown == 0 {
        let _ = write!(
            body,
            "<p class=\"quiet\"><br>{}</p>",
            match query.is_empty() && only.is_empty() {
                true => say.s("Nothing sent yet.", "Jeszcze nic nie zostało wysłane."),
                false => say.s("There was no such post.", "Nie było takiego posta."),
            }
        );
    }
    if is_phone(req) {
        return page(req, StatusCode::OK, title, &body);
    }
    // On a wide screen: whose posts?
    let mut list = format!("<h1>{title}</h1><ul class=\"rows\">");
    let everybody = say.s("All channels", "Wszystkie kanały").to_string();
    let names = loaded.places().into_iter().map(|place| place.name);
    let names = names.map(|name| (name.clone(), name));
    for (name, value) in std::iter::once((everybody, String::new())).chain(names) {
        let mut to = String::from("/posts");
        for (key, value) in [("channel", &value), ("q", &query)] {
            if !value.is_empty() {
                let and = if to.contains('?') { '&' } else { '?' };
                let _ = write!(to, "{and}{key}={}", enc(value));
            }
        }
        let _ = write!(
            list,
            "<li><a class=\"row\" href=\"{}\"{}><b>{}</b></a></li>",
            esc(&to),
            if value == only {
                " aria-current=\"true\""
            } else {
                ""
            },
            esc(&name)
        );
    }
    list.push_str("</ul>");
    let body = format!(
        "<div class=\"beside by-channel\"><div class=\"list wide\">{list}</div><div>{body}</div></div>"
    );
    page(req, StatusCode::OK, title, &body)
}

// --------------------------------------------------------------- settings --

/// So many hours before its end a free game is posted once more, when the
/// switch of the page turns it on.
const REMINDER_HOURS: u64 = 3;

fn settings(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let root = &loaded.value;
    let settings = js::get(root, "Settings");
    let rev = hidden("rev", &loaded.rev());
    let field = |what: &str| rev.clone() + &hidden("what", what);
    let title = say.s("Settings", "Ustawienia");
    let mut body = format!(
        "<h2>{}</h2><ul class=\"rows\">",
        say.s("All channels", "Wszystkie kanały")
    );
    for (what, name, text, on) in [
        (
            "Silent",
            say.s("Without a sound", "Bez dźwięku"),
            say.s("Posts come silently", "Posty przychodzą po cichu"),
            is_on(default_of(root, "Silent")),
        ),
        (
            "FullText",
            say.s("Whole articles", "Całe artykuły"),
            say.s("Not only how they begin", "Zamiast samego początku tekstu"),
            is_on(default_of(root, "FullText")),
        ),
        (
            "FoldText",
            say.s("Fold long texts", "Zwijaj długie teksty"),
            say.s("“Read more” shows the rest", "Resztę pokaże „Czytaj dalej”"),
            is_on(default_of(root, "FoldText")),
        ),
        (
            "GiveawayEnds",
            say.s("Remind of a free game", "Przypomnij o darmowej grze"),
            say.s("Three hours before it ends", "Trzy godziny przed końcem"),
            js::get(settings, "GiveawayEnds")
                .as_f64()
                .is_some_and(|hours| hours > 0.0),
        ),
    ] {
        body.push_str(&switch_row(
            "/settings/switch",
            &field(what),
            name,
            text,
            on,
        ));
    }
    let off = say.s("off", "wyłączona").to_string();
    body.push_str(&row(
        "/settings/quiet",
        say.s("Quiet at night", "Cisza nocna"),
        &hours(default_of(root, "QuietHours")).unwrap_or(off),
    ));
    let polish = js::get(settings, "Language")
        .as_str()
        .is_some_and(|code| code.starts_with("pl"));
    let _ = write!(
        body,
        "<li><form class=\"whole\" method=\"post\" action=\"/settings/language\">{rev}{}<button class=\"row\"><b>{}</b><span>{}</span></button></form></li></ul>",
        hidden("to", if polish { "en" } else { "pl" }),
        say.s("Language of the posts", "Język postów"),
        match polish {
            true => say.s("Polish, change to English", "polski, zmień na angielski"),
            false => say.s("English, change to Polish", "angielski, zmień na polski"),
        },
    );
    let other = say.s("pl", "en");
    let mut panel = format!(
        "<h2>{}</h2><ul class=\"rows\">{}{}{}</ul>",
        say.s("This panel", "Ten panel"),
        row(
            "/settings/update",
            say.s("Update", "Aktualizacja"),
            &update_page::line(server, say, root)
        ),
        row(
            &format!("/lang?to={other}&back=/settings"),
            say.s("Language", "Język"),
            say.s("English, change to Polish", "polski, zmień na angielski")
        ),
        switch_row(
            "/settings/switch",
            &field("developer"),
            say.s("Developer mode", "Tryb developera"),
            say.s(
                "Shows logs, diagnostics and all settings",
                "Pokazuje logi, diagnostykę i wszystkie ustawienia"
            ),
            is_developer(req.headers)
        )
    );
    if req.auth_required {
        let _ = write!(
            panel,
            "<form method=\"post\" action=\"/logout\"><p><button class=\"button\">{}</button></p></form>",
            say.s("Log out", "Wyloguj")
        );
    }
    let body = format!("<h1>{title}</h1>{}", halves(&body, &panel));
    page(req, StatusCode::OK, title, &body)
}

fn settings_switch(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let on = req.f("to") == "1";
    let saved = say.s("Saved.", "Zapisane.");
    match req.f("what") {
        "developer" => {
            let cookie = format!(
                "{DEVELOPER}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
                u8::from(on),
                if on { 31_536_000 } else { 0 }
            );
            let done = match on {
                true => say.s(
                    "Developer is in the menu now.",
                    "Developer jest teraz w menu.",
                ),
                false => say.s("Developer is hidden.", "Developer jest ukryty."),
            };
            redirect_with_cookie(&format!("/settings?ok={}", enc(done)), &cookie)
        }
        what @ ("Silent" | "FullText" | "FoldText") => {
            answer(server, req, saved, |defaults| match on {
                true => _ = defaults.insert(what.to_string(), json!(true)),
                false => _ = defaults.shift_remove(what),
            })
        }
        "GiveawayEnds" => with_settings(server, req, saved, |settings| match on {
            true => _ = settings.insert("GiveawayEnds".into(), json!(REMINDER_HOURS)),
            false => _ = settings.shift_remove("GiveawayEnds"),
        }),
        _ => redirect("/settings", "", true),
    }
}

fn posts_language(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let polish = req.f("to") == "pl";
    let done = match polish {
        true => say.s("Posts are in Polish now.", "Posty będą po polsku."),
        false => say.s("Posts are in English now.", "Posty będą po angielsku."),
    };
    with_settings(server, req, done, |settings| match polish {
        true => _ = settings.insert("Language".into(), json!("pl")),
        false => _ = settings.shift_remove("Language"),
    })
}

/// Changes `Settings` of config.json.
fn with_settings(
    server: &Server,
    req: &Req,
    done: &str,
    how: impl FnOnce(&mut Map<String, Value>),
) -> Response {
    with_settings_at(server, req, done, "/settings", how)
}

/// As [`with_settings`], and goes on at `to`.
fn with_settings_at(
    server: &Server,
    req: &Req,
    done: &str,
    to: &str,
    how: impl FnOnce(&mut Map<String, Value>),
) -> Response {
    let loaded = Loaded::of(server);
    let mut next = loaded.value.clone();
    let settings = next
        .as_object_mut()
        .filter(|_| !loaded.broken)
        .map(|root| root.entry("Settings").or_insert_with(|| json!({})));
    let Some(settings) = settings.and_then(Value::as_object_mut) else {
        return changed_meanwhile(to, Say::of(req));
    };
    how(settings);
    save(server, &loaded, &next, to, done)
}

// -------------------------------------------------------------- developer --

fn developer(req: &Req) -> Response {
    let say = Say::of(req);
    let mut body = format!(
        "<div class=\"one\"><h1>Developer</h1><p class=\"quiet\">{}</p><ul class=\"rows options\">",
        say.s(
            "For those who like to know more. Nothing here is needed from day to day.",
            "Dla tych, którzy lubią wiedzieć więcej. Na co dzień nic stąd nie jest potrzebne.",
        )
    );
    for (to, name, what) in [
        (
            "/dev/overview",
            say.s("Overview", "Przegląd"),
            say.s("counters, times and charts", "liczniki, czasy i wykresy"),
        ),
        (
            "/activity",
            say.s("Activity", "Aktywność"),
            say.s(
                "every check and every post",
                "każde sprawdzenie i każdy post",
            ),
        ),
        (
            "/logs",
            say.s("Logs", "Logi"),
            say.s("what the program says", "co mówi program"),
        ),
        (
            "/diagnostics",
            say.s("Diagnostics", "Diagnostyka"),
            say.s("delays, memory, files", "opóźnienia, pamięć, pliki"),
        ),
        (
            "/dev/channels",
            say.s("Full settings of channels", "Pełne ustawienia kanałów"),
            say.s(
                "a table, the whole form and OPML",
                "tabela, cały formularz i OPML",
            ),
        ),
        (
            "/dev/posts",
            say.s("Rebuild posts", "Przebudowa postów"),
            say.s(
                "give a sent post the look of today",
                "wysłany post w dzisiejszym wyglądzie",
            ),
        ),
        (
            "/dev/settings",
            say.s("Full settings", "Pełne ustawienia"),
            say.s(
                "every switch, network, secrets",
                "każdy przełącznik, sieć, sekrety",
            ),
        ),
        (
            "/advanced",
            say.s("Files", "Pliki"),
            say.s("config.json and .env", "config.json i .env"),
        ),
    ] {
        body.push_str(&row(to, name, what));
    }
    body.push_str("</ul></div>");
    page(req, StatusCode::OK, "Developer", &body)
}

// -------------------------------------------------------------- add a site --

/// What somebody writes for an address: "gry-online.pl", "@name" of YouTube,
/// " https://… ".
fn address(said: &str) -> Option<String> {
    let said = said.trim().trim_matches(['<', '>', '"', '\'']);
    let calendar = crate::calendar::over_https(said);
    let said = calendar.as_deref().unwrap_or(said);
    let own = ["xfeeder://", "steampics://", "rsshub://"];
    if own.iter().any(|scheme| said.starts_with(scheme)) {
        return Some(said.to_string());
    }
    if let Some(name) = said.strip_prefix('@') {
        let fine = !name.is_empty() && !name.contains(char::is_whitespace);
        return fine.then(|| format!("https://www.youtube.com/@{name}"));
    }
    let full = match said.contains("://") {
        true => said.to_string(),
        false => format!("https://{said}"),
    };
    let url = url::Url::parse(&full).ok()?;
    let fine = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| host.contains('.'))
        && !said.contains(char::is_whitespace);
    fine.then_some(full)
}

/// The box that an address goes into.
fn address_field(say: Say, value: &str) -> String {
    format!(
        "<input name=\"site\" value=\"{}\" placeholder=\"{}\" autocomplete=\"off\" autocapitalize=\"none\" spellcheck=\"false\" inputmode=\"url\" required>",
        esc(value),
        say.s("e.g. pcgamer.com", "np. gry-online.pl"),
    )
}

/// `wrong`: what was not right with the last one.
fn add(server: &Server, req: &Req, wrong: &str) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    if loaded.broken {
        return broken(req);
    }
    if loaded.places().is_empty() {
        return hello(server, req, "");
    }
    let from = |key: &str| match req.f(key) {
        "" => req.q(key),
        value => value,
    };
    let place = loaded.asked(from("group"), from("key"));
    let title = say.s("What do you want to follow?", "Co chcesz śledzić?");
    let to = place.as_ref().map_or_else(String::new, |place| {
        hidden("group", &place.group) + &hidden("key", &place.key)
    });
    let ask = format!(
        "{}<h1>{title}</h1>{}<form class=\"ask\" method=\"post\" action=\"/add\">{to}<label>{}{}\
         <small>{}</small></label><button class=\"button main\">{}</button></form>",
        match &place {
            Some(place) => back(&format!("/c?{}", place.query()), &place.name),
            None => back("/", "Start"),
        },
        match wrong {
            "" => String::new(),
            wrong => format!("<p class=\"said wrong\">{}</p>", esc(wrong)),
        },
        say.s("The address of a site, a game or a channel", "Adres strony, gry albo kanału"),
        address_field(say, from("site")),
        say.s(
            "A news site, a channel on YouTube or Twitch, a game on Steam, a repository on GitHub.",
            "Strona z wiadomościami, kanał na YouTubie albo Twitchu, gra na Steamie, repozytorium na GitHubie.",
        ),
        say.s("Next", "Dalej"),
    );
    let mut ready = format!(
        "<h2>{}</h2>",
        say.s("No address? Choose", "Nie masz adresu? Wybierz")
    );
    for (group, all) in picks(say) {
        let _ = write!(
            ready,
            "<p class=\"quiet\">{group}</p><form class=\"picks\" method=\"post\" action=\"/add\">{to}"
        );
        for pick in *all {
            let _ = write!(
                ready,
                "<button class=\"button small\" name=\"pick\" value=\"{0}\">{0}</button>",
                esc(pick.name)
            );
        }
        ready.push_str("</form>");
    }
    page(req, StatusCode::OK, title, &halves(&ask, &ready))
}

/// Something to follow for somebody without an address.
struct Pick {
    name: &'static str,
    about: &'static str,
    sites: &'static [&'static str],
}

const fn pick(name: &'static str, about: &'static str, sites: &'static [&'static str]) -> Pick {
    Pick { name, about, sites }
}

type Picks = &'static [(&'static str, &'static [Pick])];

/// Few, and only what works without a word more: each was tried on 31.12.2026
/// or 01.01.2027.
fn picks(say: Say) -> Picks {
    match say.0 {
        Lang::En => PICKS_EN,
        Lang::Pl => PICKS_PL,
    }
}

const PICKS_EN: Picks = &[
    (
        "Games",
        &[
            pick(
                "Free games",
                "Games that cost nothing for a while, with the day on which that ends: Epic Games, GOG, Steam and others.",
                &[
                    "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=US&allowCountries=US",
                    "https://www.gog.com/#giveaway",
                    "https://www.gamerpower.com/api/giveaways?type=game",
                ],
            ),
            pick(
                "Minecraft",
                "Every new version and what is in it.",
                &["https://launchercontent.mojang.com/v2/javaPatchNotes.json"],
            ),
            pick(
                "Fortnite",
                "News from the site of the game.",
                &["https://www.fortnite.com/news.data?lang=en-US"],
            ),
            pick(
                "GTA Online",
                "What Rockstar writes about it: events, cars, bonuses.",
                &[
                    "https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D",
                ],
            ),
            pick(
                "League of Legends",
                "Patch notes.",
                &["https://www.leagueoflegends.com/en-us/news/tags/patch-notes/"],
            ),
            pick(
                "Valorant",
                "Patch notes.",
                &["https://playvalorant.com/en-us/news/tags/patch-notes/"],
            ),
            pick(
                "Counter-Strike 2",
                "News and updates from Steam.",
                &["https://store.steampowered.com/app/730"],
            ),
            pick(
                "Genshin Impact",
                "News from the site of the game.",
                &[
                    "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us",
                ],
            ),
            pick(
                "Game news",
                "What is new in games, from PC Gamer.",
                &["https://www.pcgamer.com/rss/"],
            ),
        ],
    ),
    (
        "Deals",
        &[
            pick(
                "Steam sales",
                "When each sale and festival of Steam begins.",
                &["https://partner.steamgames.com/doc/marketing/upcoming_events"],
            ),
            pick(
                "hotukdeals",
                "The deals that people in the UK like most.",
                &["https://www.hotukdeals.com/rss/hot"],
            ),
        ],
    ),
    (
        "Technology",
        &[
            pick(
                "Ars Technica",
                "Computers, science and what is new in technology.",
                &["https://feeds.arstechnica.com/arstechnica/index"],
            ),
            pick(
                "The Verge",
                "Phones, apps, films and games.",
                &["https://www.theverge.com/rss/index.xml"],
            ),
            pick(
                "Phones",
                "New phones and what they can do, from GSMArena.",
                &["https://www.gsmarena.com/rss-news-reviews.php3"],
            ),
            pick(
                "Discord",
                "What is new in Discord itself.",
                &["https://discord.com/blog/rss.xml"],
            ),
        ],
    ),
    (
        "Films and series",
        &[
            pick(
                "Netflix",
                "What is new and what is coming, from What's on Netflix.",
                &["https://www.whats-on-netflix.com/feed/"],
            ),
            pick(
                "Anime",
                "New series, trailers and dates, from LiveChart.",
                &["https://www.livechart.me/feeds/headlines"],
            ),
        ],
    ),
    (
        "Sport",
        &[
            pick(
                "Formula 1",
                "Races and what happens between them, from The Race.",
                &["https://www.the-race.com/rss/"],
            ),
            pick(
                "Premier League",
                "An hour before each match.",
                &["https://ics.fixtur.es/v2/league/premier-league.ics#before=1h"],
            ),
            pick(
                "UFC",
                "An hour before each fight night.",
                &["https://raw.githubusercontent.com/clarencechaan/ufc-cal/ics/UFC.ics#before=1h"],
            ),
        ],
    ),
    (
        "Curiosities",
        &[
            pick(
                "Northern lights",
                "When a magnetic storm makes the aurora visible far from the pole.",
                &["https://services.swpc.noaa.gov/products/alerts.json#kp=6"],
            ),
            pick(
                "Rocket launches",
                "An hour before the big ones. Starlink's are left out.",
                &["https://space-calendar.lukekorth.com/feed.ics?c=launches#before=1h"],
            ),
            pick(
                "Night sky",
                "Full moons, meteor showers and eclipses, on the day.",
                &[
                    "https://space-calendar.lukekorth.com/feed.ics?c=moon-phases,meteor-showers,eclipses-solar,eclipses-lunar",
                ],
            ),
            pick(
                "Picture of the day",
                "A picture of space or of the Earth from NASA.",
                &["https://www.nasa.gov/feeds/iotd-feed/"],
            ),
            pick(
                "xkcd",
                "A comic three times a week.",
                &["https://xkcd.com/atom.xml"],
            ),
            pick(
                "Quanta Magazine",
                "Science told well.",
                &["https://www.quantamagazine.org/feed/"],
            ),
        ],
    ),
];

const PICKS_PL: Picks = &[
    (
        "Gry",
        &[
            pick(
                "Darmowe gry",
                "Gry, które przez jakiś czas nic nie kosztują, z dniem, w którym to się kończy: Epic Games, GOG, Steam i inne.",
                &[
                    "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=pl&country=PL&allowCountries=PL",
                    "https://www.gog.com/#giveaway",
                    "https://www.gamerpower.com/api/giveaways?type=game",
                ],
            ),
            pick(
                "Minecraft",
                "Każda nowa wersja i co się w niej zmieniło.",
                &["https://launchercontent.mojang.com/v2/javaPatchNotes.json"],
            ),
            pick(
                "Fortnite",
                "Aktualności ze strony gry.",
                &["https://www.fortnite.com/news.data?lang=pl"],
            ),
            pick(
                "GTA Online",
                "Co pisze o niej Rockstar: wydarzenia, samochody, bonusy.",
                &[
                    "https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22pl_pl%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D",
                ],
            ),
            pick(
                "League of Legends",
                "Opisy patchy po polsku.",
                &["https://www.leagueoflegends.com/pl-pl/news/tags/patch-notes/"],
            ),
            pick(
                "Valorant",
                "Opisy patchy po polsku.",
                &["https://playvalorant.com/pl-pl/news/tags/patch-notes/"],
            ),
            pick(
                "Counter-Strike 2",
                "Aktualności i aktualizacje ze Steama.",
                &["https://store.steampowered.com/app/730"],
            ),
            pick(
                "Genshin Impact",
                "Aktualności ze strony gry, po angielsku.",
                &[
                    "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us",
                ],
            ),
            pick(
                "Nowości o grach",
                "Co nowego w grach, z GRYOnline.pl.",
                &["https://www.gry-online.pl/rss/news.xml"],
            ),
        ],
    ),
    (
        "Okazje",
        &[
            pick(
                "Pepper",
                "Okazje, które ludziom najbardziej się podobają.",
                &["https://www.pepper.pl/rss/gorące"],
            ),
            pick(
                "Wyprzedaże Steama",
                "Kiedy zaczyna się każda wyprzedaż i festiwal na Steamie.",
                &["https://partner.steamgames.com/doc/marketing/upcoming_events"],
            ),
            pick(
                "Łowcy Gier",
                "Promocje na gry i sprzęt dla graczy.",
                &["https://lowcygier.pl/feed"],
            ),
        ],
    ),
    (
        "Technologia",
        &[
            pick(
                "Spider's Web",
                "Telefony, komputery, aplikacje i internet.",
                &["https://spidersweb.pl/feed"],
            ),
            pick(
                "GSMManiak",
                "Smartfony, gadżety i promocje na nie.",
                &["https://www.gsmmaniak.pl/feed/"],
            ),
            pick(
                "PurePC",
                "Podzespoły, laptopy i sterowniki.",
                &["https://www.purepc.pl/rss_all.xml"],
            ),
            pick(
                "Discord",
                "Co nowego w samym Discordzie, po angielsku.",
                &["https://discord.com/blog/rss.xml"],
            ),
        ],
    ),
    (
        "Filmy i seriale",
        &[
            pick(
                "Serialowa",
                "Seriale: premiery, recenzje i zapowiedzi.",
                &["https://www.serialowa.pl/feed/"],
            ),
            pick(
                "Netflix",
                "Co nowego i co będzie na Netfliksie, po angielsku.",
                &["https://www.whats-on-netflix.com/feed/"],
            ),
            pick(
                "Anime",
                "Nowe serie, zwiastuny i daty, po angielsku.",
                &["https://www.livechart.me/feeds/headlines"],
            ),
        ],
    ),
    (
        "Sport",
        &[
            pick(
                "Weszło",
                "Piłka nożna, tenis, skoki i reszta.",
                &["https://weszlo.com/feed/"],
            ),
            pick(
                "Ekstraklasa",
                "Godzinę przed każdym meczem.",
                &["https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h"],
            ),
            pick(
                "Skoki narciarskie",
                "Godzinę przed każdym konkursem Pucharu Świata, po angielsku.",
                &[
                    "https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=JP&categorycode=WC#before=1h",
                ],
            ),
            pick(
                "Formuła 1",
                "Wyścigi i to, co między nimi, po angielsku.",
                &["https://www.the-race.com/rss/"],
            ),
        ],
    ),
    (
        "Ciekawostki",
        &[
            pick(
                "Zorza polarna",
                "Kiedy w Polsce jest szansa ją zobaczyć.",
                &["https://services.swpc.noaa.gov/products/alerts.json#kp=6"],
            ),
            pick(
                "Starty rakiet",
                "Godzinę przed każdym dużym startem, po angielsku. Bez Starlinków.",
                &["https://space-calendar.lukekorth.com/feed.ics?c=launches#before=1h"],
            ),
            pick(
                "Nocne niebo",
                "Pełnie, roje meteorów i zaćmienia, w ich dniu, po angielsku.",
                &[
                    "https://space-calendar.lukekorth.com/feed.ics?c=moon-phases,meteor-showers,eclipses-solar,eclipses-lunar&tz=Europe/Warsaw",
                ],
            ),
            pick(
                "Zdjęcie dnia NASA",
                "Kosmos albo Ziemia widziana z góry, po angielsku.",
                &["https://www.nasa.gov/feeds/iotd-feed/"],
            ),
            pick(
                "Focus",
                "Nauka, technika i historia.",
                &["https://www.focus.pl/feed"],
            ),
            pick(
                "Puls Kosmosu",
                "Co odkryto w kosmosie.",
                &["https://www.pulskosmosu.pl/feed/"],
            ),
            pick(
                "xkcd",
                "Komiks trzy razy w tygodniu, po angielsku.",
                &["https://xkcd.com/atom.xml"],
            ),
        ],
    ),
];

/// Looks at the address once, shows what is there and asks for the channel.
async fn look(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let mut ready = picks(say).iter().flat_map(|(_, all)| *all);
    if let Some(pick) = ready.find(|pick| pick.name == req.f("pick")) {
        // (Known to work: no need to look and to wait.)
        let loaded = Loaded::of(server);
        let about = format!(
            "{}<h1>{}</h1><p>{}</p>",
            back("/add", say.s("Something else", "Coś innego")),
            esc(pick.name),
            esc(pick.about)
        );
        let sites: Vec<String> = pick.sites.iter().map(|site| site.to_string()).collect();
        // (A calendar mostly has nothing that could be sent at once.)
        let calendars = pick.sites.iter().all(|site| is_calendar(site));
        let chosen = (req.f("group"), req.f("key"));
        let to = where_to(say, &loaded, &sites, chosen, calendars.then_some(""));
        return page(req, StatusCode::OK, pick.name, &halves(&about, &to));
    }
    let Some(url) = address(req.f("site")) else {
        let text = say.s(
            "That is no address. Copy the one of a site, for example pcgamer.com.",
            "To nie jest adres. Skopiuj adres strony, na przykład gry-online.pl.",
        );
        return add(server, req, text);
    };
    let found = match ui::try_feed(server, &url).await {
        Ok(found) => found,
        Err(ui::Trial::Busy) => {
            let text = say.s(
                "Another address is being looked at. Try again in a moment.",
                "Właśnie sprawdzam inny adres. Spróbuj za chwilę.",
            );
            return add(server, req, text);
        }
        Err(ui::Trial::Failed(_)) => {
            let text = say.s(
                "This took too long. Try again, or another address of the site.",
                "To trwało za długo. Spróbuj jeszcze raz albo podaj inny adres tej strony.",
            );
            return add(server, req, text);
        }
    };
    let entries = found["items"].as_array().map_or(&[][..], Vec::as_slice);
    if found["calendar"].is_object() {
        return calendar(server, req, &url, &found["calendar"]);
    }
    if entries.is_empty() {
        let why = found["failure"].as_str().unwrap_or("");
        let why = self::why(say, why);
        let text = match why.is_empty() {
            true => say
                .s(
                    "Nothing to follow was found there. Try the address of the page with news.",
                    "Nie ma tu czego śledzić. Spróbuj adresu strony z aktualnościami.",
                )
                .to_string(),
            false => format!("{} {why}.", say.s("That did not work:", "Nie udało się:")),
        };
        return add(server, req, &text);
    }
    let loaded = Loaded::of(server);
    let saved = json!({ "items": entries });
    let name = site_name(&url, &saved, &[]);
    let mut body = format!(
        "{}<h1>{}</h1><p class=\"quiet\">{}</p><ul class=\"found\">",
        back("/add", say.s("Another address", "Inny adres")),
        esc(&name),
        say.s("Found. The last entries:", "Znalezione. Ostatnie wpisy:")
    );
    for entry in entries.iter().take(3) {
        let title = js::trimmed_str(&entry["title"])
            .unwrap_or_else(|| say.s("Without a title", "Bez tytułu"));
        let _ = write!(
            body,
            "<li>{}<span>{}</span></li>",
            esc(js::prefix16(title, 160)),
            esc(&at(&entry["isoDate"]).map_or_else(String::new, |at| say.ago(at)))
        );
    }
    body.push_str("</ul>");
    let chosen = (req.f("group"), req.f("key"));
    let to = where_to(say, &loaded, &[url], chosen, None);
    page(req, StatusCode::OK, &name, &halves(&body, &to))
}

/// One of the ready choices that is a calendar.
fn is_calendar(site: &str) -> bool {
    site.contains(".ics") || site.contains("icalendar")
}

/// When the post of an event can come: what stands after the `#` of a
/// calendar's address.
const WHEN: [(&str, &str, &str); 4] = [
    ("", "When an event begins", "Gdy wydarzenie się zaczyna"),
    ("before=1h", "An hour before", "Godzinę wcześniej"),
    ("before=1d", "A day before", "Dzień wcześniej"),
    (
        "new",
        "When a new event is added to the calendar",
        "Gdy w kalendarzu pojawi się nowe wydarzenie",
    ),
];

/// A calendar was found: what comes next in it, and when to tell of it.
fn calendar(server: &Server, req: &Req<'_>, url: &str, found: &Value) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let name = js::trimmed_str(&found["name"]).map(str::to_string);
    let name = name.or_else(|| host(url)).unwrap_or_default();
    let events = found["events"].as_array().map_or(&[][..], Vec::as_slice);
    let mut body = format!(
        "{}<h1>{}</h1><p class=\"quiet\">{}</p><ul class=\"found\">",
        back("/add", say.s("Another address", "Inny adres")),
        esc(&name),
        match events.is_empty() {
            true => say.s(
                "A calendar. Nothing is ahead in it now.",
                "Kalendarz. Na razie nic w nim nie ma.",
            ),
            false => say.s(
                "A calendar. What comes next in it:",
                "Kalendarz. Najbliższe wydarzenia:",
            ),
        }
    );
    for event in events {
        let title = js::trimmed_str(&event["title"]).unwrap_or("");
        let _ = write!(
            body,
            "<li>{}<span>{}</span></li>",
            esc(js::prefix16(title, 160)),
            esc(&event["at"]
                .as_i64()
                .map_or_else(String::new, |at| say.clock(at)))
        );
    }
    body.push_str("</ul>");
    // (Who wrote a wish of his own into the address has said it.)
    let mut ask = String::new();
    if !url.contains('#') {
        let question = say.s("When should the post come?", "Kiedy ma przyjść post?");
        let _ = write!(ask, "<fieldset><legend>{question}</legend>");
        for (wish, english, polish) in WHEN {
            let _ = write!(
                ask,
                "<label class=\"choice\"><input type=\"radio\" name=\"when\" value=\"{wish}\"{}>{}</label>",
                if wish.is_empty() { " checked" } else { "" },
                say.s(english, polish)
            );
        }
        ask.push_str("</fieldset>");
    }
    let chosen = (req.f("group"), req.f("key"));
    let to = where_to(say, &loaded, &[url.to_string()], chosen, Some(&ask));
    page(req, StatusCode::OK, &name, &halves(&body, &to))
}

/// The channel is a radio button; of more than eight a list to open. `ask`:
/// what else a calendar asks, in the place of the newest entry, which it may
/// not have.
fn where_to(
    say: Say,
    loaded: &Loaded,
    urls: &[String],
    chosen: (&str, &str),
    ask: Option<&str>,
) -> String {
    let places = loaded.places();
    let known = places
        .iter()
        .any(|place| (place.group.as_str(), place.key.as_str()) == chosen);
    let is_chosen = |number: usize, place: &Place| match known {
        true => (place.group.as_str(), place.key.as_str()) == chosen,
        false => number == 0,
    };
    let question = say.s("Which channel should it go to?", "Na który kanał wysyłać?");
    let another = say.s("Another channel on Discord", "Inny kanał na Discordzie");
    let mut choice = String::new();
    if places.len() <= 8 {
        let _ = write!(choice, "<fieldset><legend>{question}</legend>");
        for (number, place) in places.iter().enumerate() {
            let _ = write!(
                choice,
                "<label class=\"choice\"><input type=\"radio\" name=\"to\" value=\"{}\"{}>{}</label>",
                esc(&place.query()),
                if is_chosen(number, place) {
                    " checked"
                } else {
                    ""
                },
                esc(&place.name)
            );
        }
        let _ = write!(
            choice,
            "<label class=\"choice\"><input type=\"radio\" name=\"to\" value=\"new\">{another}</label></fieldset>"
        );
    } else {
        let _ = write!(choice, "<label>{question}<select name=\"to\">");
        for (number, place) in places.iter().enumerate() {
            let _ = write!(
                choice,
                "<option value=\"{}\"{}>{}</option>",
                esc(&place.query()),
                if is_chosen(number, place) {
                    " selected"
                } else {
                    ""
                },
                esc(&place.name)
            );
        }
        let _ = write!(
            choice,
            "<option value=\"new\">{another}</option></select></label>"
        );
    }
    let more = match ask {
        Some(_) => String::new(),
        None => format!(
            "<label class=\"choice\"><input type=\"checkbox\" name=\"first\" value=\"1\" checked><span>{}</span></label>",
            say.s(
                "Send the newest entry at once, to see that it works",
                "Wyślij od razu najnowszy wpis, żeby było widać, że działa"
            )
        ),
    };
    format!(
        "<form class=\"ask\" method=\"post\" action=\"/add/save\">{}{}{}{choice}{more}\
         <button class=\"button main\">{}</button></form>",
        hidden("sites", &urls.join("\n")),
        hidden("rev", &loaded.rev()),
        ask.unwrap_or(""),
        say.s("Add", "Dodaj")
    )
}

/// Tells the worker of new sites, before config.json has them: it looks at them
/// at once and, with `first`, posts the newest entry of each.
fn announce(server: &Server, urls: &[String], first: bool) {
    for url in urls {
        let request = crate::requests::Request::Added {
            feed: url.clone(),
            post: first,
        };
        if let Err(error) = crate::requests::submit(&ui::requests_dir(server), &request) {
            crate::warn!("Dashboard", "Cannot tell the worker of a new site: {error}");
        }
    }
}

/// Where to go on when a site was added, and what is said there. While the
/// worker is off nothing comes, so turning it on is next.
fn after_adding(
    server: &Server,
    say: Say,
    first: bool,
    page: String,
    channel: Option<&Channel>,
) -> (String, String) {
    let text = if !worker_runs(&server.paths) {
        let text = say.s(
            "Added. It begins as soon as XFeeder is on.",
            "Dodane. Zacznie działać, gdy XFeeder będzie włączony.",
        );
        return ("/".into(), text.into());
    } else if !first {
        say.s(
            "Added. From now on what is new goes to Discord.",
            "Dodane. Od teraz nowe wpisy pójdą na Discorda.",
        )
        .to_string()
    } else if let Some(at) = channel.and_then(next_message) {
        format!(
            "{} {}.",
            say.s(
                "Added. The newest entry comes",
                "Dodane. Najnowszy wpis przyjdzie"
            ),
            say.clock(at)
        )
    } else {
        say.s(
            "Added. The newest entry comes to Discord in a moment.",
            "Dodane. Najnowszy wpis zaraz pojawi się na Discordzie.",
        )
        .to_string()
    };
    (page, text)
}

/// When a channel posts again that does not do it at once: at its time of the
/// day, or when it is no longer quiet.
fn next_message(channel: &Channel) -> Option<i64> {
    let now = chrono::Utc::now();
    match (&channel.digest_at, channel.quiet) {
        (Some(times), _) => i64::try_from(times.around(now).1).ok(),
        (None, Some(quiet)) => Some(quiet.ends(now)?.timestamp_millis()),
        _ => None,
    }
}

fn add_save(server: &Server, req: &Req) -> Response {
    let say = Say::of(req);
    let urls: Vec<String> = req.f("sites").lines().filter_map(address).collect();
    let when = WHEN.iter().find(|(wish, ..)| *wish == req.f("when"));
    let when = when.map_or("", |(wish, ..)| wish);
    let with_when = |url: String| match when {
        "" => url,
        wish if url.contains('#') => format!("{url}&{wish}"),
        wish => format!("{url}#{wish}"),
    };
    let urls: Vec<String> = urls.into_iter().map(with_when).collect();
    let first = req.f("first") == "1";
    if urls.is_empty() {
        return redirect("/add", "", true);
    }
    if req.f("to") == "new" {
        let sites = enc(&urls.join("\n"));
        return redirect(
            &format!("/hello?sites={sites}&first={}", u8::from(first)),
            "",
            false,
        );
    }
    let to = ui::parse_form(req.f("to"));
    let of = |key: &str| to.get(key).map_or("", String::as_str);
    let (group, key) = (of("group"), of("key"));
    let loaded = Loaded::of(server);
    let numbered = loaded.value.get(group).is_some_and(Value::is_array);
    if loaded.broken || (numbered && req.f("rev") != loaded.rev()) {
        return changed_meanwhile("/add", say);
    }
    let Some(raw) = ui::find_channel(&loaded.value, group, key) else {
        return gone(say);
    };
    let back = format!("/c?{}", query_of(group, key));
    let mut channel = ui::channel_data(&raw);
    if with_sites(&mut channel, &urls) == 0 {
        let text = say.s("This channel has it already.", "Ten kanał już to śledzi.");
        return redirect(&back, text, false);
    }
    let mut channel = Value::Object(channel);
    ui::keep_delivery_key(server, &loaded.value, Some((group, key)), &mut channel);
    let mut next = loaded.value.clone();
    if let Err(message) = ui::place(&mut next, Some((group, key)), group, key, channel) {
        return redirect(&back, &message, true);
    }
    announce(server, &urls, first);
    let place = loaded.asked(group, key);
    let place = place.as_ref().and_then(|place| place.channel);
    let (to, done) = after_adding(server, say, first, back, place);
    save(server, &loaded, &next, &to, &done)
}

// ------------------------------------------------------------- a channel --

/// Where a channel posts: for a new one (also the very first), with the sites
/// that wait for it, or for one that is there.
fn hello(server: &Server, req: &Req, wrong: &str) -> Response {
    let say = Say::of(req);
    let loaded = Loaded::of(server);
    let from = |key: &str| match req.f(key) {
        "" => req.q(key),
        value => value,
    };
    let place = loaded.asked(from("group"), from("key"));
    let new = place.is_none();
    let first_ever = loaded.places().is_empty();
    let title = say.s("Connect Discord", "Podłącz Discorda");
    let back = match &place {
        Some(place) => back(&format!("/c?{}", place.query()), &place.name),
        None if first_ever => String::new(),
        None => back("/channels", say.s("Channels", "Kanały")),
    };
    let step = |en: &'static str, pl: &'static str| format!("<li>{}</li>", say.s(en, pl));
    let steps = [
        step(
            "On Discord open <b>Server Settings</b>, then <b>Integrations</b> and <b>Webhooks</b>.",
            "Na Discordzie otwórz <b>Ustawienia serwera</b>, potem <b>Integracje</b> i <b>Webhooki</b>.",
        ),
        step(
            "Press <b>New Webhook</b> and choose the channel that the posts go to.",
            "Kliknij <b>Nowy webhook</b> i wybierz kanał, na który mają iść posty.",
        ),
        step(
            "Press <b>Copy Webhook URL</b> and paste it here.",
            "Kliknij <b>Kopiuj adres URL webhooka</b> i wklej go tutaj.",
        ),
    ];
    let fields = [
        place.as_ref().map(|place| place.fields(&loaded.rev())),
        Some(from("sites"))
            .filter(|sites| !sites.is_empty())
            .map(|sites| hidden("sites", sites) + &hidden("first", from("first"))),
    ];
    let fields: String = fields.into_iter().flatten().collect();
    let name = match new {
        true => format!(
            "<label>{}<input name=\"name\" value=\"{}\" maxlength=\"60\" placeholder=\"{}\" autocomplete=\"off\"></label>",
            say.s("What to call this channel?", "Jak nazwać ten kanał?"),
            esc(from("name")),
            say.s("e.g. Games", "np. Gry")
        ),
        false => String::new(),
    };
    let steps = format!(
        "{back}<h1>{title}</h1>{}{}<ol class=\"steps\">{}</ol>",
        match wrong {
            "" => String::new(),
            wrong => format!("<p class=\"said wrong\">{}</p>", esc(wrong)),
        },
        match first_ever {
            true => format!(
                "<p>{}</p>",
                say.s(
                    "XFeeder watches the sites you like and sends what is new to Discord. It needs one address from there.",
                    "XFeeder pilnuje stron, które lubisz, i wysyła nowości na Discorda. Potrzebuje do tego jednego adresu.",
                )
            ),
            false => String::new(),
        },
        steps.concat(),
    );
    let form = format!(
        "<form class=\"ask\" method=\"post\" action=\"/hello\">{fields}\
         <label>{}<input name=\"hook\" placeholder=\"https://discord.com/api/webhooks/…\" autocomplete=\"off\" autocapitalize=\"none\" spellcheck=\"false\" inputmode=\"url\" required></label>\
         {name}<button class=\"button main\">{}</button></form>",
        say.s("The address from Discord", "Adres z Discorda"),
        say.s("Connect", "Podłącz"),
    );
    match &place {
        Some(_) => next_to_channels(
            server,
            req,
            &loaded,
            place.as_ref(),
            title,
            &(steps + &form),
        ),
        None => page(req, StatusCode::OK, title, &halves(&steps, &form)),
    }
}

/// The name in `.env` under which a pasted address is kept: the next free one.
fn next_name(env: &str) -> String {
    // (A variable of the process goes before one of the file.)
    let taken = |name: &str| {
        std::env::var_os(name).is_some()
            || env
                .lines()
                .any(|line| line.trim_start().split('=').next().map(str::trim) == Some(name))
    };
    (1..)
        .map(|number| format!("DISCORD_WEBHOOK_{number}"))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

async fn connect(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let hook = req
        .f("hook")
        .trim()
        .trim_matches(['<', '>', '"'])
        .to_string();
    if !ui::is_discord_webhook(&hook) {
        let text = say.s(
            "This is not the address of a webhook. It begins with https://discord.com/api/webhooks/.",
            "To nie jest adres webhooka. Zaczyna się od https://discord.com/api/webhooks/.",
        );
        return hello(server, req, text);
    }
    let mut asked = true;
    let called = match ui::webhook_info(hook.clone()).await {
        ui::Hook::Gone => {
            let text = say.s(
                "Discord does not know this address. Copy it once more.",
                "Discord nie zna takiego adresu. Skopiuj go jeszcze raz.",
            );
            return hello(server, req, text);
        }
        ui::Hook::Ok { name, .. } => name,
        ui::Hook::Failed(_) => {
            asked = false;
            String::new()
        }
    };
    let unsure = say.s(
        "Saved. Discord did not answer just now: whether the address works, the first post will show.",
        "Zapisane. Discord teraz nie odpowiedział: czy adres działa, pokaże pierwszy post.",
    );
    let loaded = Loaded::of(server);
    if loaded.broken {
        return changed_meanwhile("/", say);
    }
    // The address is a password: it goes to `.env`, and config.json names it.
    let env = read_text(&server.paths.env);
    let name = next_name(&env);
    let env = match replace_secret(&env, &name, &hook) {
        Ok(env) => env,
        Err(message) => return hello(server, req, message),
    };
    if let Err(error) = write_private(&server.paths.env, &env) {
        let text = crate::diag::sanitize_text(&error.to_string());
        return hello(server, req, &text);
    }
    let hook = json!(format!("${{{name}}}"));
    if let Some(place) = loaded.asked(req.f("group"), req.f("key")) {
        let to = format!("/c?{}", place.query());
        let done = say.s(
            "Connected. Posts go there now.",
            "Podłączone. Posty idą teraz tam.",
        );
        let done = if asked { done } else { unsure };
        return change(server, req, &to, done, true, |channel| {
            // (An older form of the same.)
            if let Some(Value::Object(discord)) = channel.get_mut("Discord") {
                discord.shift_remove("Webhook");
            }
            channel.shift_remove("Thread");
            channel.insert("Webhook".into(), hook);
        });
    }
    let urls: Vec<String> = req.f("sites").lines().filter_map(address).collect();
    let first = req.f("first") == "1";
    let wanted = [
        req.f("name").trim(),
        called.trim(),
        say.s("Channel", "Kanał"),
    ];
    let wanted = wanted.into_iter().find(|name| !name.is_empty());
    let wanted: String = wanted.unwrap_or_default().chars().take(60).collect();
    let mut next = loaded.value.clone();
    let groups = config::channel_groups(&loaded.value);
    let group = groups
        .first()
        .map_or("channels", |(group, _)| group.as_str());
    let numbered = loaded.value.get(group).is_some_and(Value::is_array);
    let mut channel = json!({ "RSS": urls, "Webhook": hook });
    let key = if numbered {
        channel["Label"] = json!(wanted);
        loaded.value[group]
            .as_array()
            .map_or(0, Vec::len)
            .to_string()
    } else {
        let taken = |name: &str| loaded.value[group].get(name).is_some();
        let more = (2..).map(|number| format!("{wanted} {number}"));
        let mut names = std::iter::once(wanted.clone()).chain(more);
        names.find(|name| !taken(name)).unwrap_or(wanted)
    };
    if !numbered && next.get(group).is_none() {
        next[group] = json!({});
    }
    if let Err(message) = ui::place(&mut next, None, group, &key, channel) {
        return hello(server, req, &message);
    }
    let query = query_of(group, &key);
    if urls.is_empty() {
        let done = say.s(
            "Discord is connected. Now add the first site.",
            "Discord podłączony. Teraz dodaj pierwszą stronę.",
        );
        let done = if asked { done } else { unsure };
        return save(server, &loaded, &next, &format!("/add?{query}"), done);
    }
    announce(server, &urls, first);
    let (to, done) = after_adding(server, say, first, format!("/c?{query}"), None);
    save(server, &loaded, &next, &to, &done)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, test_server};
    use super::*;
    use std::path::PathBuf;

    pub(super) const ORIGIN: (&str, &str) = ("origin", "http://127.0.0.1:3000");
    pub(super) const POLISH: (&str, &str) = ("accept-language", "pl-PL,pl;q=0.9,en;q=0.8");
    const HOOK: &str = "https://discord.com/api/webhooks/123456789012345678/Secret_1";

    /// A folder of its own with the simple pages over it.
    pub(super) fn folder(name: &str, config: &Value) -> (PathBuf, Arc<Server>) {
        let dir = std::env::temp_dir().join(format!("xf-simple-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if !config.is_null() {
            std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        }
        let mut server = test_server(&dir, "");
        Arc::get_mut(&mut server).unwrap().classic = false;
        (dir, server)
    }

    /// What a running worker holds.
    fn worker(dir: &std::path::Path) -> std::fs::File {
        use std::os::fd::AsRawFd as _;
        let file = std::fs::File::create(dir.join("cache.json.lock")).unwrap();
        assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
        file
    }

    pub(super) fn saved(dir: &std::path::Path) -> Value {
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// Where a form led and what the page there says to it.
    pub(super) async fn press(
        server: &Arc<Server>,
        path: &str,
        form: &[(&str, &str)],
    ) -> (String, String) {
        let mut body = url::form_urlencoded::Serializer::new(String::new());
        body.extend_pairs(form);
        let body = body.finish();
        let (status, headers, page) = call(server, Method::POST, path, &body, &[ORIGIN]).await;
        if status != StatusCode::SEE_OTHER {
            return (String::new(), page);
        }
        let to = headers[header::LOCATION].to_str().unwrap().to_string();
        let path = to.split('#').next().unwrap().to_string();
        let (_, _, page) = call(server, Method::GET, &path, "", &[ORIGIN]).await;
        (to, page)
    }

    /// The revision that a button "Undo" of a page has.
    fn undo_of(page: &str) -> &str {
        let form = page.split("action=\"/undo\"").nth(1).expect("a button");
        form.split("name=\"rev\" value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
    }

    fn games() -> Value {
        json!({ "channels": { "Games": { "RSS": ["https://a.example/feed", "https://b.example/feed"],
            "Webhook": "${HOOK}" }, "News": { "RSS": "https://c.example/feed", "Webhook": "${HOOK}",
            "Filters": { "Include": ["/^x/i"] } } } })
    }

    #[test]
    fn what_somebody_writes_for_an_address() {
        for (said, address_) in [
            (" gry-online.pl ", Some("https://gry-online.pl")),
            ("http://a.example/x?y=1", Some("http://a.example/x?y=1")),
            ("<https://a.example/>", Some("https://a.example/")),
            ("@tvgry", Some("https://www.youtube.com/@tvgry")),
            ("xfeeder://channels", Some("xfeeder://channels")),
            ("counter strike", None),
            ("minecraft", None),
            ("ftp://a.example/", None),
            ("javascript:alert(1)", None),
            ("", None),
        ] {
            assert_eq!(address(said).as_deref(), address_, "{said}");
        }
    }

    #[test]
    fn two_addresses_of_one_site_are_told_apart() {
        let say = Say(Lang::En);
        let names = |urls: &[&str]| -> Vec<String> {
            let sites = urls.iter().map(|url| site(say, url, &Value::Null, &[]));
            let sites = told_apart(sites.collect());
            sites.into_iter().map(|site| site.name).collect()
        };
        assert_eq!(
            names(&[
                "https://www.pepper.pl/rss/grupa/gry",
                "https://www.pepper.pl/rss/nowe",
                "https://a.example/feed?cat=5",
                "https://a.example/news%20pl/rss.xml",
                "https://a.example/feed",
                "https://b.example/games/feed",
            ]),
            [
                "pepper.pl, gry",
                "pepper.pl, nowe",
                "a.example, cat=5",
                "a.example, news pl",
                "a.example",
                "b.example",
            ]
        );
    }

    #[test]
    fn sites_come_and_go_wherever_they_stand() {
        let url = |name: &str| format!("https://{name}.example/feed");
        for before in [
            json!({ "RSS": [url("a")] }),
            json!({ "Feeds": url("a") }),
            json!({ "URLs": [url("a")], "Label": "X" }),
        ] {
            let mut channel = ui::channel_data(&before);
            assert_eq!(
                with_sites(&mut channel, &[url("a"), url("b")]),
                1,
                "{before}"
            );
            assert_eq!(ui::feed_list(&channel), [url("a"), url("b")]);
            assert!(without_site(&mut channel, &url("a")));
            assert!(!without_site(&mut channel, &url("a")));
            assert_eq!(ui::feed_list(&channel), [url("b")]);
        }
        // A channel that is nothing but an address.
        let mut channel = ui::channel_data(&json!(url("a")));
        assert_eq!(with_sites(&mut channel, &[url("b")]), 1);
        assert_eq!(ui::feed_list(&channel), [url("a"), url("b")]);
    }

    #[test]
    fn words_that_are_nothing_but_words() {
        let words = |value: Value| plain_words(&json!({ "Include": value }), "Include");
        assert_eq!(words(Value::Null), Some(vec![]));
        assert_eq!(words(json!("steam")), Some(vec!["steam".into()]));
        let two = Some(vec!["GTA 6".to_string(), "a/b".into()]);
        assert_eq!(words(json!(["GTA 6", "a/b"])), two);
        for more in [
            json!(["/gta/i"]),
            json!([{ "title": "x" }]),
            json!(["a, b"]),
            json!(5),
        ] {
            assert_eq!(words(more.clone()), None, "{more}");
        }
    }

    #[test]
    fn pings_that_the_page_can_ask_for() {
        const ROLE: &str = "123456789012345678";
        let who = |ping: Value| plain_ping(&ping).map(|(who, words)| (who, words.join("+")));
        let plain = |who: &str, words: &str| Some((who.to_string(), words.to_string()));
        for (ping, known) in [
            (Value::Null, plain("", "")),
            (json!(false), plain("", "")),
            (json!(ROLE), plain(ROLE, "")),
            (json!([format!("<@&{ROLE}>")]), plain(ROLE, "")),
            (json!("@here"), plain("@here", "")),
            (
                json!({ "Everyone": true, "Here": false }),
                plain("@everyone", ""),
            ),
            (
                json!([{ "Roles": [ROLE], "Include": "epic" }]),
                plain(ROLE, "epic"),
            ),
            (
                json!({ "Here": true, "Include": ["a", "b"] }),
                plain("@here", "a+b"),
            ),
            (json!({ "Include": ["a"] }), plain("", "")),
        ] {
            assert_eq!(who(ping.clone()), known, "{ping}");
            // What the page takes for nobody is nobody for the worker, too.
            let worker = crate::ping::Ping::parse(&ping).0;
            assert_eq!(worker.is_none(), known.unwrap().0.is_empty(), "{ping}");
        }
        for more in [
            json!("<@234567890123456789>"),
            json!("everyone"),
            json!([ROLE, "@here"]),
            json!({ "Roles": [ROLE, "234567890123456789"] }),
            json!({ "Roles": [ROLE], "Here": true }),
            json!({ "Roles": [ROLE], "MinDiscount": 90 }),
            json!({ "Roles": [ROLE], "Include": ["/epic/i"] }),
            json!({ "Users": ["234567890123456789"] }),
            json!([{ "Roles": [ROLE] }, { "Here": true }]),
        ] {
            assert_eq!(who(more.clone()), None, "{more}");
        }
    }

    #[tokio::test]
    async fn who_gets_a_ping() {
        const ROLE: &str = "123456789012345678";
        let channel = json!({ "RSS": ["https://a.example/feed"], "Webhook": HOOK });
        let (dir, server) = folder("ping", &json!({ "channels": { "Games": channel } }));
        let games = [("group", "channels"), ("key", "Games")];
        let now = |dir: &Path| saved(dir)["channels"]["Games"]["Ping"].clone();
        for (form, ping, shown) in [
            (
                vec![("who", "here")],
                json!("@here"),
                "everybody who is online",
            ),
            (
                vec![("who", "everyone"), ("words", " , ")],
                json!("@everyone"),
                "everybody",
            ),
            (
                vec![("who", "role"), ("role", " <@&123456789012345678> ")],
                json!(ROLE),
                "one role",
            ),
            (
                vec![
                    ("who", "role"),
                    ("role", ROLE),
                    ("words", "Epic, steam deck"),
                ],
                json!({ "Roles": [ROLE], "Include": ["Epic", "steam deck"] }),
                "one role: Epic, steam deck",
            ),
            (
                // (The fields that the page does not show are sent all the same.)
                vec![("who", "here"), ("role", "x"), ("words", "free")],
                json!({ "Here": true, "Include": ["free"] }),
                "everybody who is online: free",
            ),
            (vec![("who", "none"), ("role", ROLE)], Value::Null, "nobody"),
        ] {
            let form = [&games[..], &form].concat();
            let (_, page) = press(&server, "/c/ping", &form).await;
            assert_eq!(now(&dir), ping, "{form:?}");
            assert!(
                page.contains(&format!("<span>{shown}</span>")),
                "{shown} {page}"
            );
            // The page shows what it saved.
            let path = "/c/ping?group=channels&key=Games";
            let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
            let who = form[2].1;
            assert!(
                page.contains(&format!("value=\"{who}\" checked")),
                "{who} {page}"
            );
            assert_eq!(page.matches(" checked").count(), 1);
        }
        // What is no role's ID is not saved, and what was typed stays.
        let form = [("who", "role"), ("role", "@Players"), ("words", "free")];
        let (to, page) = press(&server, "/c/ping", &[&games[..], &form].concat()).await;
        assert_eq!((to.as_str(), now(&dir)), ("", Value::Null));
        for part in [
            "This is not the ID of a role.",
            "value=\"role\" checked",
            "@Players",
            "free",
        ] {
            assert!(page.contains(part), "{part} {page}");
        }
        // Nobody, where the defaults name somebody; and rules of its own.
        let mut config = saved(&dir);
        config["ChannelDefaults"] = json!({ "Ping": "@here" });
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        press(
            &server,
            "/c/ping",
            &[&games[..], &[("who", "none")]].concat(),
        )
        .await;
        assert_eq!(now(&dir), json!(false));
        config["channels"]["Games"]["Ping"] = json!({ "Roles": [ROLE], "MinDiscount": 90 });
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let path = "/c/ping?group=channels&key=Games";
        let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
        assert!(page.contains("more than one ping") && !page.contains("name=\"who\""));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// From an empty folder to the first site, and back.
    #[tokio::test]
    async fn the_first_channel() {
        let (dir, server) = folder("first", &Value::Null);
        let (status, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("<h1>Connect Discord</h1>"), "{page}");
        let (_, page) = press(&server, "/hello", &[("hook", "https://a.example/")]).await;
        assert!(
            page.contains("This is not the address of a webhook."),
            "{page}"
        );
        assert!(!dir.join("config.json").exists());
        let (to, page) = press(&server, "/hello", &[("hook", HOOK), ("name", "Games")]).await;
        assert!(to.starts_with("/add?group=channels&key=Games&ok="), "{to}");
        assert!(page.contains("What do you want to follow?") && !page.contains("/undo"));
        assert_eq!(
            saved(&dir),
            json!({ "channels": { "Games": { "RSS": [], "Webhook": "${DISCORD_WEBHOOK_1}" } } })
        );
        let env = std::fs::read_to_string(dir.join(".env")).unwrap();
        assert_eq!(env, format!("DISCORD_WEBHOOK_1={HOOK}\n"));
        assert!(!page.contains("Secret_1"));
        // A site: the worker hears of it before config.json has it.
        let site = [
            ("sites", "https://a.example/feed"),
            ("to", "group=channels&key=Games"),
            ("first", "1"),
        ];
        // (With the worker off nothing comes: to turn it on is next.)
        let (to, page) = press(&server, "/add/save", &site).await;
        assert!(to.starts_with("/?undo="), "{to}");
        assert!(page.contains("Added. It begins as soon as XFeeder is on."));
        assert!(page.contains("XFeeder is off") && page.contains(">Turn it on<"));
        let _on = worker(&dir);
        let rev = undo_of(&page).to_string();
        let (_, page) = press(&server, "/undo", &[("rev", &rev), ("back", "/")]).await;
        assert!(!page.contains("XFeeder is off"), "{page}");
        let (_, page) = press(&server, "/add/save", &site).await;
        assert!(page.contains("Added. The newest entry comes"), "{page}");
        assert_eq!(
            saved(&dir)["channels"]["Games"]["RSS"],
            json!(["https://a.example/feed"])
        );
        let asked = crate::requests::pending(&dir.join("requests"));
        let asked: Vec<_> = asked.into_iter().map(|(_, request)| request).collect();
        let feed = "https://a.example/feed".to_string();
        let added = crate::requests::Request::Added { feed, post: true };
        assert_eq!(asked, [added.clone(), added]);
        let (_, page) = press(&server, "/add/save", &site).await;
        assert!(page.contains("This channel has it already."), "{page}");
        // The next channel has an address and a name of its own.
        let next = [
            ("hook", HOOK),
            ("name", "Games"),
            ("sites", "https://b.example/feed"),
        ];
        press(&server, "/hello", &next).await;
        assert_eq!(
            saved(&dir)["channels"]["Games 2"],
            json!({ "RSS": ["https://b.example/feed"], "Webhook": "${DISCORD_WEBHOOK_2}" })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn what_was_pressed_is_taken_back() {
        let (dir, server) = folder("undo", &games());
        let place = [("group", "channels"), ("key", "Games")];
        let with = |more: &[(&'static str, &'static str)]| [&place[..], more].concat();
        let removed = with(&[("site", "https://a.example/feed")]);
        let (_, page) = press(&server, "/c/remove", &removed).await;
        assert!(page.contains("Removed: a.example."), "{page}");
        assert_eq!(
            saved(&dir)["channels"]["Games"]["RSS"],
            json!(["https://b.example/feed"])
        );
        let rev = undo_of(&page).to_string();
        let back = [
            ("rev", rev.as_str()),
            ("back", "/c?group=channels&key=Games"),
        ];
        let (to, page) = press(&server, "/undo", &back).await;
        assert!(to.starts_with("/c?group=channels&key=Games&ok="), "{to}");
        assert!(page.contains("Taken back."));
        assert_eq!(saved(&dir), games());
        // Not when something else was changed since.
        let (_, page) = press(&server, "/c/remove", &removed).await;
        let rev = undo_of(&page).to_string();
        press(
            &server,
            "/c/switch",
            &with(&[("what", "Silent"), ("to", "1")]),
        )
        .await;
        let (_, page) = press(&server, "/undo", &[("rev", &rev), ("back", "/channels")]).await;
        assert!(page.contains("Something was changed since"), "{page}");
        assert_eq!(saved(&dir)["channels"]["Games"]["Silent"], json!(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn each_question_changes_one_thing() {
        let (dir, server) = folder("one", &games());
        let mut wanted = games();
        for (path, form, changed) in [
            (
                "/c/on",
                vec![("to", "0"), ("back", "/channels#c0")],
                json!({ "Enabled": false }),
            ),
            (
                "/c/on",
                vec![("to", "1"), ("back", "/channels#c0")],
                json!({ "Enabled": null }),
            ),
            (
                "/c/switch",
                vec![("what", "FullText"), ("to", "1")],
                json!({ "FullText": true }),
            ),
            (
                "/c/switch",
                vec![("what", "Webhook"), ("to", "1")],
                json!({}),
            ),
            (
                "/c/quiet",
                vec![("from", "23:00"), ("to", "07:00")],
                json!({ "QuietHours": { "Collect": true, "From": "23:00", "To": "07:00" } }),
            ),
            ("/c/quiet", vec![("from", "x"), ("to", "07:00")], json!({})),
            (
                "/c/quiet",
                vec![("off", "1")],
                json!({ "QuietHours": false }),
            ),
            (
                "/c/words",
                vec![("words", "GTA 6, , steam deck ")],
                json!({ "Filters": { "Include": ["GTA 6", "steam deck"] } }),
            ),
            (
                "/c/without",
                vec![("words", "iphone")],
                json!({ "Filters": { "Include": ["GTA 6", "steam deck"], "Exclude": ["iphone"] } }),
            ),
            (
                "/c/words",
                vec![("words", "")],
                json!({ "Filters": { "Exclude": ["iphone"] } }),
            ),
            (
                "/c/without",
                vec![("words", " ,")],
                json!({ "Filters": null }),
            ),
            (
                "/c/once",
                vec![("at", "18:30")],
                json!({ "DigestAt": "18:30" }),
            ),
            ("/c/once", vec![("off", "1")], json!({ "DigestAt": false })),
            (
                "/c/often",
                vec![("minutes", "15")],
                json!({ "TimeChecker": 15 }),
            ),
            ("/c/often", vec![("minutes", "0")], json!({})),
        ] {
            let form = [&[("group", "channels"), ("key", "Games")][..], &form].concat();
            press(&server, path, &form).await;
            let channel = wanted["channels"]["Games"].as_object_mut().unwrap();
            for (key, value) in changed.as_object().unwrap() {
                match value.is_null() {
                    true => _ = channel.shift_remove(key),
                    false => _ = channel.insert(key.clone(), value.clone()),
                }
            }
            assert_eq!(saved(&dir), wanted, "{path} {form:?}");
        }
        // What a channel does not post at once says when it will.
        let at = chrono::Local::now() + chrono::TimeDelta::hours(2);
        let form = [
            ("group", "channels"),
            ("key", "Games"),
            ("at", &at.format("%H:%M").to_string()),
        ];
        press(&server, "/c/once", &form).await;
        let (_, _, page) = call(
            &server,
            Method::GET,
            "/c?group=channels&key=Games",
            "",
            &[ORIGIN],
        )
        .await;
        let day = match at.date_naive() == chrono::Local::now().date_naive() {
            true => "",
            false => "tomorrow ",
        };
        let said = format!(
            "On. The next message comes {day}at {}.",
            at.format("%-H:%M")
        );
        assert!(page.contains(&said), "{said}: {page}");
        let _on = worker(&dir);
        let site = [
            ("sites", "https://z.example/feed"),
            ("to", "group=channels&key=Games"),
            ("first", "1"),
        ];
        let (_, page) = press(&server, "/add/save", &site).await;
        let said = format!(
            "Added. The newest entry comes {day}at {}.",
            at.format("%-H:%M")
        );
        assert!(page.contains(&said), "{said}: {page}");
        // Rules that are more than words are not for this page.
        let query = "/c/words?group=channels&key=News";
        let (_, _, page) = call(&server, Method::GET, query, "", &[ORIGIN]).await;
        assert!(
            page.contains("rules that are more than words") && !page.contains("name=\"words\"")
        );
        // And for all channels.
        press(
            &server,
            "/settings/switch",
            &[("what", "Silent"), ("to", "1")],
        )
        .await;
        press(
            &server,
            "/settings/switch",
            &[("what", "GiveawayEnds"), ("to", "1")],
        )
        .await;
        press(
            &server,
            "/settings/quiet",
            &[("from", "22:00"), ("to", "06:00")],
        )
        .await;
        press(&server, "/settings/language", &[("to", "pl")]).await;
        let now = saved(&dir);
        assert_eq!(
            now["Settings"],
            json!({ "GiveawayEnds": 3, "Language": "pl" })
        );
        let quiet = json!({ "Collect": true, "From": "22:00", "To": "06:00" });
        assert_eq!(
            now["ChannelDefaults"],
            json!({ "Silent": true, "QuietHours": quiet })
        );
        // (The channel has none of its own on purpose.)
        let (_, _, page) = call(
            &server,
            Method::GET,
            "/c?group=channels&key=Games",
            "",
            &[ORIGIN],
        )
        .await;
        assert!(
            page.contains("<b>Quiet at night</b><span>off</span>"),
            "{page}"
        );
        let (_, _, page) = call(
            &server,
            Method::GET,
            "/c?group=channels&key=News",
            "",
            &[ORIGIN],
        )
        .await;
        assert!(
            page.contains("<b>Quiet at night</b><span>22:00–6:00</span>"),
            "{page}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The one that is saved last does not know what the first one changed.
    #[tokio::test]
    async fn two_forms_at_the_same_moment() {
        let (dir, server) = folder("moment", &games());
        let loaded = Loaded::of(&server);
        let mut next = loaded.value.clone();
        next["Settings"] = json!({ "Logs": true });
        press(
            &server,
            "/settings/switch",
            &[("what", "Silent"), ("to", "1")],
        )
        .await;
        let answer = save(&server, &loaded, &next, "/settings", "Saved.");
        let to = answer.headers()[header::LOCATION].to_str().unwrap();
        assert!(to.contains("error=config.json+was+changed"), "{to}");
        assert_eq!(saved(&dir)["ChannelDefaults"], json!({ "Silent": true }));
        assert!(saved(&dir).get("Settings").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// In a list a channel has a number: one that was removed since moves the
    /// others, and its history hangs on where it posts and what it reads.
    #[tokio::test]
    async fn channels_in_a_list() {
        let config = json!({ "channels": [
            { "RSS": ["https://a.example/feed"], "Webhook": HOOK, "Label": "One" },
            { "RSS": ["https://b.example/feed"], "Webhook": HOOK, "Label": "Two" }] });
        let (dir, server) = folder("list", &config);
        let rev = revision(&config.to_string());
        let form = [("group", "channels"), ("key", "0"), ("rev", rev.as_str())];
        let (to, page) = press(&server, "/c/delete", &form).await;
        assert!(
            to.starts_with("/channels?undo=") && page.contains("Deleted: One."),
            "{to}"
        );
        let stale = [
            ("group", "channels"),
            ("key", "1"),
            ("rev", rev.as_str()),
            ("to", "0"),
            ("back", "/channels"),
        ];
        let (_, page) = press(&server, "/c/on", &stale).await;
        assert!(
            page.contains("Something else was changed in the meantime."),
            "{page}"
        );
        assert_eq!(saved(&dir)["channels"].as_array().unwrap().len(), 1);
        let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
        let site = [
            ("sites", "https://c.example/feed"),
            ("to", "group=channels&key=0"),
            ("rev", rev.as_str()),
        ];
        press(&server, "/add/save", &site).await;
        let two = &saved(&dir)["channels"][0];
        assert_eq!(
            two["RSS"],
            json!(["https://b.example/feed", "https://c.example/feed"])
        );
        assert!(two["CacheKey"].is_string(), "{two}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A config.json with a mistake stays as it is until somebody mends it.
    #[tokio::test]
    async fn a_broken_file_is_not_written_over() {
        let (dir, server) = folder("broken", &Value::Null);
        let broken = "{ \"channels\": { \"Games\": ";
        std::fs::write(dir.join("config.json"), broken).unwrap();
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        assert!(page.contains("The settings file has a mistake"), "{page}");
        for path in ["/channels", "/add"] {
            let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
            assert!(page.contains("The settings file has a mistake"), "{path}");
        }
        for (path, form) in [
            ("/hello", vec![("hook", HOOK), ("name", "X")]),
            ("/settings/switch", vec![("what", "Silent"), ("to", "1")]),
            ("/settings/language", vec![("to", "pl")]),
            (
                "/add/save",
                vec![
                    ("sites", "https://a.example/"),
                    ("to", "group=channels&key=Games"),
                ],
            ),
            ("/repairs/remove", vec![("url", "https://a.example/")]),
        ] {
            press(&server, path, &form).await;
            let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
            assert_eq!(text, broken, "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What has to be repaired: a channel that posts nowhere, one that Discord
    /// does not know any more, a site that is away for days.
    #[tokio::test]
    async fn the_start_page_says_what_is_wrong() {
        let mut config = games();
        config["channels"]["Lost"] = json!({ "RSS": ["https://d.example/feed"] });
        let (dir, server) = folder("wrong", &config);
        std::fs::write(dir.join(".env"), format!("HOOK={HOOK}\n")).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let away = |ms: i64| {
            json!({ "items": [], "problem": "Request failed with status code 404",
            "health": { "consecutiveFailures": 9, "failingSince": now - ms } })
        };
        let feeds = json!({ "__xfeeder": { "feedSnapshots": {
            "https://a.example/feed": away(5 * 24 * 3_600_000 + 60_000),
            // (An hour is no reason to write to anybody.)
            "https://b.example/feed": away(3_600_000) } } });
        std::fs::write(dir.join("cache.feeds.json"), feeds.to_string()).unwrap();
        let told = json!({ "refused": { "News": { "webhook": "404" } } });
        let path = crate::telemetry::runtime_path(&dir.join("config.json"));
        std::fs::write(path, told.to_string()).unwrap();
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        for said in [
            "Discord no longer knows the address of this channel",
            "This channel has no place to send posts to.",
            "<b>a.example</b> has not answered for 5 days.",
            "There is nothing at this address. Channel: Games.",
        ] {
            assert!(page.contains(said), "{said}: {page}");
        }
        assert!(!page.contains("b.example"), "{page}");
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN, POLISH]).await;
        assert!(
            page.contains("nie odpowiada od 5 dni.")
                && page.contains("Pod tym adresem nic nie ma.")
        );
        let (_, page) = press(
            &server,
            "/repairs/remove",
            &[("url", "https://a.example/feed")],
        )
        .await;
        assert!(page.contains("Removed: a.example."), "{page}");
        assert_eq!(
            saved(&dir)["channels"]["Games"]["RSS"],
            json!(["https://b.example/feed"])
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every text of a page between two tags.
    fn texts(page: &str) -> Vec<String> {
        let main = page.split_once("<body>").map_or(page, |(_, body)| body);
        main.split('<')
            .filter_map(|part| Some(part.split_once('>')?.1.trim().to_string()))
            .filter(|text| text.chars().filter(|c| c.is_alphabetic()).count() > 1)
            .collect()
    }

    #[tokio::test]
    async fn every_page_speaks_both_languages() {
        let (dir, server) = folder("both", &games());
        let one = "?group=channels&key=Games";
        for path in [
            "/",
            "/repairs",
            "/channels",
            "/posts",
            "/posts?q=zz",
            "/settings",
            "/settings/quiet",
            "/developer",
            "/add",
            "/hello",
            "/logs",
            "/dev/settings",
        ]
        .into_iter()
        .map(str::to_string)
        .chain(
            [
                "/c",
                "/c/quiet",
                "/c/ping",
                "/c/words",
                "/c/without",
                "/c/once",
                "/c/often",
                "/c/delete",
                "/hello",
                "/add",
            ]
            .map(|path| format!("{path}{one}")),
        ) {
            let (status, _, english) = call(&server, Method::GET, &path, "", &[ORIGIN]).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            let (_, _, polish) = call(&server, Method::GET, &path, "", &[ORIGIN, POLISH]).await;
            let (english, polish) = (texts(&english), texts(&polish));
            // The same in both: names.
            const NAMES: [&str; 14] = [
                "Start",
                "Developer",
                "Games",
                "News",
                "Discord",
                "Webhooks",
                "XFeeder",
                "a.example",
                "b.example",
                "Minecraft",
                "Fortnite",
                "GTA Online",
                "of Legends",
                "xkcd",
            ];
            let same = english.iter().filter(|text| polish.contains(text));
            let same = same.filter(|text| !NAMES.iter().any(|name| text.contains(name)));
            let picks = [
                "Valorant",
                "Counter-Strike 2",
                "Genshin Impact",
                "Netflix",
                "Anime",
                "Sport",
            ];
            let same = same.filter(|text| !picks.contains(&text.as_str()));
            let same: Vec<_> = same
                .filter(|_| !path.contains("dev") && path != "/logs")
                .collect();
            assert!(same.is_empty(), "{path}: {same:?}");
        }
        // One that was chosen goes before the browser's.
        let english = [ORIGIN, POLISH, ("cookie", "xf_lang=en")];
        let (_, _, page) = call(&server, Method::GET, "/channels", "", &english).await;
        assert!(page.contains("<h1>Channels</h1>"), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_developer_section_is_there_for_who_wants_it() {
        let (dir, server) = folder("developer", &games());
        let menu = |page: &str| {
            page.split("</nav>")
                .next()
                .unwrap()
                .contains("href=\"/developer\"")
        };
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        assert!(!menu(&page), "{page}");
        let on = "what=developer&to=1";
        let (_, headers, _) = call(&server, Method::POST, "/settings/switch", on, &[ORIGIN]).await;
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.starts_with("xf_developer=1;"), "{cookie}");
        let cookie = [ORIGIN, ("cookie", "xf_developer=1")];
        let (_, _, page) = call(&server, Method::GET, "/", "", &cookie).await;
        assert!(menu(&page));
        let (_, _, page) = call(
            &server,
            Method::GET,
            "/c?group=channels&key=Games",
            "",
            &cookie,
        )
        .await;
        assert!(
            page.contains("/channels/edit?group=channels&amp;key=Games"),
            "{page}"
        );
        // The pages with the addresses of the simple ones are elsewhere, and
        // so are the links and the forms of all of them.
        let (_, _, page) = call(&server, Method::GET, "/dev/channels", "", &[ORIGIN, POLISH]).await;
        let technical =
            page.split("</nav>").nth(1).unwrap().to_string() + page.split("</nav>").nth(2).unwrap();
        assert!(menu(&page) && page.contains("<span>Start</span>"), "{page}");
        for old in [
            "href=\"/\"",
            "href=\"/channels\"",
            "href=\"/posts\"",
            "href=\"/settings\"",
        ] {
            assert!(!technical.contains(old), "{old}: {technical}");
        }
        let rev = revision(&games().to_string());
        let general = [("rev", rev.as_str()), ("logs", "1")];
        let (to, _) = press(&server, "/settings/general", &general).await;
        assert!(to.starts_with("/dev/settings?"), "{to}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Before somebody is let in there is nothing to see but the question.
    #[tokio::test]
    async fn the_login() {
        let (dir, _) = folder("login", &games());
        let mut server = test_server(&dir, "pw");
        Arc::get_mut(&mut server).unwrap().classic = false;
        let (status, _, page) = call(&server, Method::GET, "/login", "", &[POLISH]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            page.contains("<h1>Zaloguj się</h1>") && !page.contains("<nav"),
            "{page}"
        );
        assert!(
            page.contains("/simple.css") && !page.contains("Developer"),
            "{page}"
        );
        let wrong = "password=no";
        let extra = [ORIGIN, POLISH];
        let (status, _, page) = call(&server, Method::POST, "/login", wrong, &extra).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(
            page.contains("role=\"alert\">To nie jest to hasło."),
            "{page}"
        );
        let (status, headers, _) =
            call(&server, Method::POST, "/login", "password=pw", &extra).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        let cookie = [ORIGIN, ("cookie", cookie.split(';').next().unwrap())];
        let (_, _, page) = call(&server, Method::GET, "/settings", "", &cookie).await;
        assert!(page.contains("action=\"/logout\""), "{page}");
        // What was not pressed here does nothing.
        let foreign = [cookie[1]];
        let (status, _, page) = call(&server, Method::POST, "/c/delete", "", &foreign).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(page.contains("Nothing was changed"), "{page}");
        let (status, _, page) = call(&server, Method::GET, "/nowhere", "", &cookie).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(page.contains("There is no such page"), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second format of config.json: what there was before these pages.
    #[tokio::test]
    async fn the_second_format_has_the_old_pages() {
        let config =
            json!({ "schemaVersion": 2, "settings": {}, "integrations": {}, "channels": [] });
        let (dir, server) = folder("second", &config);
        for path in ["/", "/channels", "/settings"] {
            let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
            assert!(
                page.contains("class=\"brand\"") && !page.contains("/nav.css"),
                "{path}"
            );
            // (In the language that they had, too.)
            let extra = [ORIGIN, POLISH];
            let (_, _, page) = call(&server, Method::GET, path, "", &extra).await;
            assert!(page.contains("<html lang=\"en\">"), "{path}");
            assert!(page.contains(">Overview</a>"), "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `sent.json` has what went to Discord. Of the others the page says what
    /// it knows, and not that nothing was sent.
    #[tokio::test]
    async fn channels_that_post_elsewhere() {
        let config = json!({ "channels": {
            "Phone": { "RSS": ["https://a.example/feed"], "Telegram": { "botToken": "1:x", "chatId": "2" } },
            "Games": { "RSS": ["https://b.example/feed"], "Webhook": HOOK } } });
        let (dir, server) = folder("elsewhere", &config);
        let row = |page: &str, name: &str| {
            let row = page.split(&format!("<b>{name}</b><span>")).nth(1).unwrap();
            row.split('<').next().unwrap().to_string()
        };
        let (_, _, page) = call(&server, Method::GET, "/channels", "", &[ORIGIN]).await;
        assert_eq!(row(&page, "Phone"), "1 site");
        assert_eq!(row(&page, "Games"), "1 site, no posts yet");
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        assert!(page.contains("Nothing sent yet."), "{page}");
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let sent = json!({ "id": 1, "time": now, "type": "delivery.sent", "level": "info",
            "destination": "telegram", "dryRun": false });
        let activity =
            json!({ "schemaVersion": 1, "updatedAt": now, "events": [sent, sent], "metrics": {} });
        std::fs::write(
            dir.join("config.json.activity-runtime.json"),
            activity.to_string(),
        )
        .unwrap();
        let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
        assert!(page.contains("Sent in the last day: 2 posts."), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn posts_are_found_by_their_words() {
        let (dir, server) = folder("posts", &games());
        let now = chrono::Utc::now().timestamp_millis();
        let post = |title: &str, at: i64| {
            json!({ "channel": "k", "source": "https://a.example/feed",
            "identity": title, "messageId": "1", "discordChannel": "2", "sentAt": at,
            "entry": { "title": title, "link": "https://a.example/1", "content": "x".repeat(50) } })
        };
        let day = 24 * 3_600_000;
        let mut all = vec![
            post("Old <b>", now - 3 * day),
            post("Steam Deck 2 is here", now - day),
            post("GTA", now),
        ];
        all[2]["entry"]["link"] = json!("javascript:alert(1)");
        std::fs::write(dir.join("sent.json"), json!(all).to_string()).unwrap();
        let titles = |page: &str| -> Vec<String> {
            let posts = page.split_once("</form>").unwrap().1;
            let rows = posts.split("<li>").skip(1);
            rows.map(|row| {
                row.split("<b>")
                    .nth(1)
                    .unwrap()
                    .split("</b>")
                    .next()
                    .unwrap()
                    .into()
            })
            .collect()
        };
        let (_, _, page) = call(&server, Method::GET, "/posts", "", &[ORIGIN]).await;
        assert_eq!(
            titles(&page),
            ["GTA", "Steam Deck 2 is here", "Old &lt;b&gt;"]
        );
        assert!(
            page.contains("<h2>Today</h2>") && page.contains("<h2>Yesterday</h2>"),
            "{page}"
        );
        assert!(!page.contains("javascript:"));
        let (_, _, page) = call(&server, Method::GET, "/posts?q=deck+STEAM", "", &[ORIGIN]).await;
        assert_eq!(titles(&page), ["Steam Deck 2 is here"]);
        let (_, _, page) = call(&server, Method::GET, "/posts?q=%3Cx", "", &[ORIGIN]).await;
        assert!(page.contains("There was no such post.") && page.contains("value=\"&lt;x\""));
        // A file that is damaged is no reason for no page.
        std::fs::write(dir.join("sent.json"), "[{").unwrap();
        let (status, _, _) = call(&server, Method::GET, "/posts", "", &[ORIGIN]).await;
        assert_eq!(status, StatusCode::OK);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const PHONE: (&str, &str) = (
        "user-agent",
        "Mozilla/5.0 (Linux; Android 16; Pixel 10) Chrome/143.0.0.0 Mobile Safari/537.36",
    );

    /// A wide screen has the list next to what was chosen in it; to a phone
    /// nothing is sent that it would not show.
    #[tokio::test]
    async fn a_wide_screen_has_more_side_by_side() {
        let (dir, server) = folder("wide", &games());
        std::fs::write(dir.join(".env"), format!("HOOK={HOOK}\n")).unwrap();
        let one = "group=channels&key=News";
        for path in [
            "/channels",
            &format!("/c?{one}"),
            &format!("/c/quiet?{one}"),
            "/posts",
            "/",
        ] {
            let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
            let (_, _, phone) = call(&server, Method::GET, path, "", &[ORIGIN, PHONE]).await;
            assert!(!phone.contains("wide\""), "{path}: {phone}");
            assert!(!phone.contains("class=\"ask inline\""), "{path}");
            assert!(phone.len() < page.len(), "{path}");
            if path != "/" {
                assert_eq!(page.matches("aria-current=\"true\"").count(), 1, "{path}");
                assert!(!phone.contains("aria-current=\"true\""), "{path}");
            }
        }
        // The first channel is open, and a switch in the list leads back to
        // the one that was open.
        let (_, _, page) = call(&server, Method::GET, "/channels", "", &[ORIGIN]).await;
        assert!(page.contains("<h1>Games</h1>"), "{page}");
        let (_, _, page) = call(&server, Method::GET, &format!("/c?{one}"), "", &[ORIGIN]).await;
        assert!(page.contains("<h1>News</h1>") && !page.contains("<h1>Games</h1>"));
        let back = "name=\"back\" value=\"/c?group=channels&amp;key=News#c0\"";
        assert!(page.contains(back), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The posts of one channel, and what is searched for in it.
    #[tokio::test]
    async fn posts_of_a_channel() {
        let (dir, server) = folder("whose", &games());
        std::fs::write(dir.join(".env"), format!("HOOK={HOOK}\n")).unwrap();
        let config = config::load(&dir.join("config.json")).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let post = |channel: usize, title: &str| {
            json!({ "channel": config.channels[channel].cache_key, "source": "https://a.example/feed",
                "identity": title, "messageId": "1", "discordChannel": "2", "sentAt": now,
                "entry": { "title": title } })
        };
        let all = json!([
            post(0, "A game"),
            post(1, "Some news"),
            post(0, "Another game")
        ]);
        std::fs::write(dir.join("sent.json"), all.to_string()).unwrap();
        for (path, titles) in [
            ("/posts", &["A game", "Some news", "Another game"][..]),
            ("/posts?channel=Games", &["A game", "Another game"]),
            ("/posts?channel=Games&q=another", &["Another game"]),
            ("/posts?channel=News", &["Some news"]),
            ("/posts?channel=Nobody", &[]),
            ("/c?group=channels&key=News", &["Some news"]),
        ] {
            let (_, _, page) = call(&server, Method::GET, path, "", &[ORIGIN]).await;
            for title in ["A game", "Some news", "Another game"] {
                let there = page.contains(&format!("<b>{title}</b>"));
                assert_eq!(there, titles.contains(&title), "{path}: {title}");
            }
        }
        // The links keep what was searched for, and the search the channel.
        let (_, _, page) = call(
            &server,
            Method::GET,
            "/posts?channel=Games&q=a",
            "",
            &[ORIGIN],
        )
        .await;
        assert!(
            page.contains("href=\"/posts?channel=News&amp;q=a\""),
            "{page}"
        );
        assert!(page.contains("name=\"channel\" value=\"Games\""), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The ready-made list: real addresses, each name once, and a press leads
    /// to the question which channel.
    #[tokio::test]
    async fn something_to_follow_without_an_address() {
        for all in [PICKS_EN, PICKS_PL] {
            let mut names = std::collections::HashSet::new();
            for pick in all.iter().flat_map(|(_, all)| *all) {
                assert!(names.insert(pick.name), "{} is there twice", pick.name);
                assert!(pick.about.ends_with('.') && !pick.sites.is_empty());
                for site in pick.sites {
                    assert_eq!(address(site).as_deref(), Some(*site));
                    assert!(site.starts_with("https://"), "{site}");
                }
            }
        }
        let (dir, server) = folder("picks", &games());
        let place = "group=channels&key=News";
        let (_, _, page) = call(
            &server,
            Method::GET,
            &format!("/add?{place}"),
            "",
            &[ORIGIN],
        )
        .await;
        assert!(
            page.contains("name=\"pick\" value=\"Free games\""),
            "{page}"
        );
        let form = format!("{place}&pick=Free+games");
        let (status, _, page) = call(&server, Method::POST, "/add", &form, &[ORIGIN]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("<h1>Free games</h1>"));
        assert!(
            page.contains("value=\"group=channels&amp;key=News\" checked"),
            "{page}"
        );
        let sites = PICKS_EN[0].1[0].sites.join("\n");
        let save = [("sites", sites.as_str()), ("to", place), ("first", "1")];
        press(&server, "/add/save", &save).await;
        assert_eq!(
            saved(&dir)["channels"]["News"]["RSS"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// When the posts of a calendar come is a wish behind its address.
    #[tokio::test]
    async fn a_calendar_is_asked_when_to_tell() {
        let (dir, server) = folder("calendar", &games());
        let place = "group=channels&key=News";
        for (site, when, added) in [
            ("https://c.example/a.ics", "", "https://c.example/a.ics"),
            (
                "webcal://c.example/b.ics",
                "before=1h",
                "https://c.example/b.ics#before=1h",
            ),
            (
                "https://c.example/c.ics",
                "new",
                "https://c.example/c.ics#new",
            ),
            (
                "https://c.example/d.ics",
                "anything",
                "https://c.example/d.ics",
            ),
        ] {
            let form = [("sites", site), ("to", place), ("when", when)];
            let (_, page) = press(&server, "/add/save", &form).await;
            assert!(
                page.contains("From now on what is new goes to Discord")
                    || page.contains("It begins as soon as"),
                "{page}"
            );
            let sites = saved(&dir)["channels"]["News"]["RSS"].clone();
            assert_eq!(sites.as_array().unwrap().last().unwrap(), added);
        }
        for (wish, ..) in WHEN {
            let url = format!("https://c.example/a.ics#{wish}");
            assert_eq!(crate::calendar::problem(&url), None, "{wish}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The feeds' file is kept in mind until it is another.
    #[tokio::test]
    async fn the_state_of_the_feeds_is_read_again_when_it_changed() {
        let (dir, server) = folder("health", &games());
        std::fs::write(dir.join(".env"), format!("HOOK={HOOK}\n")).unwrap();
        let state = |failures: u64| {
            json!({ "__xfeeder": { "feedSnapshots": { "https://a.example/feed": {
            "items": [], "health": { "consecutiveFailures": failures, "failingSince": 1 } } } } })
        };
        let path = dir.join("cache.feeds.json");
        for (failures, wrong) in [(0, false), (10, true), (0, false)] {
            std::fs::write(&path, state(failures).to_string()).unwrap();
            for _ in 0..2 {
                let (_, _, page) = call(&server, Method::GET, "/", "", &[ORIGIN]).await;
                assert_eq!(
                    page.contains("has not answered for"),
                    wrong,
                    "{failures}: {page}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a channel's page says of a site that has no entries: that it was
    /// not looked at yet, that there is nothing now, and what comes next.
    #[tokio::test]
    async fn a_site_without_entries() {
        let mut config = games();
        let sites =
            ["new", "quiet", "calendar", "builds"].map(|n| format!("https://{n}.example/x"));
        config["channels"]["Games"]["RSS"] = json!(sites);
        let (dir, server) = folder("no-entries", &config);
        let now = chrono::Utc::now().timestamp_millis();
        let feeds = json!({ "__xfeeder": { "feedSnapshots": {
            "https://quiet.example/x": { "answers": true },
            "https://calendar.example/x": { "answers": true,
                "calendar": { "name": "Ekstraklasa", "at": now + 3_600_000, "title": "Legia - Lech" } } } } });
        std::fs::write(dir.join("cache.feeds.json"), feeds.to_string()).unwrap();
        let posts = json!([{ "channel": "channels:Games", "source": "https://builds.example/x",
            "sentAt": now - 7_200_000, "entry": { "title": "Build 1", "link": "https://builds.example/1" } }]);
        let path = crate::sent::path_for(&dir.join("cache.json"));
        std::fs::write(&path, posts.to_string()).unwrap();
        let page = "/c?group=channels&key=Games";
        let (_, _, page) = call(&server, Method::GET, page, "", &[ORIGIN]).await;
        for said in [
            "not looked at yet",
            ">works<",
            ">Ekstraklasa<",
            ": Legia - Lech",
            "something new 2 hours ago",
        ] {
            assert_eq!(page.matches(said).count(), 1, "{said}: {page}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_password_guards_these_pages_too() {
        let (dir, _) = folder("password", &games());
        let mut server = test_server(&dir, "pw");
        Arc::get_mut(&mut server).unwrap().classic = false;
        for path in [
            "/",
            "/channels",
            "/c",
            "/posts",
            "/settings",
            "/developer",
            "/dev/overview",
            "/add",
        ] {
            let (status, headers, page) = call(&server, Method::GET, path, "", &[]).await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{path}");
            assert_eq!(headers[header::LOCATION], "/login");
            assert!(page.is_empty());
        }
        for path in ["/simple.css", "/nav.css", "/app.webmanifest"] {
            let (status, _, _) = call(&server, Method::GET, path, "", &[]).await;
            assert_eq!(status, StatusCode::OK, "{path}");
        }
        let (_, headers, _) = call(
            &server,
            Method::POST,
            "/undo",
            "rev=x&back=//evil.example",
            &[ORIGIN],
        )
        .await;
        assert_eq!(headers[header::LOCATION], "/login");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
