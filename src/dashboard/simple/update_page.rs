//! The page "Update": where new versions come from, what there is, how far an
//! update is, and the way back (`src/update.rs`). It starts `xfeeder update`
//! and reads what that one writes down.

use std::time::{Duration, Instant};

use super::*;
use crate::update::make::{self, Job, Kind, Problem, Step};
use crate::update::news::{self, News, Unfit};
use crate::update::{self, Branch, Build, Role, Updates};

/// What GitHub said last.
#[derive(Clone, Default)]
pub(in crate::dashboard) struct Cache(Arc<Mutex<Option<Said>>>);

#[derive(Clone)]
struct Said {
    at: Instant,
    branch: Branch,
    news: Result<News, String>,
}

impl Cache {
    /// What it said of this branch, at most so long ago.
    fn said(&self, branch: Branch, at_most: Duration) -> Option<Said> {
        let said = self.0.lock().expect("lock").clone();
        said.filter(|said| said.branch == branch && said.at.elapsed() < at_most)
    }

    fn forget(&self) {
        *self.0.lock().expect("lock") = None;
    }

    /// Asks GitHub, for some seconds at most.
    async fn ask(&self, branch: Branch, config: &Path) -> Said {
        const PATIENCE: Duration = Duration::from_secs(8);
        if let Ok(config) = config::load(config) {
            // (The proxy, for one.)
            crate::app::apply_settings(&config);
        }
        let own = Build::own();
        let look = tokio::time::timeout(PATIENCE, news::look(branch, &own));
        let said = Said {
            at: Instant::now(),
            branch,
            news: match look.await {
                Ok(news) => news,
                Err(_) => Err("no answer within 8 s".into()),
            },
        };
        *self.0.lock().expect("lock") = Some(said.clone());
        said
    }
}

/// After that GitHub is asked again when somebody opens the page, and so long
/// the settings go by what it said.
const FRESH: Duration = Duration::from_secs(600);
const A_DAY: Duration = Duration::from_secs(86_400);
const PAGE: &str = "/settings/update";

fn updates(server: &Server) -> Updates {
    Updates::of(server.paths.config.parent().unwrap_or(Path::new(".")))
}

/// The line in the settings: what runs, or that there is something newer.
/// GitHub is asked once a day for that, and nobody waits for it: the next
/// look at the settings shows it.
pub(super) fn line(server: &Server, say: Say, root: &Value) -> String {
    let branch = Branch::chosen(root);
    let said = server.news.said(branch, A_DAY);
    let data = server.paths.config.parent().unwrap_or(Path::new("."));
    if said.is_none() && !cfg!(test) && update::switched_off(data).is_none() {
        let (cache, config) = (server.news.clone(), server.paths.config.clone());
        tokio::spawn(async move { cache.ask(branch, &config).await });
    }
    let newer = said
        .and_then(|said| said.news.ok())
        .is_some_and(|news| is_newer(&news));
    match (newer, updates(server).busy()) {
        (_, true) => say.s("is being made", "właśnie trwa").to_string(),
        (true, _) => say
            .s("there is a newer version", "jest nowsza wersja")
            .to_string(),
        _ => format!("XFeeder {VERSION}, {}", branch.name()),
    }
}

/// Something that is to be recommended: not an older release, for one.
fn is_newer(news: &News) -> bool {
    let number = |version: &str| news::version(version);
    !news.same
        && !news.older
        && news.unfit.is_none()
        && (news.branch == Branch::Beta || number(&news.build.version) > number(VERSION))
}

/// "5,2" of 5 438 000 bytes.
fn megabytes(say: Say, bytes: u64) -> String {
    let text = format!("{:.1}", bytes as f64 / 1e6);
    match say.0 {
        Lang::Pl => text.replace('.', ","),
        Lang::En => text,
    }
}

fn button(to: &str, rev: &str, name: &str, class: &str) -> String {
    format!(
        "<form method=\"post\" action=\"{PAGE}/{to}\">{rev}<button class=\"button{class}\">{}</button></form>",
        esc(name)
    )
}

pub(super) async fn show(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let title = say.s("Update", "Aktualizacja");
    let head = format!(
        "{}<h1>{title}</h1>",
        back("/settings", say.s("Settings", "Ustawienia"))
    );
    let one = |body: &str| format!("<div class=\"one\">{head}{body}</div>");
    let data = server.paths.config.parent().unwrap_or(Path::new("."));
    if let Some(off) = update::switched_off(data) {
        let body = match off.as_str() {
            "docker" => format!(
                "<p>{}</p><pre>docker compose pull\ndocker compose --profile dashboard up -d</pre><p>{}</p><pre>git pull\ndocker compose build\ndocker compose --profile dashboard up -d</pre>",
                say.s(
                    "XFeeder runs in Docker here. There a new version is a new image. On the server, in the folder with compose.yaml:",
                    "XFeeder działa tu w Dockerze. Nowa wersja to tam nowy obraz. Na serwerze, w folderze z plikiem compose.yaml:",
                ),
                say.s(
                    "Or, if you build the image yourself:",
                    "Albo, jeśli sam budujesz obraz:",
                )
            ),
            off => format!(
                "<p>{} <code>XFEEDER_UPDATES={}</code></p>",
                say.s("Updates are off here:", "Aktualizacje są tu wyłączone:"),
                esc(off)
            ),
        };
        return page(req, StatusCode::OK, title, &one(&body));
    }
    let updates = updates(server);
    let job = updates.job();
    let own = Build::own();
    // The new program is there, and this one is about to go on as it.
    let changes = job.as_ref().is_some_and(|job| {
        let ago = chrono::Utc::now().timestamp_millis() - job.ended;
        let done = job.step == Step::Done && !job.build.is(&own);
        done && ago < 60_000 && updates.failed().is_none() && updates.changes()
    });
    if updates.busy() || changes {
        let body = one(&progress(say, &job.unwrap_or_default()));
        let mut response = page(req, StatusCode::OK, title, &body);
        // (No script: the browser asks again by itself.)
        response
            .headers_mut()
            .insert("refresh", header::HeaderValue::from_static("2"));
        return response;
    }
    let loaded = Loaded::of(server);
    let branch = Branch::chosen(&loaded.value);
    let rev = hidden("rev", &loaded.rev());
    let obstacle = make::obstacle(&updates, branch);
    // (What is still so stands below, in the place of the button.)
    let job = job.filter(|job| {
        let kind = job.problem.as_ref().map(|problem| problem.kind);
        kind.is_none() || kind != obstacle.as_ref().map(|problem| problem.kind)
    });
    let mut body = result(say, &updates, job.as_ref(), &own);
    if body.is_empty() || updates.failed().is_some() || !is_done(job.as_ref(), &own) {
        let _ = write!(
            body,
            "<p>{} XFeeder {}.</p>",
            say.s("You have", "Masz"),
            esc(&own.shown())
        );
    }
    body.push_str(&bot(server, say, &own));
    let said = match (server.news.said(branch, FRESH), cfg!(test)) {
        (Some(said), _) => said,
        (None, false) => server.news.ask(branch, &server.paths.config).await,
        // Tests never call GitHub.
        (None, true) => Said {
            at: Instant::now(),
            branch,
            news: Err("tests".into()),
        },
    };
    let failed = updates.failed();
    let offer = Offer {
        say,
        said: &said,
        obstacle: obstacle.as_ref(),
        failed: failed.as_ref().map(|failed| &failed.build),
        rev: &rev,
    };
    body.push_str(&offer.show());
    let _ = write!(
        body,
        "<h2>{}</h2><ul class=\"rows\">",
        say.s("Where new versions come from", "Skąd brać nowe wersje")
    );
    for (one, what) in [
        (
            Branch::Main,
            say.s(
                "Finished releases. Takes a moment.",
                "Gotowe wydania. Trwa chwilę.",
            ),
        ),
        (
            Branch::Beta,
            say.s(
                "The newest code, compiled on this computer. Takes some minutes.",
                "Najnowszy kod, kompilowany na tym komputerze. Trwa kilka minut.",
            ),
        ),
    ] {
        let _ = write!(
            body,
            "<li><form class=\"whole\" method=\"post\" action=\"{PAGE}/branch\">{rev}{}<button class=\"row pick\" aria-pressed=\"{}\"><b>{}</b><span>{what}</span></button></form></li>",
            hidden("to", one.name()),
            one == branch,
            one.name(),
        );
    }
    body.push_str("</ul>");
    let offered = said.news.as_ref().ok();
    if let Some(before) = updates
        .way_back()
        // (That one has a button already.)
        .filter(|before| {
            offered.is_none_or(|news| {
                !news.build.is(&before.build) && !news.build.is_made_as(&before.build)
            })
        })
    {
        let name = match before.build.version == own.version {
            true => before.build.shown(),
            false => before.build.version,
        };
        let _ = write!(
            body,
            "<h2>{}</h2>{}",
            say.s("The version before", "Poprzednia wersja"),
            button(
                "back",
                &rev,
                &format!("{} {name}", say.s("Back to", "Wróć do")),
                ""
            )
        );
    }
    page(req, StatusCode::OK, title, &one(&body))
}

/// What the bot runs, when that is not what this panel is.
fn bot(server: &Server, say: Say, own: &Build) -> String {
    if !worker_runs(&server.paths) {
        return String::new();
    }
    let said = read_json(&crate::telemetry::runtime_path(&server.paths.config));
    let build = serde_json::from_value::<Build>(said["build"].clone());
    match build {
        Ok(build) if build.is(own) => String::new(),
        Ok(build) => format!(
            "<p>{} XFeeder {}. {}</p>",
            say.s("The bot still runs", "Bot działa jeszcze na"),
            esc(&build.shown()),
            say.s(
                "It changes as soon as its last posts are out. If this stays, restart it once on the server.",
                "Zmieni się, gdy tylko wyśle ostatnie posty. Jeśli tak zostanie, uruchom go raz ponownie na serwerze."
            )
        ),
        // (A version from before updates does not say which one it is.)
        Err(_) => format!(
            "<p>{}</p>",
            say.s(
                "The bot runs an older version that cannot update itself. Restart it once on the server.",
                "Bot działa na starszej wersji, która nie umie się sama aktualizować. Uruchom go raz ponownie na serwerze."
            )
        ),
    }
}

/// What there is, and the button for it.
struct Offer<'a> {
    say: Say,
    said: &'a Said,
    /// What it cannot do without, and is missing here.
    obstacle: Option<&'a Problem>,
    /// What was given up here.
    failed: Option<&'a Build>,
    rev: &'a str,
}

impl Offer<'_> {
    fn show(&self) -> String {
        let say = self.say;
        let news = match &self.said.news {
            Ok(news) => news,
            Err(error) => {
                return format!(
                    "<p class=\"said wrong\">{}</p>{}{}",
                    say.s(
                        "GitHub does not answer right now.",
                        "GitHub teraz nie odpowiada."
                    ),
                    details(say, error, false),
                    self.look_again()
                );
            }
        };
        if news.same || news.older {
            let text = match news.branch {
                _ if news.older => say.s(
                    "It is newer than the last change that passed the tests.",
                    "To nowsza wersja niż ostatnia zmiana, która przeszła testy.",
                ),
                Branch::Main => say.s("It is the newest release.", "To najnowsze wydanie."),
                Branch::Beta => say.s(
                    "It is the newest change that passed the tests.",
                    "To najnowsza zmiana, która przeszła testy.",
                ),
            };
            return format!("<p>{text}</p>{}", self.looked());
        }
        match news.unfit {
            Some(Unfit::TooOld) => format!(
                "<p>{}</p><p class=\"quiet\">{}</p>{}",
                say.s(
                    "The newest release cannot update itself yet. The next one will be here.",
                    "Najnowsze wydanie nie umie się jeszcze samo aktualizować. Pojawi się tu następne."
                ),
                release(say, news),
                self.looked()
            ),
            Some(Unfit::OtherComputer) => format!(
                "<p>{}</p><p class=\"quiet\">{}</p>",
                say.s(
                    "Releases are only for Linux on x86-64. On this computer Beta can be used.",
                    "Gotowe wydania są tylko dla Linuksa na procesorach x86-64. Na tym komputerze zostaje Beta."
                ),
                release(say, news)
            ),
            None => match news.branch {
                Branch::Main => self.main(news),
                Branch::Beta => self.beta(news),
            },
        }
    }

    fn look_again(&self) -> String {
        let name = self.say.s("Look again", "Sprawdź ponownie");
        button("look", self.rev, name, "")
    }

    fn looked(&self) -> String {
        let ago = i64::try_from(self.said.at.elapsed().as_millis()).unwrap_or(0);
        let at = chrono::Utc::now().timestamp_millis() - ago;
        format!(
            "<p class=\"quiet\">{} {}.</p>{}",
            self.say.s("Looked", "Sprawdzono"),
            self.say.ago(at),
            self.look_again()
        )
    }

    fn main(&self, news: &News) -> String {
        let say = self.say;
        // (Somebody on Beta can go back to a release.)
        let (heading, name) = match is_newer(news) {
            true => (
                say.s("There is a newer release", "Jest nowsze wydanie"),
                format!(
                    "{} {}",
                    say.s("Update to", "Zaktualizuj do"),
                    news.build.version
                ),
            ),
            false => (
                say.s("The newest release", "Najnowsze wydanie"),
                say.s("Change to this release", "Przejdź na to wydanie")
                    .to_string(),
            ),
        };
        let how = say.s(
            "Posts pause for some seconds.",
            "Posty staną na kilka sekund.",
        );
        format!(
            "<h2>{heading}</h2><p>{}</p>{}{}",
            release(say, news),
            self.changes(news),
            self.press(news, &name, how)
        )
    }

    fn beta(&self, news: &News) -> String {
        let say = self.say;
        let heading = match news.ahead {
            Some(count) => say.count(
                count,
                ["new change", "new changes"],
                ["nowa zmiana", "nowe zmiany", "nowych zmian"],
            ),
            None => say.s("Many new changes", "Dużo nowych zmian").to_string(),
        };
        let name = say.s("Fetch and compile", "Pobierz i skompiluj");
        let how = say.s(
            "Takes some minutes. Until it is ready everything goes on as it is.",
            "Potrwa kilka minut. Dopóki nie będzie gotowe, wszystko działa po staremu.",
        );
        format!(
            "<h2>{heading}</h2>{}{}",
            self.changes(news),
            self.press(news, name, how)
        )
    }

    /// The first of what is new, and where the rest stands.
    fn changes(&self, news: &News) -> String {
        const SHOWN: usize = 5;
        if news.changes.is_empty() {
            return String::new();
        }
        let first = news.changes.iter().take(SHOWN);
        let first: String = first
            .map(|change| format!("<li>{}</li>", esc(change)))
            .collect();
        let all = news.ahead.unwrap_or(0).max(news.changes.len());
        let more = match all.saturating_sub(SHOWN) {
            0 => String::new(),
            more => format!(
                "<p class=\"quiet\"><a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{} {more}</a></p>",
                esc(&news.link),
                self.say.s("and more:", "i więcej:")
            ),
        };
        format!("<ul class=\"found\">{first}</ul>{more}")
    }

    /// The button, or what is in its way: that is said now, and not when it
    /// has been pressed.
    fn press(&self, news: &News, name: &str, how: &str) -> String {
        if let Some(problem) = self.obstacle {
            return problem_shown(self.say, problem);
        }
        // One that was given up here is no recommendation.
        let again = self
            .failed
            .is_some_and(|failed| failed.is(&news.build) || failed.is_made_as(&news.build));
        let (name, class) = match again {
            true => (self.say.s("Try it again", "Spróbuj jeszcze raz"), ""),
            false => (name, " main"),
        };
        format!(
            "<p class=\"quiet\">{how}</p>{}",
            button("start", self.rev, name, class)
        )
    }
}

/// The name of a release, which leads to it, and when it came.
fn release(say: Say, news: &News) -> String {
    let when = at(&json!(news.at)).map_or_else(String::new, |at| format!(", {}", say.ago(at)));
    format!(
        "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a>{when}",
        esc(&news.link),
        esc(&news.name)
    )
}

/// Whether the last update has just brought what runs.
fn is_done(job: Option<&Job>, own: &Build) -> bool {
    const AN_HOUR: i64 = 3_600_000;
    job.is_some_and(|job| {
        let ago = chrono::Utc::now().timestamp_millis() - job.ended;
        job.step == Step::Done && job.build.is(own) && ago < AN_HOUR
    })
}

/// What became of the last update.
fn result(say: Say, updates: &Updates, job: Option<&Job>, own: &Build) -> String {
    let mut out = String::new();
    if let Some(failed) = updates.failed() {
        let _ = write!(
            out,
            "<p class=\"said wrong\">XFeeder {} {}</p>",
            esc(&failed.build.shown()),
            match (failed.why.is_some(), failed.role) {
                (true, _) => say.s(
                    "could not be started, so what ran before is back.",
                    "nie dał się uruchomić, więc wróciła poprzednia wersja.",
                ),
                (_, Role::Worker) => say.s(
                    "ended three times within two minutes while it posted, so what ran before is back.",
                    "trzy razy wyłączył się w ciągu dwóch minut od startu, więc wróciła poprzednia wersja.",
                ),
                (_, Role::Dashboard) => say.s(
                    "ended three times within two minutes as the dashboard, so what ran before is back.",
                    "trzy razy wyłączył się jako panel w ciągu dwóch minut, więc wróciła poprzednia wersja.",
                ),
            }
        );
    } else if let Some(job) = job {
        match &job.problem {
            Some(problem) => out.push_str(&problem_shown(say, problem)),
            None if is_done(Some(job), own) => {
                let _ = write!(
                    out,
                    "<p class=\"said\">{} XFeeder {}.</p>",
                    say.s("Done. This is", "Gotowe. Działa"),
                    esc(&own.shown())
                );
                if updates.is_tried(own) {
                    let _ = write!(
                        out,
                        "<p class=\"quiet\">{}</p>",
                        say.s(
                            "If it fails within its first two minutes, the version before comes back by itself.",
                            "Jeśli w ciągu pierwszych dwóch minut zawiedzie, sama wróci poprzednia wersja."
                        )
                    );
                }
            }
            // It ended on the way, and could not say why.
            None if job.step != Step::Done => {
                let why = match job.step {
                    Step::Compile => say.s(
                        "Nothing was changed. Either the server was started again, or the system ended the compiler because memory ran out: it needs 1.4 GB.",
                        "Nic się nie zmieniło. Albo serwer został uruchomiony ponownie, albo system wyłączył kompilator, bo zabrakło pamięci: potrzebuje 1,4 GB.",
                    ),
                    _ => say.s("Nothing was changed.", "Nic się nie zmieniło."),
                };
                let _ = write!(
                    out,
                    "<p class=\"said wrong\">{}</p><p>{why}</p>",
                    say.s(
                        "The last update broke off on its way.",
                        "Ostatnia aktualizacja urwała się w połowie.",
                    )
                );
            }
            None => {}
        }
    }
    out
}

/// The words of a program, for those who want them.
fn details(say: Say, text: &str, open: bool) -> String {
    let text = crate::diag::sanitize_text(text);
    match text.trim() {
        "" => String::new(),
        text => format!(
            "<details{}><summary>{}</summary><pre>{}</pre></details>",
            if open { " open" } else { "" },
            say.s("Details", "Szczegóły"),
            esc(text)
        ),
    }
}

fn problem_shown(say: Say, problem: &Problem) -> String {
    let (what, help, commands) = problem_text(say, problem.kind);
    let commands = match commands {
        "" => String::new(),
        commands => format!("<pre>{}</pre>", esc(commands)),
    };
    // (What a program does not like of the settings is the whole point.)
    let open = problem.kind == Kind::Config;
    format!(
        "<p class=\"said wrong\">{what}</p><p>{help}</p>{commands}{}",
        details(say, &problem.detail, open)
    )
}

/// What went wrong, what can be done, and the commands for it.
fn problem_text(say: Say, kind: Kind) -> (&'static str, &'static str, &'static str) {
    const SWAP: &str = "sudo fallocate -l 2G /swapfile\nsudo chmod 600 /swapfile\nsudo mkswap /swapfile\nsudo swapon /swapfile";
    let both =
        |english: [&'static str; 2], polish: [&'static str; 2], commands: &'static str| match say.0
        {
            Lang::En => (english[0], english[1], commands),
            Lang::Pl => (polish[0], polish[1], commands),
        };
    match kind {
        Kind::Github | Kind::Fetch => both(
            [
                "GitHub did not answer.",
                "Nothing was changed. Try again in a while.",
            ],
            [
                "GitHub nie odpowiedział.",
                "Nic się nie zmieniło. Spróbuj za chwilę.",
            ],
            "",
        ),
        Kind::Nothing => both(
            ["There is nothing to change to.", "Nothing was changed."],
            ["Nie ma na co przejść.", "Nic się nie zmieniło."],
            "",
        ),
        Kind::Disk => both(
            [
                "There is too little room on the disk.",
                "Nothing was changed. Beta needs 2 GB, Main 60 MB.",
            ],
            [
                "Za mało miejsca na dysku.",
                "Nic się nie zmieniło. Beta potrzebuje 2 GB, Main 60 MB.",
            ],
            "",
        ),
        Kind::Damaged => both(
            [
                "The file arrived damaged.",
                "Nothing was changed. Try again.",
            ],
            [
                "Plik dotarł uszkodzony.",
                "Nic się nie zmieniło. Spróbuj jeszcze raz.",
            ],
            "",
        ),
        Kind::C => both(
            [
                "There is no compiler for C here, which Beta needs.",
                "Install it once, on the server:",
            ],
            [
                "Nie ma tu kompilatora C, a Beta go potrzebuje.",
                "Zainstaluj go raz, na serwerze:",
            ],
            make::how_to_get_c(),
        ),
        Kind::Rust => both(
            [
                "Rust's compiler could not be fetched.",
                "Nothing was changed. Try again, or install it on the server, as rustup.rs says.",
            ],
            [
                "Nie udało się pobrać kompilatora Rusta.",
                "Nic się nie zmieniło. Spróbuj jeszcze raz albo zainstaluj go na serwerze, jak opisuje rustup.rs.",
            ],
            "",
        ),
        Kind::Memory => both(
            [
                "There is too little memory for compiling.",
                "It takes 1.4 GB for some minutes. Choose Main, or lend the server some of its disk (until it is started again):",
            ],
            [
                "Za mało pamięci na kompilację.",
                "Potrzeba 1,4 GB na kilka minut. Wybierz Main albo pożycz serwerowi trochę dysku (do jego następnego uruchomienia):",
            ],
            SWAP,
        ),
        Kind::Compile => both(
            [
                "The code could not be compiled.",
                "Nothing was changed. The next change on Beta may mend it.",
            ],
            [
                "Kod się nie skompilował.",
                "Nic się nie zmieniło. Następna zmiana na Becie może to naprawić.",
            ],
            "",
        ),
        Kind::Program => both(
            [
                "The new version does not run on this computer.",
                "Nothing was changed.",
            ],
            [
                "Nowa wersja nie działa na tym komputerze.",
                "Nic się nie zmieniło.",
            ],
            "",
        ),
        Kind::Config => both(
            [
                "The new version does not take your settings.",
                "Nothing was changed. This is what it says:",
            ],
            [
                "Nowa wersja nie przyjmuje twoich ustawień.",
                "Nic się nie zmieniło. Oto co jej nie pasuje:",
            ],
            "",
        ),
        Kind::Write => both(
            [
                "XFeeder may not write next to config.json.",
                "Nothing was changed. It needs that for the folder updates.",
            ],
            [
                "XFeeder nie może pisać obok config.json.",
                "Nic się nie zmieniło. Potrzebuje tego na folder updates.",
            ],
            "",
        ),
        Kind::Stopped => both(
            ["The update was stopped.", "Nothing was changed."],
            ["Aktualizacja przerwana.", "Nic się nie zmieniło."],
            "",
        ),
        Kind::Busy => both(
            ["Another update is being made.", "Wait until it is over."],
            ["Trwa już inna aktualizacja.", "Poczekaj, aż się skończy."],
            "",
        ),
        Kind::Off => both(
            ["Updates are off here.", "XFEEDER_UPDATES turns them off."],
            [
                "Aktualizacje są tu wyłączone.",
                "Wyłącza je XFEEDER_UPDATES.",
            ],
            "",
        ),
    }
}

/// How far an update is.
fn progress(say: Say, job: &Job) -> String {
    let beta = job.branch == Branch::Beta && !job.back;
    // (The numbers are those of the step that it is at.)
    let of = |step: Step| if job.step == step { job.of } else { 0 };
    let amount = |step: Step, english: &str, polish: &str| {
        let text = say.s(english, polish);
        match of(step) {
            0 => text.to_string(),
            _ => format!(
                "{text}: {} {} {} MB",
                megabytes(say, job.done),
                say.s("of", "z"),
                megabytes(say, job.of)
            ),
        }
    };
    let compiling = match of(Step::Compile) {
        0 => say.s("Compiling", "Kompiluję").to_string(),
        // The last part is XFeeder itself, which takes longer than the rest.
        // (How many there are is a guess: some are for other systems.)
        of if job.done * 20 >= of * 19 => say
            .s(
                "Compiling the last part, the longest one",
                "Kompiluję ostatnią część, tę najdłuższą",
            )
            .to_string(),
        of => format!(
            "{} {} {} {of}",
            say.s("Compiling: part", "Kompiluję: część"),
            job.done,
            say.s("of", "z")
        ),
    };
    let mut steps = vec![
        (Step::Look, say.s("Ask GitHub", "Pytam GitHuba").to_string()),
        (
            Step::Fetch,
            match beta {
                true => amount(Step::Fetch, "Fetch the code", "Pobieram kod"),
                false => amount(Step::Fetch, "Fetch the program", "Pobieram program"),
            },
        ),
    ];
    if beta {
        if job.step == Step::Tools {
            steps.push((
                Step::Tools,
                amount(
                    Step::Tools,
                    "Fetch Rust's compiler, this once",
                    "Pobieram kompilator Rusta, tylko ten jeden raz",
                ),
            ));
        }
        steps.push((Step::Compile, compiling));
    }
    steps.push((
        Step::Try,
        say.s(
            "Try the new version with your settings",
            "Sprawdzam nową wersję z twoimi ustawieniami",
        )
        .to_string(),
    ));
    steps.push((Step::Done, say.s("Start it", "Uruchamiam ją").to_string()));
    if job.back {
        steps.retain(|(step, _)| *step >= Step::Try);
    }
    let to = match (job.build.version.is_empty(), job.build.commit.is_empty()) {
        (true, true) => String::new(),
        // (Beta says its version in the source.)
        (true, false) => format!(" Beta ({})", esc(&job.build.commit)),
        (false, _) => format!(" {}", esc(&job.build.shown())),
    };
    let heading = match (job.back, to.is_empty()) {
        (_, true) => say.s("The update is being made", "Trwa aktualizacja"),
        (true, _) => say.s("Going back to", "Wracam do"),
        (false, _) => say.s("Updating to", "Aktualizuję do"),
    };
    let mut out = format!("<h2>{heading}{to}</h2><ol class=\"steps work\">");
    for (step, text) in steps {
        let class = match step.cmp(&job.step) {
            std::cmp::Ordering::Less => "ok",
            std::cmp::Ordering::Equal => "now",
            std::cmp::Ordering::Greater => "later",
        };
        let _ = write!(out, "<li class=\"{class}\">{}</li>", esc(&text));
    }
    out.push_str("</ol>");
    if job.step != Step::Done {
        let _ = write!(
            out,
            "<p class=\"quiet\">{} {}. {}</p>{}",
            say.s("Begun", "Początek:"),
            say.ago(job.began),
            say.s(
                "You can close this page, it goes on.",
                "Możesz zamknąć tę stronę, to idzie dalej."
            ),
            button("stop", "", say.s("Stop", "Przerwij"), "")
        );
    }
    out
}

/// A button of the page.
pub(super) async fn press(server: &Server, req: &Req<'_>) -> Response {
    let say = Say::of(req);
    let what = req.path.strip_prefix(PAGE).unwrap_or("");
    let updates = updates(server);
    let data = server.paths.config.parent().unwrap_or(Path::new("."));
    match what {
        "/branch" => {
            let Some(branch) = Branch::named(req.f("to")) else {
                return redirect(PAGE, "", true);
            };
            // (A result of the other branch is no news any more.)
            updates.forget_failed();
            updates.forget_job();
            return with_settings_at(
                server,
                req,
                say.s("Saved.", "Zapisane."),
                PAGE,
                |settings| match branch {
                    Branch::Main => _ = settings.shift_remove("UpdateBranch"),
                    Branch::Beta => _ = settings.insert("UpdateBranch".into(), json!("Beta")),
                },
            );
        }
        "/look" => {
            server.news.forget();
            updates.forget_failed();
            updates.forget_job();
        }
        "/stop" => {
            updates.stop();
            wait_until(|| !updates.busy()).await;
            updates.was_stopped();
        }
        "/start" | "/back" if update::switched_off(data).is_none() => {
            updates.forget_failed();
            updates.forget_job();
            server.news.forget();
            let branch = Branch::chosen(&Loaded::of(server).value);
            let order = match what {
                "/back" => "back",
                _ => branch.command(),
            };
            if let Err(error) = begin(data, order) {
                let text = say.s("It could not be started:", "Nie dało się zacząć:");
                return redirect(PAGE, &format!("{text} {error}"), true);
            }
            wait_until(|| updates.busy() || updates.job().is_some()).await;
        }
        _ => {}
    }
    redirect(PAGE, "", false)
}

/// For a moment, so that the page that comes next shows what was asked for.
async fn wait_until(so: impl Fn() -> bool) {
    for _ in 0..30 {
        if so() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Starts `xfeeder update`, a process of its own that the dashboard does not
/// wait for.
fn begin(data: &Path, order: &str) -> std::io::Result<()> {
    use std::process::Stdio;
    // This program, also when its file is another one by now.
    let running = Path::new("/proc/self/exe");
    let own = match running.exists() {
        true => running.to_path_buf(),
        false => std::env::current_exe()?,
    };
    let mut child = tokio::process::Command::new(own)
        .args(["update", order, "--for-dashboard", "--data-dir"])
        .arg(data)
        .current_dir(data)
        .env(update::INSTALLED, update::installed())
        // Its programs end with it (`Updates::stop`).
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    tokio::spawn(async move { child.wait().await });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::call;
    use super::super::tests::{ORIGIN, POLISH, folder, press, saved};
    use super::*;

    const ALL: [Kind; 15] = [
        Kind::Github,
        Kind::Nothing,
        Kind::Disk,
        Kind::Fetch,
        Kind::Damaged,
        Kind::C,
        Kind::Rust,
        Kind::Compile,
        Kind::Memory,
        Kind::Program,
        Kind::Config,
        Kind::Write,
        Kind::Busy,
        Kind::Stopped,
        Kind::Off,
    ];

    fn build(version: &str, commit: &str) -> Build {
        Build {
            version: version.into(),
            commit: commit.into(),
            branch: None,
        }
    }

    /// What the page says, without its tags.
    fn text(page: &str) -> String {
        let main = page.split("<main").nth(1).unwrap_or(page);
        let mut out = String::new();
        for part in main.split('<').skip(1) {
            out.push_str(part.split_once('>').map_or("", |(_, text)| text));
            out.push(' ');
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// An update as `xfeeder update` writes it down; the lock says that it is
    /// being made.
    fn job(dir: &Path, job: &Job, runs: bool) -> Option<std::fs::File> {
        use std::os::fd::AsRawFd as _;
        let dir = dir.join("updates");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("job.json"), serde_json::to_vec(job).unwrap()).unwrap();
        let lock = std::fs::File::create(dir.join("lock")).unwrap();
        runs.then(|| {
            assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
            lock
        })
    }

    #[tokio::test]
    async fn the_branch_is_one_press_away() {
        let (dir, server) = folder("update-branch", &json!({ "channels": {} }));
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[]).await;
        assert!(page.contains("aria-pressed=\"true\"><b>Main</b>"), "{page}");
        let rev = |page: &str| {
            let rest = page.split("name=\"rev\" value=\"").nth(1).unwrap();
            rest.split('"').next().unwrap().to_string()
        };
        let (to, page) = press(
            &server,
            "/settings/update/branch",
            &[("rev", &rev(&page)), ("to", "Beta")],
        )
        .await;
        assert!(to.starts_with(PAGE), "{to}");
        assert!(page.contains("aria-pressed=\"true\"><b>Beta</b>"), "{page}");
        assert_eq!(saved(&dir)["Settings"]["UpdateBranch"], json!("Beta"));
        let (_, page) = press(
            &server,
            "/settings/update/branch",
            &[("rev", &rev(&page)), ("to", "Main")],
        )
        .await;
        assert!(page.contains("aria-pressed=\"true\"><b>Main</b>"), "{page}");
        assert_eq!(saved(&dir)["Settings"]["UpdateBranch"], Value::Null);
        let (_, _, settings) = call(&server, Method::GET, "/settings", "", &[POLISH]).await;
        assert!(settings.contains("Aktualizacja"), "{settings}");
    }

    #[tokio::test]
    async fn how_far_an_update_is() {
        let (dir, server) = folder("update-job", &json!({ "channels": {} }));
        let mut now = Job {
            branch: Branch::Beta,
            step: Step::Compile,
            done: 12,
            of: 188,
            began: chrono::Utc::now().timestamp_millis() - 61_000,
            ..Job::default()
        };
        let lock = job(&dir, &now, true);
        let (_, headers, page) = call(&server, Method::GET, PAGE, "", &[]).await;
        assert_eq!(headers["refresh"], "2");
        let said = text(&page);
        assert!(said.contains("Compiling: part 12 of 188"), "{said}");
        assert!(said.contains("Begun minute ago") || said.contains("Begun 1 minute ago"));
        assert!(page.contains("/settings/update/stop"), "{page}");
        // The last part is the longest, and so many there may not be.
        now.done = 180;
        drop(lock);
        let lock = job(&dir, &now, true);
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[POLISH]).await;
        assert!(text(&page).contains("ostatnią część"), "{page}");
        (now.branch, now.step) = (Branch::Main, Step::Fetch);
        (now.done, now.of) = (1_500_000, 5_438_000);
        drop(lock);
        let lock = job(&dir, &now, true);
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[POLISH]).await;
        let said = text(&page);
        assert!(said.contains("Pobieram program: 1,5 z 5,4 MB"), "{said}");
        assert!(!said.contains("ompiluj"), "{said}");
        let (_, _, settings) = call(&server, Method::GET, "/settings", "", &[POLISH]).await;
        assert!(settings.contains("właśnie trwa"), "{settings}");
        // It ended on the way, by somebody's wish or without.
        drop(lock);
        let (_, headers, page) = call(&server, Method::GET, PAGE, "", &[]).await;
        assert!(!headers.contains_key("refresh"));
        assert!(text(&page).contains("broke off on its way"), "{page}");
        let (_, page) = press(&server, "/settings/update/stop", &[]).await;
        assert!(text(&page).contains("The update was stopped."), "{page}");
        // It is there, and runs.
        now.step = Step::Done;
        now.build = Build::own();
        now.ended = chrono::Utc::now().timestamp_millis();
        job(&dir, &now, false);
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[]).await;
        let said = text(&page);
        assert!(said.contains("Done. This is XFeeder"), "{said}");
        assert!(!said.contains("You have"), "{said}");
        // (Some other day it is no news.)
        now.ended -= 7_200_000;
        job(&dir, &now, false);
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[]).await;
        let said = text(&page);
        assert!(said.contains("You have XFeeder") && !said.contains("Done."));
    }

    #[tokio::test]
    async fn what_went_wrong_and_what_to_do() {
        let (dir, server) = folder("update-wrong", &json!({ "channels": {} }));
        for kind in ALL {
            let wrong = Job {
                problem: Some(Problem {
                    kind,
                    detail: "the words of <a program>".into(),
                }),
                ..Job::default()
            };
            job(&dir, &wrong, false);
            for language in [("accept-language", "en"), POLISH] {
                let (_, _, page) = call(&server, Method::GET, PAGE, "", &[language]).await;
                assert!(page.contains("class=\"said wrong\""), "{kind:?}: {page}");
                assert!(page.contains("the words of &lt;a program&gt;"), "{kind:?}");
            }
            let (english, polish) = (Say(Lang::En), Say(Lang::Pl));
            assert_ne!(problem_text(english, kind), problem_text(polish, kind));
        }
        let failed = json!({ "build": build("9.9.9", "1234567"), "role": "worker", "why": null });
        std::fs::write(dir.join("updates/failed.json"), failed.to_string()).unwrap();
        let (_, _, page) = call(&server, Method::GET, PAGE, "", &[ORIGIN]).await;
        let said = text(&page);
        assert!(said.contains("XFeeder 9.9.9 (1234567) ended"), "{said}");
        // Another image is another version, and off is off.
        for (value, says) in [("docker", "docker compose pull"), ("off", "are off")] {
            std::fs::write(dir.join(".env"), format!("XFEEDER_UPDATES={value}\n")).unwrap();
            let (_, _, page) = call(&server, Method::GET, PAGE, "", &[]).await;
            assert!(page.contains(says) && !page.contains("/start\""), "{page}");
        }
    }

    #[test]
    fn what_there_is() {
        let mut news = News {
            branch: Branch::Main,
            build: build("99.0.0", "1234567"),
            name: "99 - Spring".into(),
            at: "2027-01-01T02:00:00Z".into(),
            link: "https://github.com/yhymid/XFeeder/releases/tag/99".into(),
            changes: (1..=11).map(|n| format!("Change <{n}>")).collect(),
            ahead: None,
            same: false,
            older: false,
            unfit: None,
            file: String::new(),
            sha256: None,
        };
        let lacks = Problem {
            kind: Kind::C,
            detail: "there is no cc".into(),
        };
        let given_up = build("99.0.0", "1234567");
        let offer = |news: &News, obstacle: Option<&Problem>, failed: Option<&Build>| {
            let said = Said {
                at: Instant::now(),
                branch: news.branch,
                news: Ok(news.clone()),
            };
            let offer = Offer {
                say: Say(Lang::En),
                said: &said,
                obstacle,
                failed,
                rev: "",
            };
            let page = offer.show();
            (text(&format!("<main>{page}")), page)
        };
        let page = |news: &News| offer(news, None, None);
        let (said, html) = page(&news);
        assert!(
            said.contains("There is a newer release 99 - Spring"),
            "{said}"
        );
        assert!(said.contains("Update to 99.0.0"), "{said}");
        assert!(said.contains("Change &lt;5&gt; and more: 6"), "{said}");
        assert!(html.contains("button main"), "{html}");
        // What was given up here, and what cannot be done here.
        let (said, html) = offer(&news, None, Some(&given_up));
        assert!(said.contains("Try it again") && !html.contains("button main"));
        let (said, html) = offer(&news, Some(&lacks), None);
        assert!(said.contains("no compiler for C") && !html.contains("/start"));
        // Back from Beta to an older release: possible, and not recommended.
        news.build.version = "3.2.0".into();
        let (said, _) = page(&news);
        assert!(said.contains("Change to this release"), "{said}");
        news.unfit = Some(Unfit::TooOld);
        let (said, html) = page(&news);
        assert!(said.contains("cannot update itself yet"), "{said}");
        assert!(!html.contains("/start"), "{html}");
        news.unfit = Some(Unfit::OtherComputer);
        assert!(page(&news).0.contains("Beta can be used"));
        (news.unfit, news.same) = (None, true);
        assert!(page(&news).0.contains("It is the newest release."));
        // Beta: how many changes, and nothing when this one is newer.
        (news.branch, news.same) = (Branch::Beta, false);
        news.ahead = Some(11);
        let (said, _) = page(&news);
        assert!(said.contains("11 new changes"), "{said}");
        news.ahead = Some(41);
        assert!(page(&news).0.contains("and more: 36"));
        news.older = true;
        let (said, html) = page(&news);
        assert!(said.contains("newer than the last change"), "{said}");
        assert!(!html.contains("/start"), "{html}");
        let silent = Said {
            at: Instant::now(),
            branch: Branch::Main,
            news: Err("HTTP 403".into()),
        };
        let offer = Offer {
            say: Say(Lang::Pl),
            said: &silent,
            obstacle: None,
            failed: None,
            rev: "",
        };
        assert!(offer.show().contains("GitHub teraz nie odpowiada"));
    }
}
