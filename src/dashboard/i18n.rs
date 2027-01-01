//! Dashboard language (English / Polish).
//!
//! Pages are rendered in English. With the `xf_lang=pl` cookie (set by
//! `/lang?to=pl`), the finished HTML is translated in one pass: whole text
//! nodes and the `placeholder`, `title` and `aria-label` attributes are
//! looked up in [`EXACT`], then in the [`rules`] for texts with numbers or
//! names. Anything else (channel names, feed titles, URLs, config JSON in
//! `<textarea>`, `<pre>` and `<code>`) is left exactly as it was.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::http::{HeaderMap, header};
use regex::Regex;

use super::ui::esc;

pub(super) const COOKIE: &str = "xf_lang";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lang {
    En,
    Pl,
}

impl Lang {
    pub(super) fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Pl => "pl",
        }
    }
}

pub(super) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_string())
}

/// The language that was chosen here, otherwise that of the browser.
pub(super) fn from_headers(headers: &HeaderMap) -> Lang {
    let polish = match cookie(headers, COOKIE) {
        Some(chosen) => chosen == "pl",
        None => {
            let wanted = headers.get(header::ACCEPT_LANGUAGE);
            let wanted = wanted.and_then(|v| v.to_str().ok()).unwrap_or("");
            // ("pl-PL,pl;q=0.9,en-US;q=0.8": the first is the one they read.)
            wanted.trim_start().to_ascii_lowercase().starts_with("pl")
        }
    };
    if polish { Lang::Pl } else { Lang::En }
}

/// Where `/lang` may send the browser back to: a path on this dashboard.
pub(super) fn safe_back(back: &str) -> &str {
    let ok = back.starts_with('/')
        && !back.starts_with("//")
        && !back.contains('\\')
        && !back.chars().any(char::is_control);
    if ok { back } else { "/" }
}

const EXACT: &[(&str, &str)] = &[
    // Navigation, layout
    ("Full settings of channels", "Pełne ustawienia kanałów"),
    (
        "config.json was changed at the same moment. Look at it and save again.",
        "config.json zmienił się w tej samej chwili. Zobacz go i zapisz jeszcze raz.",
    ),
    ("Rebuild posts", "Przebudowa postów"),
    ("Full settings", "Pełne ustawienia"),
    ("Overview", "Przegląd"),
    ("Channels", "Kanały"),
    ("Activity", "Aktywność"),
    ("Diagnostics", "Diagnostyka"),
    ("Settings", "Ustawienia"),
    ("Advanced", "Zaawansowane"),
    ("Log out", "Wyloguj"),
    ("Log in", "Zaloguj"),
    ("Dashboard password", "Hasło do dashboardu"),
    ("Back to the overview", "Wróć do przeglądu"),
    ("Forbidden", "Brak dostępu"),
    ("Not found", "Nie znaleziono"),
    (
        "Form posts are accepted only from this dashboard (same origin).",
        "Formularze są przyjmowane tylko z tego dashboardu (ten sam origin).",
    ),
    // Overview
    ("Worker", "Worker"),
    ("Destinations", "Cele"),
    ("Last 24 h", "Ostatnie 24 h"),
    ("Last activity", "Ostatnia aktywność"),
    ("Delivery cache", "Historia wysyłek"),
    ("remembered entries", "zapamiętanych wpisów"),
    ("Worker control", "Sterowanie workerem"),
    ("Configuration", "Konfiguracja"),
    ("Counters", "Liczniki"),
    ("Durations", "Czasy"),
    ("Stage", "Etap"),
    ("count", "liczba"),
    ("Recent activity", "Ostatnia aktywność"),
    ("All activity →", "Cała aktywność →"),
    ("Turn off", "Wyłącz"),
    ("Start", "Uruchom"),
    ("Stop", "Zatrzymaj"),
    ("Restart", "Restartuj"),
    ("Not running", "Nie działa"),
    ("Not ready", "Niegotowy"),
    (
        "Running (started by the dashboard)",
        "Działa (uruchomiony z dashboardu)",
    ),
    (
        "Running (systemd or another process)",
        "Działa (systemd albo inny proces)",
    ),
    ("Worker metrics unavailable", "Metryki workera niedostępne"),
    (
        "Only a worker started here can be stopped or restarted here; a systemd service is managed with systemctl.",
        "Tylko worker uruchomiony tutaj może być tu zatrzymany albo zrestartowany; usługą systemd zarządza się przez systemctl.",
    ),
    ("Unknown worker action.", "Nieznana akcja workera."),
    ("just now", "przed chwilą"),
    ("unknown", "nieznany"),
    ("healthy", "dobry"),
    ("warning", "ostrzeżenia"),
    // Activity
    ("All", "Wszystko"),
    ("Errors", "Błędy"),
    ("Deliveries", "Wysyłki"),
    ("Fetches", "Pobrania"),
    ("Time", "Czas"),
    ("Event", "Zdarzenie"),
    ("Channel", "Kanał"),
    ("Target", "Cel"),
    ("Status", "Status"),
    ("Duration", "Czas trwania"),
    ("Items", "Wpisy"),
    ("Error", "Błąd"),
    (
        "No activity recorded yet (the worker writes it while running).",
        "Nie zapisano jeszcze aktywności (worker zapisuje ją w trakcie działania).",
    ),
    ("No events.", "Brak zdarzeń."),
    ("Sent in the last 24 h:", "Wysłane w ostatnich 24 h:"),
    ("· errors:", "· błędy:"),
    ("· last event:", "· ostatnie zdarzenie:"),
    ("· observed since", "· obserwowane od"),
    // Channels list and form
    ("Add channel", "Dodaj kanał"),
    ("New channel", "Nowy kanał"),
    ("Edit channel", "Edytuj kanał"),
    ("Edit", "Edytuj"),
    ("Duplicate", "Duplikuj"),
    ("Pause", "Wstrzymaj"),
    ("Resume", "Wznów"),
    ("Paused", "Wstrzymany"),
    (
        "Channel paused: nothing is fetched or posted until you resume it.",
        "Kanał wstrzymany: nic nie jest pobierane ani wysyłane, dopóki go nie wznowisz.",
    ),
    (
        "Channel resumed: it is checked within a minute.",
        "Kanał wznowiony: zostanie sprawdzony w ciągu minuty.",
    ),
    (
        "This channel is paused: nothing is fetched or posted. When it goes on, it posts what its feeds still list and it has not posted yet.",
        "Ten kanał jest wstrzymany: nic nie jest pobierane ani wysyłane. Po wznowieniu wyśle to, co jego feedy jeszcze wymieniają, a czego nie wysłał.",
    ),
    ("Delete", "Usuń"),
    ("Delete channel", "Usuń kanał"),
    ("Cancel", "Anuluj"),
    ("Save", "Zapisz"),
    ("Save channel", "Zapisz kanał"),
    ("Discard changes", "Odrzuć zmiany"),
    ("Name", "Nazwa"),
    ("Group", "Grupa"),
    ("Sources", "Źródła"),
    ("Destination", "Cel"),
    ("Schedule", "Harmonogram"),
    ("Filters", "Filtry"),
    ("Other settings", "Inne ustawienia"),
    ("Feed URLs", "Adresy feedów"),
    ("Webhook URL", "Adres webhooka"),
    ("Thread ID", "ID wątku"),
    ("Discord thread", "Wątek Discorda"),
    ("Check every (minutes)", "Sprawdzaj co (minuty)"),
    ("Check every", "Sprawdzaj co"),
    ("Every", "Co"),
    ("Interval", "Interwał"),
    ("Max entries per run", "Maks. wpisów na obieg"),
    ("Silent posts", "Ciche posty"),
    (
        "Picture from the article page",
        "Obrazek ze strony artykułu",
    ),
    ("Text from the article page", "Tekst ze strony artykułu"),
    ("Long texts unfold", "Długie teksty zwinięte"),
    (
        "Podcast episodes play in Discord",
        "Odcinki podcastów grają na Discordzie",
    ),
    (
        "The post of an entry with a sound file gets a player, in place of a picture and a button.",
        "Post wpisu z plikiem dźwiękowym dostaje odtwarzacz, zamiast obrazka i przycisku.",
    ),
    (
        "On Discord: the beginning is in view, and “Read more” shows the rest.",
        "Na Discordzie: widać początek, a resztę pokaże „Czytaj dalej”.",
    ),
    (
        "As in the channel defaults",
        "Jak w ustawieniach domyślnych kanałów",
    ),
    ("On", "Włączone"),
    ("Off", "Wyłączone"),
    (
        "No push and no sound on Discord and Telegram.",
        "Bez pusha i dźwięku na Discordzie i Telegramie.",
    ),
    (
        "For entries without a picture: the one the article names for link previews.",
        "Dla wpisów bez obrazka: ten, który artykuł podaje do podglądu linków.",
    ),
    (
        "For entries with little text of their own, or only its beginning.",
        "Dla wpisów, które same mają mało tekstu albo tylko jego początek.",
    ),
    (
        "YouTube videos play in Discord",
        "Filmy z YouTube odtwarzane na Discordzie",
    ),
    (
        "With Discord's own player in the post, in place of a picture and a button.",
        "Odtwarzacz Discorda w poście zamiast obrazka i przycisku.",
    ),
    (
        "Only for entries with little text",
        "Tylko dla wpisów z małą ilością tekstu",
    ),
    ("One message from", "Jedna wiadomość od"),
    ("Language of the posts", "Język postów"),
    ("English", "angielski"),
    ("Polish", "polski"),
    (
        "XFeeder's own words in posts: “Open”, “until”, “Free now”.",
        "Słowa samego XFeedera w postach: „Otwórz”, „do”, „Za darmo”.",
    ),
    (
        "Language of what comes from Steam",
        "Język tego, co przychodzi ze Steama",
    ),
    (
        "As the posts; news as their addresses say",
        "Jak posty, a newsy tak, jak mówią ich adresy",
    ),
    (
        "Names and texts of games and their news, where the studio translates them. Nothing is posted again.",
        "Nazwy i opisy gier oraz ich newsy tam, gdzie studio je tłumaczy. Nic nie idzie drugi raz.",
    ),
    (
        "Settings.GiveawayEnds: how many hours before its end a free game is posted once more, e.g. 3 (at most 168).",
        "Settings.GiveawayEnds: ile godzin przed końcem darmowa gra jest wysyłana jeszcze raz, np. 3 (najwyżej 168).",
    ),
    (
        "Settings.Language: posts are in \"en\" (English) or \"pl\" (Polish).",
        "Settings.Language: posty są w \"en\" (po angielsku) albo \"pl\" (po polsku).",
    ),
    ("Name of the sender", "Nazwa nadawcy"),
    (
        "Over the posts instead of the webhook's name (optional). {site}, {author} and {subject} are those of the entry.",
        "Nad postami zamiast nazwy webhooka (opcjonalnie). {site}, {author} i {subject} to strona, autor i temat wpisu.",
    ),
    ("Picture of the sender", "Obrazek nadawcy"),
    (
        "Address of an image, next to that name (optional). {site} is the entry's.",
        "Adres obrazka obok tej nazwy (opcjonalnie). {site} to strona wpisu.",
    ),
    (
        "That many new entries of a feed at once are one message that lists them. Empty = a post for each.",
        "Tyle nowych wpisów feedu naraz idzie jedną wiadomością z ich listą. Puste = osobny post na każdy wpis.",
    ),
    ("One message at", "Jedna wiadomość o"),
    (
        "Everything new as one list at these times, like 08:00, 18:00 or Fri 18:00. Empty = posts at once.",
        "Wszystko nowe jedną listą o tych godzinach, na przykład 08:00, 18:00 albo Fri 18:00. Puste = posty od razu.",
    ),
    (
        "“One message at” takes times like 18:00 or Fri 18:00.",
        "„Jedna wiadomość o” przyjmuje godziny jak 18:00 albo Fri 18:00.",
    ),
    ("Quiet hours", "Godziny ciszy"),
    ("From", "Od"),
    ("To", "Do"),
    ("In these hours", "W tych godzinach"),
    ("Posts wait for the end", "Posty czekają do końca"),
    (
        "Posts wait, then come as one list",
        "Posty czekają, potem idą jedną listą",
    ),
    ("Posts come without a sound", "Posty przychodzą bez dźwięku"),
    (
        "Both times empty = no quiet hours.",
        "Obie godziny puste = bez godzin ciszy.",
    ),
    ("Feeds in these hours", "Feedy w tych godzinach"),
    ("Are checked when they end", "Są sprawdzane po ich końcu"),
    (
        "Are checked, so that nothing is missed",
        "Są sprawdzane, żeby nic nie przepadło",
    ),
    (
        "A feed with few entries drops some by the morning. Not for posts without a sound.",
        "Feed z małą liczbą wpisów gubi część z nich do rana. Nie dotyczy postów bez dźwięku.",
    ),
    ("UTC offset", "Przesunięcie UTC"),
    (
        "Like +01:00. Empty = the server's local time.",
        "Na przykład +01:00. Puste = czas lokalny serwera.",
    ),
    (
        "Quiet hours need two different times (HH:MM) and, if set, a UTC offset like +01:00.",
        "Godziny ciszy potrzebują dwóch różnych godzin (GG:MM) i, jeśli jest podane, przesunięcia UTC jak +01:00.",
    ),
    ("Posts and feeds", "Posty i feedy"),
    (
        "Take pictures Discord could not load out of the post",
        "Wyjmuj z posta obrazki, których Discord nie wczytał",
    ),
    (
        "Leave out lines and links that only lead back to the article",
        "Pomijaj wiersze i linki, które tylko prowadzą z powrotem do artykułu",
    ),
    (
        "An empty line between the paragraphs of an article",
        "Pusta linia między akapitami artykułu",
    ),
    (
        "Name the game or the repository a post is about",
        "Podawaj grę albo repozytorium, których dotyczy post",
    ),
    (
        "Where a site refuses the browser's name, ask once more as XFeeder",
        "Gdy strona odmawia przeglądarce, zapytaj jeszcze raz jako XFeeder",
    ),
    (
        "Find the feed of a web page, and read it without the page",
        "Znajdź feed strony internetowej i czytaj go bez pobierania strony",
    ),
    (
        "Know a feed's entries again when the site changes their addresses",
        "Rozpoznawaj wpisy feedu, gdy strona zmieni ich adresy",
    ),
    (
        "Leave out old entries that come in when a feed gets longer",
        "Pomijaj stare wpisy, które dochodzą, gdy feed się wydłuży",
    ),
    (
        "Post an entry once when two feeds of a channel have it",
        "Wysyłaj wpis raz, gdy mają go dwa feedy jednego kanału",
    ),
    (
        "Post an announced free game again when it can be claimed",
        "Wyślij zapowiedzianą darmową grę jeszcze raz, gdy można ją odebrać",
    ),
    (
        "Post a free game and a sale on Steam in the second they begin",
        "Wysyłaj darmową grę i wyprzedaż na Steamie w tej sekundzie, w której się zaczynają",
    ),
    (
        "Play an entry's video in its Discord post",
        "Odtwarzaj film wpisu w poście na Discordzie",
    ),
    (
        "Blur pictures that a feed marks as adult until somebody presses them",
        "Rozmyj obrazki, które feed oznacza jako dla dorosłych, aż ktoś je naciśnie",
    ),
    (
        "Leave a feed alone for some hours when XFeeder itself stopped at it",
        "Pomiń na kilka godzin feed, przy którym zatrzymał się sam XFeeder",
    ),
    (
        "Note each post before it goes out, so that a crash cannot repeat it",
        "Zapisuj każdy post, zanim wyjdzie, żeby awaria nie mogła go powtórzyć",
    ),
    (
        "Look sooner whether a feed that was down for hours is back",
        "Sprawdzaj szybciej, czy feed po kilku godzinach awarii wrócił",
    ),
    (
        "Check right after the full and half hours at which a feed publishes",
        "Sprawdzaj zaraz po pełnych godzinach i połówkach, o których feed publikuje",
    ),
    (
        "Go on with the other channels while one waits for a slow site",
        "Sprawdzaj inne kanały, gdy jeden czeka na powolną stronę",
    ),
    (
        "Ask for a feed of several channels once",
        "Pytaj raz o feed kilku kanałów",
    ),
    (
        "Post again when no answer came (it can then be there twice)",
        "Wysyłaj ponownie, gdy nie przyszła odpowiedź (post może wtedy być dwa razy)",
    ),
    ("Max/run", "Maks./obieg"),
    ("First-run send", "Wysyłka przy pierwszym sprawdzeniu"),
    ("Include (any of)", "Uwzględnij (dowolne z)"),
    ("Exclude", "Wyklucz"),
    ("Fields", "Pola"),
    ("Case-sensitive", "Rozróżniaj wielkość liter"),
    ("Show the words that were found", "Pokaż znalezione słowa"),
    (
        "Skip offers that are over",
        "Pomijaj oferty, które się skończyły",
    ),
    ("Max age (hours)", "Maks. wiek (godziny)"),
    ("Max price", "Maks. cena"),
    ("Min discount (%)", "Min. zniżka (%)"),
    ("Discord", "Discord"),
    ("Discord + Telegram", "Discord + Telegram"),
    ("Export OPML", "Eksportuj OPML"),
    (
        "Every channel's feeds as one file, a folder per channel.",
        "Feedy wszystkich kanałów w jednym pliku, folder na kanał.",
    ),
    (
        "Add the feeds of an OPML file to",
        "Dodaj feedy z pliku OPML do",
    ),
    ("OPML text", "Tekst OPML"),
    (
        "Feeds the channel already has are skipped. Like saving the channel, adding feeds keeps its delivery history.",
        "Feedy, które kanał już ma, są pomijane. Tak jak przy zapisie kanału, dodanie feedów zachowuje jego historię wysyłek.",
    ),
    ("Add feeds", "Dodaj feedy"),
    (
        "This is not an OPML file (no <opml> element).",
        "To nie jest plik OPML (brak elementu <opml>).",
    ),
    (
        "The OPML text is too long (at most 2 MB).",
        "Tekst OPML jest za długi (najwyżej 2 MB).",
    ),
    ("Telegram", "Telegram"),
    (
        "One URL per line: RSS, Atom, JSON Feed, YouTube or a web page with a feed link.",
        "Jeden adres na linię: RSS, Atom, JSON Feed, YouTube albo strona z linkiem do feedu.",
    ),
    (
        "A thread or forum post to write into (optional). In a forum channel without it each post opens its own.",
        "Wątek albo post na forum, do którego pisać (opcjonalnie). Bez niego na kanale-forum każdy post otwiera własny.",
    ),
    ("Forum tags", "Tagi na forum"),
    (
        "IDs of the tags such posts get, at most five, with commas (optional).",
        "ID tagów, które dostają takie posty, najwyżej pięć, po przecinku (opcjonalnie).",
    ),
    ("Empty = default (30).", "Puste = domyślnie (30)."),
    ("Empty = default (5).", "Puste = domyślnie (5)."),
    (
        "Newest N entries posted when a feed is first seen. Empty = global setting.",
        "Tyle najnowszych wpisów idzie przy pierwszym zobaczeniu feedu. Puste = ustawienie globalne.",
    ),
    (
        "Newest N entries posted when a feed is first seen. Empty = 0.",
        "Tyle najnowszych wpisów idzie przy pierwszym zobaczeniu feedu. Puste = 0.",
    ),
    (
        "One phrase per line; /regex/ allowed. Empty = everything.",
        "Jedna fraza na linię; można /regex/. Puste = wszystko.",
    ),
    (
        "One phrase per line; /regex/ allowed.",
        "Jedna fraza na linię; można /regex/.",
    ),
    (
        "Comma-separated, e.g. title, contentSnippet. Empty = title and summary.",
        "Po przecinku, np. title, contentSnippet. Puste = tytuł i opis.",
    ),
    (
        "Skip older entries. Empty = no limit.",
        "Pomijaj starsze wpisy. Puste = bez limitu.",
    ),
    (
        "Skip what says it costs more, in its own currency. Empty = no limit.",
        "Pomijaj to, co podaje wyższą cenę, w swojej walucie. Puste = bez limitu.",
    ),
    (
        "Skip what says it is less off. Empty = no limit.",
        "Pomijaj to, co podaje mniejszą zniżkę. Puste = bez limitu.",
    ),
    (
        "Existing group, or a new one starting with “channels”.",
        "Istniejąca grupa albo nowa, zaczynająca się od „channels”.",
    ),
    (
        "Used only in named groups (JSON objects); array groups number channels automatically.",
        "Używane tylko w grupach z nazwami (obiekty JSON); w grupach-listach kanały są numerowane automatycznie.",
    ),
    (
        "Remaining channel keys (Telegram, Discord, Scrapling, ...) as a JSON object. Kept as is.",
        "Pozostałe klucze kanału (Telegram, Discord, Scrapling, ...) jako obiekt JSON. Zostają bez zmian.",
    ),
    (
        "Or ${ENV_NAME} to read it from .env.",
        "Albo ${ENV_NAME}, żeby wziąć wartość z .env.",
    ),
    ("to read it from .env.", ", żeby wziąć wartość z .env."),
    (
        "This config uses schema v2. Channels are listed read-only; edit them in",
        "Ten config używa schematu v2. Kanały są tylko do odczytu; edytuj je w zakładce",
    ),
    (
        "Schema v2: edit channels in Advanced.",
        "Schemat v2: edytuj kanały w zakładce Zaawansowane.",
    ),
    ("Channel saved.", "Kanał zapisany."),
    ("Channel deleted.", "Kanał usunięty."),
    (
        "Channel duplicated (added at the end of its group).",
        "Kanał zduplikowany (dodany na końcu swojej grupy).",
    ),
    (
        "Channel not found (the config may have changed).",
        "Nie znaleziono kanału (config mógł się zmienić).",
    ),
    ("Channel not found.", "Nie znaleziono kanału."),
    (
        "The channel no longer exists.",
        "Ten kanał już nie istnieje.",
    ),
    (
        "Add at least one source URL.",
        "Dodaj co najmniej jeden adres źródła.",
    ),
    (
        "Enter a name: this group stores channels by name.",
        "Wpisz nazwę: ta grupa przechowuje kanały według nazw.",
    ),
    (
        "New groups must be named “channels…” (for example channels2).",
        "Nowe grupy muszą się nazywać „channels…” (na przykład channels2).",
    ),
    (
        "Filters are set both in the form and in “Other settings”.",
        "Filtry są ustawione i w formularzu, i w „Inne ustawienia”.",
    ),
    (
        "“Other settings” must be a JSON object",
        "„Inne ustawienia” muszą być obiektem JSON",
    ),
    (
        "Not saved, configuration errors:",
        "Nie zapisano, błędy konfiguracji:",
    ),
    ("Warnings:", "Ostrzeżenia:"),
    (
        "Tick “Save despite warnings” to save anyway.",
        "Zaznacz „Zapisz mimo ostrzeżeń”, żeby zapisać mimo to.",
    ),
    ("Save despite warnings", "Zapisz mimo ostrzeżeń"),
    (
        "The configuration changed on disk since this page was opened. Reload and try again.",
        "Konfiguracja zmieniła się na dysku od otwarcia tej strony. Odśwież i spróbuj ponownie.",
    ),
    (
        "config.json is not valid JSON.",
        "config.json nie jest poprawnym JSON-em.",
    ),
    (
        "config.json is not valid JSON; fix it in Advanced.",
        "config.json nie jest poprawnym JSON-em; popraw go w zakładce Zaawansowane.",
    ),
    // Diagnostics
    ("Diagnostics recorder", "Rejestrator diagnostyki"),
    (
        "No diagnostics files yet.",
        "Nie ma jeszcze plików diagnostyki.",
    ),
    ("Recorder:", "Rejestrator:"),
    ("enabled", "włączony"),
    ("disabled", "wyłączony"),
    ("· folder", "· folder"),
    (
        ". Enable or tune it in",
        ". Włączysz go albo dostosujesz w zakładce",
    ),
    (
        "; the worker must be restarted to apply.",
        "; po zmianie trzeba zrestartować workera.",
    ),
    (
        "Records every event, timing and log line to",
        "Zapisuje każde zdarzenie, czas i linię logu do",
    ),
    (
        "and writes a latency report. Applied after a worker restart.",
        "i tworzy raport opóźnień. Działa po restarcie workera.",
    ),
    ("Files", "Pliki"),
    (
        "Newest 300 events first (one JSON object per line). The full file is on the server.",
        "Najpierw 300 najnowszych zdarzeń (jeden obiekt JSON na linię). Pełny plik jest na serwerze.",
    ),
    // Settings
    ("General", "Ogólne"),
    ("Network", "Sieć"),
    ("Secrets (.env)", "Sekrety (.env)"),
    (
        "Write log files (Logs)",
        "Zapisuj zwykłe informacje w logu (Logs)",
    ),
    (
        "Expert diagnostics on stdout (DebugExpert)",
        "Szczegółowa diagnostyka na stdout (DebugExpert)",
    ),
    (
        "Channels processed at once",
        "Kanały sprawdzane jednocześnie",
    ),
    (
        "Feeds of a channel read at once",
        "Feedy jednego kanału czytane naraz",
    ),
    (
        "1–16. Empty = 4, 1 = one after another.",
        "1–16. Puste = 4, 1 = jeden po drugim.",
    ),
    (
        "First-run send (global)",
        "Wysyłka przy pierwszym sprawdzeniu (globalnie)",
    ),
    ("Keep files (days)", "Trzymaj pliki (dni)"),
    (
        "Max file size per day (MB)",
        "Maks. rozmiar pliku na dzień (MB)",
    ),
    ("Report every (minutes)", "Raport co (minuty)"),
    ("Enabled", "Włączone"),
    ("Bandwidth profile", "Profil łącza"),
    ("Download limit (Mbps)", "Limit pobierania (Mbps)"),
    ("Upload limit (Mbps)", "Limit wysyłania (Mbps)"),
    ("custom profile only", "tylko z profilem custom"),
    ("Network-friendly mode", "Tryb oszczędny dla sieci"),
    ("Max parallel requests", "Maks. równoległych zapytań"),
    (
        "Max parallel browser fetches",
        "Maks. równoległych pobrań przeglądarką",
    ),
    (
        "Browser resource saving",
        "Oszczędzanie zasobów przeglądarki",
    ),
    ("Connect timeout (ms)", "Limit czasu połączenia (ms)"),
    ("Idle timeout (ms)", "Limit ciszy (ms)"),
    ("Request deadline (ms)", "Limit całego zapytania (ms)"),
    ("Shutdown grace (ms)", "Czas na zamknięcie (ms)"),
    ("Outbound policy", "Polityka połączeń wychodzących"),
    (
        "public-only blocks private and local addresses.",
        "public-only blokuje adresy prywatne i lokalne.",
    ),
    (
        "Max response size (bytes)",
        "Maks. rozmiar odpowiedzi (bajty)",
    ),
    (
        "Max entries read of a feed",
        "Ile wpisów feedu najwyżej czytać",
    ),
    ("Save network settings", "Zapisz ustawienia sieci"),
    ("Settings saved.", "Ustawienia zapisane."),
    ("Network settings saved.", "Ustawienia sieci zapisane."),
    (
        "The current network section is invalid.",
        "Obecna sekcja network jest niepoprawna.",
    ),
    (
        "Channels processed at once must be 1–8.",
        "Liczba kanałów sprawdzanych jednocześnie musi być od 1 do 8.",
    ),
    (
        "Feeds of a channel read at once must be 1–16.",
        "Liczba feedów czytanych naraz musi być od 1 do 16.",
    ),
    (
        "Channels processed at once must be a number 1–8.",
        "Liczba kanałów sprawdzanych jednocześnie musi być liczbą od 1 do 8.",
    ),
    (
        "First-run send must be a whole number.",
        "Wysyłka przy pierwszym sprawdzeniu musi być liczbą całkowitą.",
    ),
    (
        "Values are never shown. Setting one replaces it in .env; the worker reads it on its next cycle.",
        "Wartości nigdy nie są pokazywane. Ustawienie zastępuje wartość w .env; worker wczyta ją w następnym obiegu.",
    ),
    ("Configured", "Ustawiony"),
    ("Missing", "Brak"),
    ("reserved", "zarezerwowany"),
    ("New value", "Nowa wartość"),
    ("Set", "Ustaw"),
    ("default", "domyślnie"),
    (
        "Invalid or reserved secret name.",
        "Niepoprawna albo zarezerwowana nazwa sekretu.",
    ),
    (
        "The secret must be referenced by the config or declared in .env.",
        "Sekret musi być użyty w configu albo zadeklarowany w .env.",
    ),
    (
        ".env changed since this page was opened. Try again.",
        ".env zmienił się od otwarcia tej strony. Spróbuj ponownie.",
    ),
    // Advanced
    (
        "This is the raw config.json. It may contain webhook URLs and tokens: do not share screenshots of this page.",
        "To surowy config.json. Może zawierać adresy webhooków i tokeny: nie udostępniaj zrzutów ekranu tej strony.",
    ),
    ("Validate and save", "Sprawdź i zapisz"),
    ("config.json saved.", "config.json zapisany."),
    (
        "Config root must be a JSON object.",
        "Główny element configu musi być obiektem JSON.",
    ),
    (
        "The root must be a JSON object.",
        "Główny element musi być obiektem JSON.",
    ),
    // Login
    (
        "Invalid dashboard password.",
        "Niepoprawne hasło do dashboardu.",
    ),
    (
        "Too many login attempts. Try again in a minute.",
        "Za dużo prób logowania. Spróbuj ponownie za minutę.",
    ),
    // Language switch
    ("Language", "Język"),
    // Overview upgrade
    (
        "The worker runs as a systemd service (or another process), so it is not controlled from here. Restart it with",
        "Worker działa jako usługa systemd (albo inny proces), więc nie jest sterowany stąd. Restart:",
    ),
    (
        "; configuration changes are picked up without a restart.",
        "; zmiany w konfiguracji działają bez restartu.",
    ),
    ("Since the worker started", "Od startu workera"),
    // Steam builds (steampics://) and Docker worker control
    (
        "Steam builds (steampics://)",
        "Buildy Steama (steampics://)",
    ),
    ("SteamCMD error", "błąd SteamCMD"),
    (
        "live (changes within seconds) + SteamCMD",
        "na żywo (zmiany w kilka sekund) + SteamCMD",
    ),
    (
        "SteamCMD only (live mode not connected)",
        "tylko SteamCMD (tryb na żywo bez połączenia)",
    ),
    ("SteamCMD every few minutes", "SteamCMD co kilka minut"),
    ("Steam does not answer", "Steam nie odpowiada"),
    (
        "live (changes within seconds)",
        "na żywo (zmiany w kilka sekund)",
    ),
    (
        "every few minutes (live mode not connected)",
        "co kilka minut (tryb na żywo bez połączenia)",
    ),
    (
        "Steam is asked every few minutes",
        "Steam jest pytany co kilka minut",
    ),
    ("Steam's last answer", "Ostatnia odpowiedź Steama"),
    ("Games", "Gry"),
    ("Read with", "Odczyt przez"),
    ("anonymous Steam", "anonimowy Steam"),
    ("Without depots", "Bez depotów"),
    (
        "(no builds or branches for these; SteamPics.Tokens may show them)",
        "(dla nich brak buildów i gałęzi; może je pokazać SteamPics.Tokens)",
    ),
    ("Last SteamCMD run", "Ostatni przebieg SteamCMD"),
    ("Last error", "Ostatni błąd"),
    ("Steam login", "Logowanie Steam"),
    ("Live mode", "Tryb na żywo"),
    ("connected", "połączony"),
    ("not connected", "bez połączenia"),
    ("Last poll", "Ostatnie zapytanie"),
    ("Steam change number", "Numer zmiany Steama"),
    (
        "Checks started by live mode",
        "Sprawdzenia uruchomione przez tryb na żywo",
    ),
    (
        "Worker control is off:",
        "Sterowanie workerem jest wyłączone:",
    ),
    (
        ". The worker runs as its own service or container; start, stop and restart it there, for example:",
        ". Worker działa jako osobna usługa lub kontener; uruchamiaj, zatrzymuj i restartuj go tam, np.:",
    ),
    (
        ". Configuration changes are picked up without a restart.",
        ". Zmiany w konfiguracji działają bez restartu.",
    ),
    ("Feed checks", "Sprawdzenia feedów"),
    ("Failed checks", "Nieudane sprawdzenia"),
    ("Unchanged (HTTP 304)", "Bez zmian (HTTP 304)"),
    ("Entries read", "Odczytane wpisy"),
    ("Fetched through the browser", "Pobrane przez przeglądarkę"),
    ("Feed download", "Pobranie feedu"),
    ("Channel round", "Obieg kanału"),
    ("Sending a post", "Wysłanie posta"),
    ("Discord posts", "Posty na Discordzie"),
    ("Telegram posts", "Posty na Telegramie"),
    ("Recent posts", "Ostatnie posty"),
    ("Recent problems", "Ostatnie problemy"),
    ("Entry", "Wpis"),
    ("Feed", "Feed"),
    ("Important", "Ważne"),
    (
        "No posts recorded yet (posts are recorded since version 3.0 beta).",
        "Nie zapisano jeszcze postów (posty są zapisywane od wersji 3.0 beta).",
    ),
    (
        "The previous config is kept as config.json.bak.",
        "Poprzedni config zostaje jako config.json.bak.",
    ),
    (
        "This section is used; it can only be removed in Advanced.",
        "Ta sekcja jest używana; można ją usunąć tylko w zakładce Zaawansowane.",
    ),
    ("(+ SteamDB)", "(+ SteamDB)"),
    ("Checked every", "Sprawdzany co"),
    ("webhook deleted (404)", "webhook usunięty (404)"),
    ("deleted (404)", "usunięty (404)"),
    (
        "recreate it and update the URL",
        "utwórz go ponownie i zaktualizuj adres",
    ),
    ("Webhook", "Webhook"),
    (
        "Entries this channel remembers as already posted, per feed and destination, newest first. “Forget” lets the worker post that entry again if the feed still lists it (within the channel's limits). The worker applies it on its next tick.",
        "Wpisy, które ten kanał pamięta jako już wysłane, według feedu i celu, od najnowszych. „Zapomnij” pozwala workerowi wysłać ten wpis ponownie, jeśli feed nadal go zawiera (w limitach kanału). Worker wykona to w następnym cyklu.",
    ),
    ("Nothing remembered yet.", "Nic jeszcze nie zapamiętano."),
    ("Remembered entry", "Zapamiętany wpis"),
    ("Waiting for the worker", "Czeka na workera"),
    (
        "Nothing remembered for this channel.",
        "Ten kanał nic nie pamięta.",
    ),
    (
        "This entry is not remembered (any more).",
        "Ten wpis nie jest (już) zapamiętany.",
    ),
    (
        "Queued: the worker forgets the entry on its next tick.",
        "W kolejce: worker zapomni wpis w następnym cyklu.",
    ),
    (
        "Queued: the worker checks this channel within 30 s.",
        "W kolejce: worker sprawdzi ten kanał w ciągu 30 s.",
    ),
    (
        "Queued, but the worker is not running: it checks the channel once it starts.",
        "W kolejce, ale worker nie działa: sprawdzi kanał po uruchomieniu.",
    ),
    ("Delivery history", "Historia wysyłek"),
    ("Check now", "Sprawdź teraz"),
    ("Posts, 7 days", "Posty, 7 dni"),
    ("Remembered entries", "Zapamiętane wpisy"),
    ("in cache.json", "w cache.json"),
    ("Newest entry", "Najnowszy wpis"),
    ("Remembered", "Zapamiętane"),
    (
        "All posts of this channel →",
        "Wszystkie posty tego kanału →",
    ),
    ("Posts per day", "Posty dziennie"),
    ("Waits for the next message", "Czeka na następną wiadomość"),
    ("the last one:", "ostatnia:"),
    (
        "Posts per channel, last 7 days",
        "Posty na kanał, ostatnie 7 dni",
    ),
    (
        "No posts in the last 7 days.",
        "Brak postów w ostatnich 7 dniach.",
    ),
    ("All feeds", "Wszystkie feedy"),
    ("Filter", "Filtruj"),
    ("Clear", "Wyczyść"),
    ("System", "System"),
    ("Recorder", "Rejestrator"),
    ("Version", "Wersja"),
    ("Memory", "Pamięć"),
    ("GitHub API", "API GitHuba"),
    ("requests this hour", "zapytań w tej godzinie"),
    ("not running", "nie działa"),
    ("Data file", "Plik danych"),
    ("Size", "Rozmiar"),
    ("Logs", "Logi"),
    ("Search", "Szukaj"),
    ("Lines", "Linie"),
    ("Show", "Pokaż"),
    ("Level", "Poziom"),
    ("Message", "Wiadomość"),
    ("Info", "Info"),
    ("Nothing matches.", "Nic nie pasuje."),
    (
        "The dashboard user needs read access to the journal (group adm or systemd-journal). A worker started from this dashboard logs to its own output instead.",
        "Użytkownik dashboardu potrzebuje dostępu do dziennika (grupa adm albo systemd-journal). Worker uruchomiony z tego dashboardu loguje na swoje wyjście.",
    ),
    (
        "This is the raw .env with every secret in plain text (webhook URLs, tokens, cookies): do not share screenshots of this page.",
        "To surowy .env ze wszystkimi sekretami jawnym tekstem (adresy webhooków, tokeny, ciasteczka): nie udostępniaj zrzutów ekranu tej strony.",
    ),
    ("Save .env", "Zapisz .env"),
    (
        "One NAME=value per line; # starts a comment. The worker picks up changed values on its next cycle. The previous file is kept as .env.bak.",
        "Jedna para NAZWA=wartość na linię; # zaczyna komentarz. Worker wczyta zmienione wartości w następnym obiegu. Poprzedni plik zostaje jako .env.bak.",
    ),
    (
        ".env changed since this page was opened. Copy your changes and try again.",
        ".env zmienił się od otwarcia tej strony. Skopiuj swoje zmiany i spróbuj ponownie.",
    ),
    (".env unchanged.", ".env bez zmian."),
    (
        ".env saved (previous file in .env.bak).",
        ".env zapisany (poprzedni plik w .env.bak).",
    ),
    ("Warning", "Ostrzeżenie"),
    ("Feed check started", "Start sprawdzania feedu"),
    ("Feed checked", "Feed sprawdzony"),
    ("Feed unchanged (304)", "Feed bez zmian (304)"),
    ("Feed check failed", "Sprawdzenie feedu nieudane"),
    ("Post sent", "Post wysłany"),
    ("Post failed", "Wysyłka nieudana"),
    ("Channel round started", "Start obiegu kanału"),
    ("Channel round finished", "Koniec obiegu kanału"),
    ("Channel round failed", "Obieg kanału nieudany"),
    ("Worker started", "Worker uruchomiony"),
    ("Worker stopped", "Worker zatrzymany"),
    ("Config loaded", "Config wczytany"),
    ("Config reloaded", "Config wczytany ponownie"),
    ("Retry scheduled", "Zaplanowano ponowienie"),
    (
        "Saved Cloudflare clearances",
        "Zapisane ciasteczka Cloudflare",
    ),
    (
        "Forgetting one makes the next check of that site use the browser again. The worker notices it without a restart.",
        "Po zapomnieniu następne sprawdzenie tej strony znów użyje przeglądarki. Worker zauważy to bez restartu.",
    ),
    ("Site", "Strona"),
    ("Saved", "Zapisane"),
    ("Valid for", "Ważne jeszcze"),
    ("Forget", "Zapomnij"),
    ("Forget all", "Zapomnij wszystkie"),
    ("Nothing to forget.", "Nie ma czego zapominać."),
    ("Clearance forgotten.", "Ciasteczko zapomniane."),
    (
        "End-to-end latency (publication → Discord)",
        "Opóźnienie od publikacji do Discorda",
    ),
    (
        "Only entries first seen less than 24 h after publication; older ones (first run, outages) are counted as backlog.",
        "Tylko wpisy zobaczone pierwszy raz mniej niż 24 h po publikacji; starsze (pierwsze uruchomienie, awarie) liczą się jako zaległe.",
    ),
    ("Scope", "Zakres"),
    ("All channels", "Wszystkie kanały"),
    ("Where the time goes", "Na co idzie czas"),
    (
        "Detection (published → first fetched by XFeeder)",
        "Wykrycie (publikacja → pierwsze pobranie przez XFeeder)",
    ),
    (
        "Queue (first fetched → sent)",
        "Kolejka (pierwsze pobranie → wysłanie)",
    ),
    ("Discord send (HTTP)", "Wysyłka na Discorda (HTTP)"),
    ("Discord 429 waits", "Czekanie po 429 z Discorda"),
    (
        "HTTP connection-pool/permit wait",
        "Czekanie na połączenie/pozwolenie HTTP",
    ),
    ("Not enough data yet.", "Za mało danych."),
    ("interval", "odstęp"),
    ("runs", "obiegi"),
    ("run p50", "obieg p50"),
    ("run p90", "obieg p90"),
    ("scheduler late p90", "opóźnienie harmonogramu p90"),
    ("sent", "wysłane"),
    ("backlog sent", "wysłane zaległe"),
    ("queue p90", "kolejka p90"),
    ("Feeds", "Feedy"),
    ("fetch p50", "pobranie p50"),
    ("fetch p90", "pobranie p90"),
    ("ok", "ok"),
    ("browser", "przeglądarka"),
    ("avg KB", "śr. KB"),
    ("parse p50", "parsowanie p50"),
    ("detect p50", "wykrycie p50"),
    ("publishes every (median)", "publikuje co (mediana)"),
    ("newest entry age", "wiek najnowszego wpisu"),
    ("yes", "tak"),
    ("no", "nie"),
    ("HTTP by host", "HTTP według hosta"),
    ("Host", "Host"),
    ("time to first byte p50", "czas do pierwszego bajtu p50"),
    ("body download p50", "pobieranie treści p50"),
    ("requests", "zapytania"),
    ("No browser fetches.", "Brak pobrań przez przeglądarkę."),
    ("Resources", "Zasoby"),
    ("Anomalies", "Anomalie"),
    ("Warnings and errors", "Ostrzeżenia i błędy"),
    ("None.", "Brak."),
    ("Event counts", "Liczba zdarzeń"),
    (
        ": an entry waits on average half an interval before the next check.",
        ": wpis czeka średnio pół odstępu do następnego sprawdzenia.",
    ),
    (
        "reduces this roughly to half the new interval.",
        "skraca to mniej więcej do połowy nowego odstępu.",
    ),
    (
        "limits, backoff or 429s after being fetched.",
        "(lub backoff albo 429) po pobraniu.",
    ),
    ("Adaptive polling", "Adaptacyjne sprawdzanie"),
    (
        "Feeds that post often are checked more often (never less often than the channel's “Check every”). Off = every feed is checked at its channel's interval.",
        "Feedy, które często publikują, są sprawdzane częściej (nigdy rzadziej niż „Sprawdzaj co” kanału). Wyłączone = każdy feed jest sprawdzany w odstępie swojego kanału.",
    ),
    (
        "Fastest check (minutes)",
        "Najczęstsze sprawdzanie (minuty)",
    ),
    ("Default 5.", "Domyślnie 5."),
    ("“Fresh” for (hours)", "„Świeży” przez (godziny)"),
    (
        "After a new entry the feed is checked at the fastest rate for this long. Default 6.",
        "Po nowym wpisie feed jest sprawdzany najczęściej przez tyle czasu. Domyślnie 6.",
    ),
    ("Divisor", "Dzielnik"),
    ("Fastest check", "Najczęstsze sprawdzanie"),
    ("“Fresh” for", "„Świeży” przez"),
    ("Window", "Okno"),
    ("Timeout", "Limit czasu"),
    (
        "Interval = average gap between entries ÷ this. Default 8.",
        "Odstęp = średnia przerwa między wpisami ÷ ta liczba. Domyślnie 8.",
    ),
    (
        "Steam + SteamDB in one post",
        "Steam + SteamDB w jednym poście",
    ),
    (
        "A SteamDB patch note and the Steam news about the same update become one post (edited when the second arrives).",
        "Patch note ze SteamDB i news ze Steama o tej samej aktualizacji stają się jednym postem (edytowanym, gdy przyjdzie drugi).",
    ),
    ("Window (hours)", "Okno (godziny)"),
    (
        "Remind of a free game (hours before its end)",
        "Przypomnij o darmowej grze (godzin przed końcem)",
    ),
    ("Remind of a free game", "Przypomnienie o darmowej grze"),
    (
        "It is posted once more, as “Last hours”. Empty: not.",
        "Jest wysyłana jeszcze raz, jako „Ostatnie godziny”. Puste: nie.",
    ),
    (
        "How far apart the two may arrive. 1–72, default 12.",
        "Jak daleko od siebie mogą przyjść. 1–72, domyślnie 12.",
    ),
    ("Cloudflare", "Cloudflare"),
    (
        "Reuse the Cloudflare clearance (ReuseClearance)",
        "Używaj ponownie ciasteczka Cloudflare (ReuseClearance)",
    ),
    (
        "Reuses a solved Cloudflare clearance for plain requests until it expires, so the browser is started less often. Temporary mechanism.",
        "Rozwiązane ciasteczko Cloudflare służy zwykłym zapytaniom aż do wygaśnięcia, więc przeglądarka startuje rzadziej. Mechanizm tymczasowy.",
    ),
    (
        "Telegram (defaults for all channels)",
        "Telegram (domyślne dla wszystkich kanałów)",
    ),
    ("Bot token", "Token bota"),
    (
        "Use ${NAME} and set the value under Secrets (.env) below.",
        "Wpisz ${NAZWA} i ustaw wartość niżej w Sekretach (.env).",
    ),
    (
        "A token is written directly in config.json; empty keeps it. Better: ${NAME} with the value in .env.",
        "Token jest wpisany wprost w config.json; puste pole go zostawia. Lepiej: ${NAZWA} z wartością w .env.",
    ),
    ("Chat ID", "ID czatu"),
    ("Or ${NAME}.", "Albo ${NAZWA}."),
    ("Topic (message thread) ID", "ID tematu (wątku)"),
    ("Optional.", "Opcjonalne."),
    ("Send the image as a photo", "Wysyłaj obrazek jako zdjęcie"),
    ("Turn off link previews", "Wyłącz podgląd linków"),
    (
        "Long posts in several messages",
        "Długie posty w kilku wiadomościach",
    ),
    (
        "Several pictures as one album",
        "Kilka obrazków jako jeden album",
    ),
    ("Timeout (ms)", "Limit czasu (ms)"),
    ("Empty = 15000.", "Puste = 15000."),
    (
        "This config uses schema v2; edit it in Advanced.",
        "Ten config używa schematu v2; edytuj go w zakładce Zaawansowane.",
    ),
    (
        "Topic ID must be a whole number.",
        "ID tematu musi być liczbą całkowitą.",
    ),
    ("Posts", "Posty"),
    ("All posts →", "Wszystkie posty →"),
    ("Feeds with problems", "Feedy z problemami"),
    ("Failures in a row", "Błędy z rzędu"),
    ("Disabled", "Wyłączony"),
    (
        "Retried at the next check",
        "Ponowiony przy następnym sprawdzeniu",
    ),
    (
        "Fetched at every check",
        "Pobierany przy każdym sprawdzeniu",
    ),
    ("Fetch again", "Pobieraj znowu"),
    (
        "A web page; no feed was found for it",
        "Strona internetowa; nie znaleziono jej feedu",
    ),
    (
        "Put the address of a feed in its place, or read the page with Settings.HtmlLists.",
        "Wpisz zamiast niej adres feedu albo czytaj stronę przez Settings.HtmlLists.",
    ),
    (
        "This is a web page; the feed read for it:",
        "To strona internetowa; czytany jest jej feed:",
    ),
    ("named by the page", "wskazany przez stronę"),
    (
        "found by searching the page and the site",
        "znaleziony na stronie albo w serwisie",
    ),
    ("Now", "Teraz"),
    (
        "Queued: the worker fetches this feed again from its next check.",
        "W kolejce: worker pobierze ten feed znowu od następnego sprawdzenia.",
    ),
    (
        "Queued, but the worker is not running: it fetches the feed again once it starts.",
        "W kolejce, ale worker nie działa: pobierze feed znowu po starcie.",
    ),
    ("Last failure", "Ostatni błąd"),
    ("Last success", "Ostatni sukces"),
    ("Last success after a failure", "Ostatni sukces po błędzie"),
    ("Feed details and test", "Szczegóły i test feedów"),
    ("Test now", "Testuj teraz"),
    (
        "Downloads the feed now, as the worker would (browser, solver and proxy included). Nothing is sent or saved.",
        "Pobiera feed teraz, tak jak worker (razem z przeglądarką, solverem i proxy). Nic nie jest wysyłane ani zapisywane.",
    ),
    (
        "Not used by any channel.",
        "Nie jest używany przez żaden kanał.",
    ),
    ("Why", "Dlaczego"),
    ("State", "Stan"),
    ("Browser (Scrapling)", "Przeglądarka (Scrapling)"),
    (
        "Saved Cloudflare clearance",
        "Zapisane ciasteczko Cloudflare",
    ),
    ("ETag / Last-Modified", "ETag / Last-Modified"),
    (
        "always (PerUrlConfig enabled)",
        "zawsze (PerUrlConfig enabled)",
    ),
    (
        "only when blocked (PerUrlConfig fallback)",
        "tylko przy blokadzie (PerUrlConfig fallback)",
    ),
    ("never (PerUrlConfig)", "nigdy (PerUrlConfig)"),
    ("never", "nigdy"),
    (
        "only when blocked (AutoFallback)",
        "tylko przy blokadzie (AutoFallback)",
    ),
    ("none", "brak"),
    ("Last saved entries", "Ostatnie zapisane wpisy"),
    ("No entries saved yet.", "Nie zapisano jeszcze wpisów."),
    ("Date", "Data"),
    ("Author", "Autor"),
    ("Image", "Obrazek"),
    ("image", "obrazek"),
    (
        "Another test is running; try again in a moment.",
        "Trwa inny test; spróbuj za chwilę.",
    ),
    (
        "The test took longer than 150 s.",
        "Test trwał dłużej niż 150 s.",
    ),
    ("The test gave no result.", "Test nie dał wyniku."),
    ("Not an http(s) URL.", "To nie jest adres http(s)."),
    ("← Back to the feed", "← Wróć do feedu"),
    ("Result", "Wynik"),
    ("Entries", "Wpisy"),
    ("Parser", "Parser"),
    ("Fetched with", "Pobrany przez"),
    ("browser (Scrapling)", "przeglądarkę (Scrapling)"),
    ("plain HTTP", "zwykłe HTTP"),
    ("Would be checked every", "Byłby sprawdzany co"),
    ("Hints", "Wskazówki"),
    (
        "Entries as XFeeder reads them",
        "Wpisy tak, jak je odczytuje XFeeder",
    ),
    ("What the filters leave out", "Co pomijają filtry"),
    ("entries pass.", "wpisów przechodzi."),
    ("no Include fits", "żadne Include nie pasuje"),
    ("is over", "już się skończyło"),
    ("older than", "starszy niż"),
    ("costs more than", "kosztuje więcej niż"),
    ("less off than", "mniejsza zniżka niż"),
    ("left out by Exclude", "pominięty przez Exclude"),
    (
        "Posts sent to Discord (newest first). “Rebuild” edits the message in the current layout; nothing new is posted.",
        "Posty wysłane na Discorda (od najnowszych). „Przebuduj” edytuje wiadomość w aktualnym wyglądzie; nic nowego nie jest wysyłane.",
    ),
    ("Rebuild", "Przebuduj"),
    ("Post not found.", "Nie znaleziono posta."),
    (
        "The channel of this post no longer exists or has no webhook.",
        "Kanał tego posta już nie istnieje albo nie ma webhooka.",
    ),
    ("Post rebuilt.", "Post przebudowany."),
    (
        "This message was deleted on Discord.",
        "Ta wiadomość została usunięta na Discordzie.",
    ),
    (
        "Posts of Discord messages stay as they were sent.",
        "Posty z wiadomości Discorda zostają takie, jak je wysłano.",
    ),
    (
        "Discord did not accept the edit; see the log.",
        "Discord nie przyjął edycji; szczegóły w logu.",
    ),
    ("fresh entry", "świeży wpis"),
    ("rarely updated", "rzadko aktualizowany"),
    ("very active", "bardzo aktywny"),
    ("average gap", "średni odstęp"),
    ("no dated entries", "brak dat we wpisach"),
    ("single entry", "jeden wpis"),
    ("failed", "błąd"),
    ("Last post", "Ostatni post"),
    ("OK", "OK"),
    ("Display name", "Nazwa wyświetlana"),
    (
        "Shown in the dashboard and logs, e.g. Changelog. Can be changed at any time: it does not affect the delivery history.",
        "Pokazywana w dashboardzie i w logach, np. Changelog. Można ją zmieniać w dowolnej chwili: nie wpływa na historię wysyłek.",
    ),
];

static TABLE: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| EXACT.iter().copied().collect());

/// Polish plural: 1 → one, 2–4 (not 12–14) → few, otherwise many.
fn plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (last, tens) = (n % 10, n % 100);
    if n == 1 {
        one
    } else if (2..=4).contains(&last) && !(12..=14).contains(&tens) {
        few
    } else {
        many
    }
}

type Rule = (Regex, fn(&regex::Captures) -> String);

/// What an optional first group matched.
fn before<'a>(found: &'a regex::Captures) -> &'a str {
    found.get(1).map_or("", |part| part.as_str())
}

fn word(value: &str) -> String {
    match value {
        "unlimited" => "bez limitu".into(),
        "none" => "brak".into(),
        other => lookup(other).unwrap_or(other).to_string(),
    }
}

fn count(text: &str) -> u64 {
    text.parse().unwrap_or(0)
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rule = |pattern: &str, f: fn(&regex::Captures) -> String| -> Rule {
        (Regex::new(pattern).expect("i18n rule"), f)
    };
    vec![
        rule(r"^(.+) · XFeeder$", |c| {
            format!(
                "{} · XFeeder",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string())
            )
        }),
        rule(r"^Paused; asked again (.+)$", |c| {
            let when = translate_text(&c[1]).unwrap_or_else(|| c[1].to_string());
            format!("Wstrzymany; znów pytany {when}")
        }),
        rule(r"^Discord takes nothing for another (\d+) min\.$", |c| {
            format!("Discord nic nie przyjmie jeszcze przez {} min.", &c[1])
        }),
        rule(r"^Searched (.+); again after a week\.$", |c| {
            let when = translate_text(&c[1]).unwrap_or_else(|| c[1].to_string());
            format!("Szukano {when}; znowu po tygodniu.")
        }),
        rule(
            r"^Added (\d+) feed\(s\) to (.+) \((\d+) already in the channel, (\d+) not an http\(s\), rsshub:// or steampics:// address\)\.$",
            |c| {
                format!(
                    "Dodano feedy: {} do {} (już w kanale: {}, bez adresu http(s), rsshub:// ani steampics://: {}).",
                    &c[1], &c[2], &c[3], &c[4]
                )
            },
        ),
        rule(
            r"^No new feeds for (.+) \((\d+) already in the channel, (\d+) not an http\(s\), rsshub:// or steampics:// address\)\.$",
            |c| {
                format!(
                    "Brak nowych feedów dla {} (już w kanale: {}, bez adresu http(s), rsshub:// ani steampics://: {}).",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule(r"^The OPML text is not valid XML \((.+)\)\.$", |c| {
            format!("Tekst OPML nie jest poprawnym XML ({}).", &c[1])
        }),
        rule(r"^in (\d+) min$", |c| format!("za {} min", &c[1])),
        rule(r"^in (\d+) h$", |c| format!("za {} h", &c[1])),
        rule(r"^in (\d+) days$", |c| format!("za {} dni", &c[1])),
        rule(r"^(\d+) s ago$", |c| format!("{} s temu", &c[1])),
        rule(r"^(\d+) min ago$", |c| format!("{} min temu", &c[1])),
        rule(r"^(\d+) h ago$", |c| format!("{} h temu", &c[1])),
        rule(r"^(\d+) days ago$", |c| {
            let n = count(&c[1]);
            format!("{n} {} temu", plural(n, "dzień", "dni", "dni"))
        }),
        rule(r"^(\d+) entries$", |c| {
            let n = count(&c[1]);
            format!("{n} {}", plural(n, "wpis", "wpisy", "wpisów"))
        }),
        rule(r"^(\d+) feeds$", |c| {
            let n = count(&c[1]);
            format!("{n} {}", plural(n, "feed", "feedy", "feedów"))
        }),
        rule(r"^(\d+|–) sent$", |c| match c[1].parse::<u64>() {
            Ok(n) => format!("{n} {}", plural(n, "wysłany", "wysłane", "wysłanych")),
            Err(_) => "– wysłanych".into(),
        }),
        rule(r"^(\d+|–) errors$", |c| match c[1].parse::<u64>() {
            Ok(n) => format!("{n} {}", plural(n, "błąd", "błędy", "błędów")),
            Err(_) => "– błędów".into(),
        }),
        rule(r"^health: (\S+)$", |c| format!("stan: {}", word(&c[1]))),
        rule(r"^Worker: (.+)$", |c| {
            format!(
                "Worker: {}",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string())
            )
        }),
        rule(
            r"^(\d+) channels\. Changes are picked up by the worker on its next cycle\.$",
            |c| {
                let n = count(&c[1]);
                format!(
                    "{n} {}. Worker wczyta zmiany w następnym obiegu.",
                    plural(n, "kanał", "kanały", "kanałów")
                )
            },
        ),
        rule(
            r"^with (\d+) source\(s\)\? Its delivery history stays in the cache\.$",
            |c| {
                let n = count(&c[1]);
                format!(
                    "z {n} {}? Jego historia wysyłek zostaje w cache.",
                    plural(n, "źródłem", "źródłami", "źródłami")
                )
            },
        ),
        rule(
            r"^Empty fields use the defaults\. HTTP concurrency (.+) · browser concurrency (.+) · request deadline (.+)$",
            |c| {
                format!(
                    "Puste pola = wartości domyślne. Zapytania HTTP naraz: {} · przeglądarka naraz: {} · limit zapytania: {}",
                    word(&c[1]),
                    word(&c[2]),
                    word(&c[3])
                )
            },
        ),
        rule(r"^Edit (.+)$", |c| format!("Edytuj {}", &c[1])),
        rule(r"^Worker (start|stop|restart): done\.$", |c| {
            let action = match &c[1] {
                "start" => "uruchomiony",
                "stop" => "zatrzymany",
                _ => "zrestartowany",
            };
            format!("Worker {action}.")
        }),
        rule(r"^Not an http\(s\) URL: (.*)$", |c| {
            format!("To nie jest adres http(s): {}", &c[1])
        }),
        rule(r"^Not an http\(s\) or steampics:// URL: (.*)$", |c| {
            format!("To nie jest adres http(s) ani steampics://: {}", &c[1])
        }),
        rule(r"^Steam account: (\d+), anonymous: (\d+)$", |c| {
            format!("konto Steam: {}, anonimowo: {}", &c[1], &c[2])
        }),
        rule(
            r"^Steam account: (\d+), access token: (\d+), anonymous: (\d+)$",
            |c| {
                format!(
                    "konto Steam: {}, token dostępu: {}, anonimowo: {}",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule(r"^and (\d+) more$", |c| format!("i {} więcej", &c[1])),
        rule(r"^failed; anonymous for (\d+) more min$", |c| {
            format!("nieudane; anonimowo jeszcze przez {} min", &c[1])
        }),
        rule(
            r"^Worker control is off \(XFEEDER_DASHBOARD_WORKER_CONTROL=off\): the worker runs as its own service or container; start and stop it there$",
            |_| {
                "Sterowanie workerem jest wyłączone (XFEEDER_DASHBOARD_WORKER_CONTROL=off): worker działa jako osobna usługa lub kontener; uruchamiaj go i zatrzymuj tam".into()
            },
        ),
        rule(r"^(.+) must be a whole number\.$", |c| {
            format!("{} musi być liczbą całkowitą.", &c[1])
        }),
        rule(r"^(.+) must be a number\.$", |c| {
            format!("{} musi być liczbą.", &c[1])
        }),
        rule(r"^(.+) must be a number above 0\.$", |c| {
            let name = translate_text(&c[1]).unwrap_or_else(|| c[1].to_string());
            format!("„{name}”: musi być liczbą większą od 0.")
        }),
        rule(
            r"^A channel named “(.+)” already exists in (.+)\.$",
            |c| format!("Kanał o nazwie „{}” już istnieje w {}.", &c[1], &c[2]),
        ),
        rule(
            r"^“(.+)” is another configuration field, not a channel group\.$",
            |c| format!("„{}” to inne pole konfiguracji, nie grupa kanałów.", &c[1]),
        ),
        rule(
            r"^“(.+)” is set both in the form and in “Other settings”\.$",
            |c| {
                format!(
                    "„{}” jest ustawione i w formularzu, i w „Inne ustawienia”.",
                    &c[1]
                )
            },
        ),
        rule(r"^“Other settings” is not valid JSON: (.*)$", |c| {
            format!(
                "„Inne ustawienia” to niepoprawny JSON: {}",
                json_problem(&c[1])
            )
        }),
        rule(
            r"^(.+): \$\{(\w+)\} is not set in \.env or the environment\.$",
            |c| format!("{}: ${{{}}} nie ma w .env ani w środowisku.", &c[1], &c[2]),
        ),
        rule(r"^(.+): \$(\w+) is read as text: write \$\{\w+\}\.$", |c| {
            let (path, name) = (&c[1], &c[2]);
            format!("{path}: ${name} jest czytane jako tekst: napisz ${{{name}}}.")
        }),
        rule(
            r"^(.+): \$\{(\w+)\} is not replaced inside a longer text: put the whole value into \.env\.$",
            |c| {
                format!(
                    "{}: ${{{}}} nie jest podstawiane wewnątrz dłuższego tekstu: wpisz całą wartość do .env.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(r"^(.+): (\w+) is not an address \((.+)\)\.$", |c| {
            format!("{}: {} to nie jest adres ({}).", &c[1], &c[2], &c[3])
        }),
        rule(
            r"^(.+): Webhook is not the whole address of a Discord webhook \(.+\)\.$",
            |c| {
                format!(
                    "{}: Webhook to nie jest cały adres webhooka Discorda (discord.com/api/webhooks/numer/token).",
                    &c[1]
                )
            },
        ),
        rule(
            "^(.+): \"(.+)\" is not an address: write \"(.+)\"\\.$",
            |c| {
                format!(
                    "{}: „{}” to nie jest adres: napisz „{}”.",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule("^(.+): \"(.+)\" is not an address of a feed\\.$", |c| {
            format!("{}: „{}” to nie jest adres feedu.", &c[1], &c[2])
        }),
        // `pages::no_feed`: a problem of the config or a hint of a feed's test.
        rule(r"^(.+: )?(\S+) has no feeds(\.?)$", |c| {
            format!("{}{} nie ma feedów{}", before(c), &c[2], &c[3])
        }),
        rule(
            r"^(.+: )?(\S+) has no feeds; with an RSSHub of your own: (\S+) \(Settings\.RssHub\)(\.?)$",
            |c| {
                format!(
                    "{}{} nie ma feedów; z własnym RSSHubem: {} (Settings.RssHub){}",
                    before(c),
                    &c[2],
                    &c[3],
                    &c[4]
                )
            },
        ),
        rule(
            r"^(.+: )?reddit\.com ended its feeds in November 2026(\.?)$",
            |c| {
                format!(
                    "{}reddit.com wyłączył swoje feedy w listopadzie 2026{}",
                    before(c),
                    &c[2]
                )
            },
        ),
        rule(
            "^(.+: )?a Discord channel is read with \"Discord\" in the channel, not with RSS(\\.?)$",
            |c| {
                format!(
                    "{}kanał Discorda czyta się przez „Discord” w kanale, a nie przez RSS{}",
                    before(c),
                    &c[2]
                )
            },
        ),
        rule(r"^(.+) is read nowhere: did you mean (\w+)\?$", |c| {
            format!("Nic nie czyta {}: chodziło o {}?", &c[1], &c[2])
        }),
        rule(r"^(.+) is read nowhere: it belongs in (.+)\.$", |c| {
            let place = match &c[2] {
                "Settings" => "w Settings",
                _ => "w kanale albo w ChannelDefaults",
            };
            format!("Nic nie czyta {}: jego miejsce jest {place}.", &c[1])
        }),
        rule(r"^(.+): write (true|false) without quotes\.$", |c| {
            format!("{}: napisz {} bez cudzysłowów.", &c[1], &c[2])
        }),
        rule(r"^(.+) is there twice; only the last one counts\.$", |c| {
            format!("{} jest tam dwa razy; liczy się tylko ostatnie.", &c[1])
        }),
        rule(
            "^Unsupported configuration section \"(.+)\" is not executed\\. Supported delivery destinations: (.+)\\.$",
            |c| {
                format!(
                    "Nieobsługiwana sekcja „{}” nie jest wykonywana. Obsługiwane cele: {}.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            "^Unsupported configuration section \"(.+)\" is not executed: a channel belongs in a channel group, (.+)$",
            |c| {
                format!(
                    "Nieobsługiwana sekcja „{}” nie jest wykonywana: miejsce kanału jest w grupie kanałów, {}",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^(.+): missing delivery target \((.+) or complete Telegram config\)\.$",
            |c| {
                format!(
                    "{}: brak celu wysyłki ({} albo pełna konfiguracja Telegrama).",
                    &c[1], &c[2]
                )
            },
        ),
        rule(r"^(.+): missing feed sources or Discord source\.$", |c| {
            format!("{}: brak feedów i źródła z Discorda.", &c[1])
        }),
        rule(
            r"^(.+): Telegram is enabled but BotToken or ChatID is missing\.$",
            |c| {
                format!(
                    "{}: Telegram jest włączony, ale brakuje BotToken albo ChatID.",
                    &c[1]
                )
            },
        ),
        rule(
            r"^(.+): cache key collision with (.+)\. Set explicit ID/CacheKey for one of them\.$",
            |c| {
                format!(
                    "{}: ten sam klucz historii co {}. Ustaw jednemu z nich ID albo CacheKey.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^(?:(.+): )?(Default check interval|Default maximum entries|Check interval|Maximum entries) must be a positive whole number\.$",
            |c| {
                let what = match &c[2] {
                    "Default check interval" => "Domyślna częstotliwość sprawdzania",
                    "Default maximum entries" => "Domyślna liczba wpisów",
                    "Check interval" => "Częstotliwość sprawdzania",
                    _ => "Liczba wpisów",
                };
                let label = c
                    .get(1)
                    .map_or(String::new(), |l| format!("{}: ", l.as_str()));
                format!("{label}{what} musi być liczbą całkowitą większą od zera.")
            },
        ),
        rule(r"^Invalid JSON: (.*)$", |c| {
            format!("Niepoprawny JSON: {}", json_problem(&c[1]))
        }),
        rule(r"^(\d+) ok / (\d+) failed$", |c| {
            format!("{} ok / {} nieudanych", &c[1], &c[2])
        }),
        rule(r"^(\d+) failing$", |c| {
            let n = count(&c[1]);
            format!("{n} {} z błędami", plural(n, "feed", "feedy", "feedów"))
        }),
        rule(r"^(\d+(?:\.\d)?)(?:–(\d+(?:\.\d)?))? min$", |c| {
            match c.get(2) {
                Some(hi) => format!("{}–{} min", &c[1], hi.as_str()),
                None => format!("{} min", &c[1]),
            }
        }),
        rule(r"^· last event: (.+) · observed since (.+)$", |c| {
            format!(
                "· ostatnie zdarzenie: {} · obserwowane od {}",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string()),
                &c[2]
            )
        }),
        rule(r"^(\d+) d$", |c| format!("{} dni", &c[1])),
        rule(
            r"^(\d+) reserved line\(s\) \(XFEEDER_DASHBOARD_\*, PATH, …\) are kept as they are and not shown\.$",
            |c| {
                format!(
                    "Zastrzeżone linie ({}: XFEEDER_DASHBOARD_*, PATH, …) zostają bez zmian i nie są pokazywane.",
                    &c[1]
                )
            },
        ),
        rule(r"^Line (\d+): expected NAME=value\.$", |c| {
            format!("Linia {}: oczekiwano NAZWA=wartość.", &c[1])
        }),
        rule(
            r"^Line (\d+): “(.+)” is not a valid name \(letters, digits, _\)\.$",
            |c| {
                format!(
                    "Linia {}: „{}” nie jest poprawną nazwą (litery, cyfry, _).",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^Line (\d+): (\S+) is reserved and cannot be set here\.$",
            |c| {
                format!(
                    "Linia {}: {} jest zastrzeżona i nie można jej tu ustawić.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(r"^(\d+) lines$", |c| format!("{} linii", &c[1])),
        rule(r"^(\d+) of the last (\d+) lines of$", |c| {
            format!("{} z ostatnich {} linii z", &c[1], &c[2])
        }),
        rule(r"^, newest first\. Secrets are redacted\.$", |_| {
            ", od najnowszych. Sekrety są ukryte.".to_string()
        }),
        rule(r"^The journal of$", |_| {
            "Nie można odczytać dziennika".to_string()
        }),
        rule(r"^cannot be read: (.*)$", |c| format!(": {}", &c[1])),
        rule(r"^commit (\S+) · installed (.+)$", |c| {
            format!(
                "commit {} · zainstalowany {}",
                &c[1],
                translate_text(&c[2]).unwrap_or_else(|| c[2].to_string())
            )
        }),
        rule(r"^started (.+)$", |c| {
            format!(
                "uruchomiony {}",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string())
            )
        }),
        rule(r"^dashboard (\S+ \S+)$", |c| format!("dashboard {}", &c[1])),
        rule(
            r"^(\d+) / (\d+) left(?:, resets in (\d+) min)?$",
            |c| match c.get(3) {
                Some(m) => format!(
                    "zostało {} / {}, odnowienie za {} min",
                    &c[1],
                    &c[2],
                    m.as_str()
                ),
                None => format!("zostało {} / {}", &c[1], &c[2]),
            },
        ),
        rule(r"^max (\d+) per run$", |c| {
            format!("maks. {} na obieg", &c[1])
        }),
        rule(r"^(\d+) recorded$", |c| format!("{} zapisanych", &c[1])),
        rule(r"^key (\S+)$", |c| format!("klucz {}", &c[1])),
        rule(r"^TimeChecker (\d+) min$", |c| {
            format!("TimeChecker {} min", &c[1])
        }),
        rule(r"^Delivery history · (.+)$", |c| {
            format!("Historia wysyłek · {}", &c[1])
        }),
        rule(r"^webhook “(.+)”$", |c| format!("webhook „{}”", &c[1])),
        rule(r"^webhook not checked: (.+)$", |c| {
            format!("webhook niesprawdzony: {}", &c[1])
        }),
        rule(r"^not checked: (.+)$", |c| {
            format!("niesprawdzony: {}", &c[1])
        }),
        rule(r"^Discord channel (\d+)$", |c| {
            format!("kanał Discorda {}", &c[1])
        }),
        rule(r"^XFeeder diagnostics — (\S+) \(UTC\)$", |c| {
            format!("Diagnostyka XFeedera — {} (UTC)", &c[1])
        }),
        rule(
            r"^Generated (.+?) · recorder running since (.+?) · events today: (\d+) · dropped: (\d+)$",
            |c| {
                format!(
                    "Wygenerowano {} · rejestrator działa od {} · zdarzenia dziś: {} · odrzucone: {}",
                    &c[1], &c[2], &c[3], &c[4]
                )
            },
        ),
        rule(
            r"^Sends: (\d+) \(failed (\d+)\), send p50 (.+), p90 (.+)$",
            |c| {
                format!(
                    "Wysłane: {} (nieudane {}), wysyłka p50 {}, p90 {}",
                    &c[1], &c[2], &c[3], &c[4]
                )
            },
        ),
        rule(
            r"^Rate limited \(429\): (\d+) times, waited p50 (.+), total (.+)$",
            |c| {
                format!(
                    "Limit zapytań (429): {} razy, czekanie p50 {}, łącznie {}",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule(r"^XFeeder RSS: p50 (.+) MB, max (.+) MB$", |c| {
            format!("Pamięć XFeedera (RSS): p50 {} MB, max {} MB", &c[1], &c[2])
        }),
        rule(
            r"^Child processes \(Scrapling/Chromium\), PSS: p50 (.+) MB, max (.+) MB$",
            |c| {
                format!(
                    "Procesy potomne (Scrapling/Chromium), PSS: p50 {} MB, max {} MB",
                    &c[1], &c[2]
                )
            },
        ),
        rule(r"^Average CPU of XFeeder today: (.+)$", |c| {
            format!("Średnie CPU XFeedera dziś: {}", &c[1])
        }),
        rule(r"^: (\d+) fetches, p50 (.+), p90 (.+), max (.+)$", |c| {
            format!(
                ": {} pobrań, p50 {}, p90 {}, max {}",
                &c[1], &c[2], &c[3], &c[4]
            )
        }),
        rule(r"^blocked attempts: (\d+), failed attempts: (\d+)$", |c| {
            format!("zablokowane próby: {}, nieudane próby: {}", &c[1], &c[2])
        }),
        rule(
            r"^Detection is (\d+)% of the median delay \(p50 (.+) min\)\. It is driven by$",
            |c| {
                format!(
                    "Wykrycie to {}% mediany opóźnienia (p50 {} min). Zależy od",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^(.+): interval (\d+) min, median publication → Discord (.+) min\. Lowering$",
            |c| {
                format!(
                    "{}: odstęp {} min, mediana publikacja → Discord {} min. Zmniejszenie",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule(
            r"^(\S+) answers 304 Not Modified to (\d+)% of checks: polling it more often is cheap\.$",
            |c| {
                format!(
                    "{} odpowiada 304 Not Modified na {}% sprawdzeń: częstsze sprawdzanie jest tanie.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^(\S+) sends no ETag/Last-Modified: every check downloads the whole feed\.$",
            |c| {
                format!(
                    "{} nie wysyła ETag/Last-Modified: każde sprawdzenie pobiera cały feed.",
                    &c[1]
                )
            },
        ),
        rule(
            r"^(\S+) takes (.+) s per fetch \(p50\)( through the browser)?: it holds one of the places in which its channel reads feeds \(Settings\.MaxConcurrentFeeds\)\.$",
            |c| {
                format!(
                    "{} potrzebuje {} s na pobranie (p50){}: zajmuje jedno z miejsc, w których jego kanał czyta feedy (Settings.MaxConcurrentFeeds).",
                    &c[1],
                    &c[2],
                    if c.get(3).is_some() {
                        " przez przeglądarkę"
                    } else {
                        ""
                    }
                )
            },
        ),
        rule(
            r"^Discord rate-limited (\d+) sends \(total wait (.+) s\): more posts at once than a webhook or a channel takes\.$",
            |c| {
                format!(
                    "Discord ograniczył {} wysyłek (łącznie {} s czekania): więcej postów naraz, niż przyjmuje webhook albo kanał.",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^A shorter interval would not help (.+): the median entry there is older than two intervals when it is first seen\. Its feed lists it late, or XFeeder was not running\.$",
            |c| {
                format!(
                    "Krótszy odstęp nie pomoże na: {}. Typowy wpis ma tam ponad dwa odstępy, gdy XFeeder widzi go pierwszy raz: feed podaje go późno albo XFeeder nie działał.",
                    &c[1]
                )
            },
        ),
        rule(
            r"^(\d+) feeds answer 304 Not Modified to at least half of their checks: polling them more often is cheap\.$",
            |c| {
                format!(
                    "Feedy, które na co najmniej połowę sprawdzeń odpowiadają 304 Not Modified: {}. Częstsze sprawdzanie jest tanie.",
                    &c[1]
                )
            },
        ),
        rule(
            r"^(\d+) feeds send no ETag/Last-Modified: every check downloads them whole, (\d+) MB today\. Most by (.+)$",
            |c| {
                format!(
                    "Feedy bez ETag/Last-Modified: {}. Każde sprawdzenie pobiera je całe, dziś {} MB. Najwięcej: {}",
                    &c[1], &c[2], &c[3]
                )
            },
        ),
        rule(r"^Queue p90 is (.+) min: entries wait for$", |c| {
            format!("Kolejka p90 to {} min: wpisy czekają przez limity", &c[1])
        }),
        rule(r"^× (\d+): (.+)$", |c| format!("× {}: {}", &c[1], &c[2])),
        rule(r"^Show all (\d+)$", |c| {
            format!("Pokaż wszystkie ({})", &c[1])
        }),
        rule(r"^Feed (.+)$", |c| format!("Feed {}", &c[1])),
        rule(r"^Test (.+)$", |c| format!("Test {}", &c[1])),
        rule(
            r"^saved (.+?)(?:, valid for (\d+) more days)?$",
            |c| match c.get(2) {
                Some(d) => format!(
                    "zapisane {}, ważne jeszcze {} dni",
                    translate_text(&c[1]).unwrap_or_else(|| c[1].to_string()),
                    d.as_str()
                ),
                None => format!(
                    "zapisane {}",
                    translate_text(&c[1]).unwrap_or_else(|| c[1].to_string())
                ),
            },
        ),
        rule(r"^(.+) must be a number ([\d.]+)–([\d.]+)\.$", |c| {
            format!(
                "{} musi być liczbą {}–{}.",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string()),
                &c[2],
                &c[3]
            )
        }),
        rule(
            r"^only the beginning of the text: (\d+)/(\d+) entries \(FullText takes the articles\)$",
            |c| {
                format!(
                    "tylko początek tekstu: {}/{} wpisów (FullText bierze całe artykuły)",
                    &c[1], &c[2]
                )
            },
        ),
        rule(
            r"^little text: (\d+)/(\d+) entries \(FullText takes the articles\)$",
            |c| {
                format!(
                    "mało tekstu: {}/{} wpisów (FullText bierze artykuły)",
                    &c[1], &c[2]
                )
            },
        ),
        // `steam_wishlist`: what is wrong with one.
        rule(r"^this wishlist is not public: .+ at (\S+)$", |c| {
            format!(
                "ta lista życzeń nie jest publiczna: podaj adres, który robi jej przycisk „Udostępnij” (Share), albo ustaw „Game details” (szczegóły gier) na publiczne na {}",
                &c[1]
            )
        }),
        rule(
            r"^this shared address of a wishlist does not work .+$",
            |_| {
                "ten udostępniony adres listy życzeń już nie działa: zrób nowy jej przyciskiem „Udostępnij”"
                .to_string()
            },
        ),
        rule(r#"^Steam has no profile "(.+)"$"#, |c| {
            format!("Steam nie ma profilu „{}”", &c[1])
        }),
        rule(r"^few images \(OgImage takes those of the pages\)$", |_| {
            "mało obrazków (OgImage bierze je ze stron)".to_string()
        }),
        rule(r"^larger image used for (\d+)/(\d+) entries$", |c| {
            format!("większy obrazek użyty dla {}/{} wpisów", &c[1], &c[2])
        }),
        rule(r"^(\d+(?:\.\d+)?) min \((.+)\)$", |c| {
            format!(
                "{} min ({})",
                &c[1],
                translate_text(&c[2]).unwrap_or_else(|| c[2].to_string())
            )
        }),
        rule(
            r"^(.+?) \(download (.+?), parsing (.+?), image check (.+?)\)$",
            |c| {
                format!(
                    "{} (pobranie {}, parsowanie {}, sprawdzenie obrazka {})",
                    &c[1], &c[2], &c[3], &c[4]
                )
            },
        ),
        rule(r"^Updated (.+)$", |c| {
            format!(
                "Zaktualizowano {}",
                translate_text(&c[1]).unwrap_or_else(|| c[1].to_string())
            )
        }),
        rule(r"^Remove the section “(.+)”$", |c| {
            format!("Usuń sekcję „{}”", &c[1])
        }),
        rule(
            r"^Section “(.+)” removed \(previous config in config\.json\.bak\)\.$",
            |c| {
                format!(
                    "Sekcja „{}” usunięta (poprzedni config w config.json.bak).",
                    &c[1]
                )
            },
        ),
        rule(r"^(.*), settings applied$", |c| {
            format!("{}, ustawienia zastosowane", &c[1])
        }),
        rule(r"^(.*), settings not applied yet$", |c| {
            format!("{}, ustawienia jeszcze niezastosowane", &c[1])
        }),
    ]
});

/// `config_check::json_problem` in Polish; what serde_json says beside it
/// only where there is no advice.
fn json_problem(text: &str) -> String {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(.*) at line ([0-9]+) column ([0-9]+)(?:: (.*))?$").unwrap()
    });
    let Some(c) = PLACE.captures(text) else {
        return text.to_string();
    };
    let advice = match c.get(4).map_or("", |hint| hint.as_str()) {
        "the file is empty" => "plik jest pusty",
        "a text does not end: a \" is missing" => "tekst się nie kończy: brakuje \"",
        "the file ends too early: a } or ] is missing" => {
            "plik kończy się za wcześnie: brakuje } albo ]"
        }
        "delete the comma before the } or ]" => "usuń przecinek przed } albo ]",
        "something stands after the last }, or there is one } too many before it" => {
            "coś stoi za ostatnim } albo jest o jeden } za dużo"
        }
        "write a backslash twice (\\\\)" => "ukośnik \\ napisz dwa razy (\\\\)",
        "write plain quotes (\"), not typographic ones" => {
            "napisz zwykłe cudzysłowy (\"), nie drukarskie"
        }
        "write double quotes (\")" => "napisz podwójne cudzysłowy (\")",
        "JSON has no comments, delete it" => "w JSON-ie nie ma komentarzy, usuń go",
        "a comma is missing before this, often at the end of the line above" => {
            "brakuje przed tym przecinka, często na końcu linii wyżej"
        }
        "a colon is missing after the name" => "brakuje dwukropka po nazwie",
        "write the name in double quotes (\")" => "napisz nazwę w podwójnych cudzysłowach (\")",
        _ => &c[1],
    };
    format!("linia {}, kolumna {}: {advice}", &c[2], &c[3])
}

fn lookup(text: &str) -> Option<&'static str> {
    TABLE.get(text).copied()
}

/// Polish for one UI text, if known.
pub(super) fn translate_text(text: &str) -> Option<String> {
    if let Some(pl) = lookup(text) {
        return Some(pl.to_string());
    }
    RULES
        .iter()
        .find_map(|(re, f)| re.captures(text).map(|c| f(&c)))
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Translate a text node or attribute value, keeping surrounding spaces.
fn node(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let pl = translate_text(&unescape(trimmed))?;
    let start = &raw[..raw.len() - raw.trim_start().len()];
    let end = &raw[raw.trim_end().len()..];
    Some(format!("{start}{}{end}", esc(&pl)))
}

static ATTRIBUTES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\b(placeholder|title|aria-label)="([^"]*)""#).unwrap());

fn tag(raw: &str) -> String {
    let raw = if raw.starts_with("<html") {
        raw.replace("lang=\"en\"", "lang=\"pl\"")
    } else {
        raw.to_string()
    };
    ATTRIBUTES
        .replace_all(&raw, |c: &regex::Captures| match node(&c[2]) {
            Some(pl) => format!("{}=\"{pl}\"", &c[1]),
            None => c[0].to_string(),
        })
        .into_owned()
}

/// Elements whose content is data, never UI text.
const VERBATIM: [&str; 5] = ["textarea", "pre", "code", "script", "style"];

fn tag_name(raw: &str) -> String {
    raw.trim_start_matches('<')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// The page in Polish.
pub(super) fn to_polish(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 8);
    let mut rest = html;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            out.push_str(&node(rest).unwrap_or_else(|| rest.to_string()));
            break;
        };
        let text = &rest[..open];
        out.push_str(&node(text).unwrap_or_else(|| text.to_string()));
        rest = &rest[open..];
        let close = rest.find('>').map_or(rest.len(), |i| i + 1);
        let raw = &rest[..close];
        out.push_str(&tag(raw));
        rest = &rest[close..];
        let name = tag_name(raw);
        if VERBATIM.contains(&name.as_str()) && !raw.ends_with("/>") {
            let end = format!("</{name}");
            let until = rest.to_ascii_lowercase().find(&end).unwrap_or(rest.len());
            out.push_str(&rest[..until]);
            rest = &rest[until..];
        }
    }
    out
}

/// The texts of a page that have no Polish, but for names and data.
#[cfg(test)]
pub(super) fn untranslated(html: &str) -> Vec<String> {
    let polish = to_polish(html);
    let texts = |page: &str| -> Vec<String> {
        let (mut texts, mut rest) = (Vec::new(), page);
        while let Some(open) = rest.find('<') {
            texts.push(unescape(rest[..open].trim()));
            let close = rest[open..].find('>').map_or(rest.len(), |i| open + i + 1);
            let name = tag_name(&rest[open..close]);
            rest = &rest[close..];
            if VERBATIM.contains(&name.as_str()) {
                rest = &rest[rest.find("</").unwrap_or(0)..];
            }
        }
        texts
    };
    let same = texts(html).into_iter().zip(texts(&polish));
    let same = same.filter(|(english, polish)| english == polish);
    same.map(|(text, _)| text)
        .filter(|text| lookup(text).is_none() && text.contains(char::is_alphabetic))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every problem of a config has its Polish text.
    #[test]
    fn problems_of_a_config_are_translated() {
        for text in [
            "a.Webhook: ${HOOK} is not set in .env or the environment.",
            "a.Webhook: $HOOK is read as text: write ${HOOK}.",
            "a.Webhook: ${HOOK} is not replaced inside a longer text: put the whole value into .env.",
            "a: Webhook is not an address (discord.com/api/webhooks/…).",
            "a: Webhook is not the whole address of a Discord webhook (discord.com/api/webhooks/number/token).",
            "a: \"x.pl/feed\" is not an address: write \"https://x.pl/feed\".",
            "a: \"x\" is not an address of a feed.",
            "a: tiktok.com has no feeds.",
            "a: x.com has no feeds; with an RSSHub of your own: rsshub://twitter/user/nasa (Settings.RssHub).",
            "a: reddit.com ended its feeds in November 2026.",
            "a: a Discord channel is read with \"Discord\" in the channel, not with RSS.",
            "this wishlist is not public: give the address that its Share button makes, or set \"Game details\" to public at https://steamcommunity.com/my/edit/settings",
            "this shared address of a wishlist does not work any more: make a new one with its Share button",
            "Steam has no profile \"abc\"",
            "tiktok.com has no feeds",
            "x.com has no feeds; with an RSSHub of your own: rsshub://twitter/user/nasa (Settings.RssHub)",
            "reddit.com ended its feeds in November 2026",
            "a Discord channel is read with \"Discord\" in the channel, not with RSS",
            "Settings.Log is read nowhere: did you mean Logs?",
            "Logs is read nowhere: it belongs in Settings.",
            "Settings.RSS is read nowhere: it belongs in a channel or ChannelDefaults.",
            "Settings.Logs: write true without quotes.",
            "channels.a is there twice; only the last one counts.",
            "Unsupported configuration section \"x\" is not executed. Supported delivery destinations: Discord, Telegram.",
            "Unsupported configuration section \"x\" is not executed: a channel belongs in a channel group, \"channels\": { \"x\": { … } }.",
            "a: missing delivery target (Webhook, Slack, Mattermost, JsonWebhook or complete Telegram config).",
            "a: missing feed sources or Discord source.",
            "a: Telegram is enabled but BotToken or ChatID is missing.",
            "a: cache key collision with b. Set explicit ID/CacheKey for one of them.",
            "a: Check interval must be a positive whole number.",
            "Default maximum entries must be a positive whole number.",
        ] {
            assert!(translate_text(text).is_some(), "{text}");
        }
        assert_eq!(
            translate_text("a.Webhook: $HOOK is read as text: write ${HOOK}.").as_deref(),
            Some("a.Webhook: $HOOK jest czytane jako tekst: napisz ${HOOK}.")
        );
        for (text, expected) in [
            (
                "{ \"a\": [1,] }",
                "linia 1, kolumna 11: usuń przecinek przed } albo ]",
            ),
            (
                "{ \"a\": \"C:\\Pic\" }",
                "linia 1, kolumna 12: ukośnik \\ napisz dwa razy (\\\\)",
            ),
            (
                "{ „a”: 1 }",
                "linia 1, kolumna 3: napisz zwykłe cudzysłowy (\"), nie drukarskie",
            ),
            (
                "{ 'a': 1 }",
                "linia 1, kolumna 3: napisz podwójne cudzysłowy (\")",
            ),
            (
                "{ // a\n}",
                "linia 1, kolumna 3: w JSON-ie nie ma komentarzy, usuń go",
            ),
            (
                "{ a: 1 }",
                "linia 1, kolumna 3: napisz nazwę w podwójnych cudzysłowach (\")",
            ),
            (
                "{ \"a\": 1 \"b\": 2 }",
                "linia 1, kolumna 10: brakuje przed tym przecinka, często na końcu linii wyżej",
            ),
            (
                "{ \"a\" 1 }",
                "linia 1, kolumna 7: brakuje dwukropka po nazwie",
            ),
            (
                "{ \"a\": 1",
                "linia 1, kolumna 8: plik kończy się za wcześnie: brakuje } albo ]",
            ),
            (
                "{ \"a\": \"b",
                "linia 1, kolumna 9: tekst się nie kończy: brakuje \"",
            ),
            (
                "{} }",
                "linia 1, kolumna 4: coś stoi za ostatnim } albo jest o jeden } za dużo",
            ),
            ("", "linia 1, kolumna 0: plik jest pusty"),
            ("{ \"a\": x }", "linia 1, kolumna 8: expected value"),
        ] {
            let error = serde_json::from_str::<serde_json::Value>(text).unwrap_err();
            let problem = crate::config_check::json_problem(text, &error);
            assert_eq!(
                translate_text(&format!("Invalid JSON: {problem}")).unwrap(),
                format!("Niepoprawny JSON: {expected}"),
            );
        }
    }

    #[test]
    fn notices_are_translated() {
        assert_eq!(
            translate_text("Added 2 feed(s) to Games (1 already in the channel, 0 not an http(s), rsshub:// or steampics:// address).").as_deref(),
            Some("Dodano feedy: 2 do Games (już w kanale: 1, bez adresu http(s), rsshub:// ani steampics://: 0).")
        );
        assert_eq!(translate_text("Add feeds").as_deref(), Some("Dodaj feedy"));
        assert_eq!(
            translate_text("Paused; asked again in 25 min").as_deref(),
            Some("Wstrzymany; znów pytany za 25 min")
        );
        let crate::deliver::SendError::Later(why) = crate::deliver::later("Discord", 100) else {
            unreachable!()
        };
        assert_eq!(
            translate_text(&format!("{why}.")).as_deref(),
            Some("Discord nic nie przyjmie jeszcze przez 2 min.")
        );
    }

    #[test]
    fn translates_ui_and_keeps_data() {
        let page = "<html lang=\"en\"><title>Edit main · XFeeder</title><nav><a href=\"/\">Overview</a></nav>\
            <p>Delete <strong>main</strong> with 3 source(s)? Its delivery history stays in the cache.</p>\
            <input placeholder=\"https://example.com/rss\" title=\"Webhook URL\">\
            <textarea>Save\nOverview</textarea><code>Settings</code>\
            <small>4 feeds</small><small>1 errors</small><small>22 sent</small><p>Tom &amp; Jerry</p>";
        let pl = to_polish(page);
        assert!(pl.starts_with("<html lang=\"pl\">"));
        assert!(pl.contains("<title>Edytuj main · XFeeder</title>"));
        assert!(pl.contains(">Przegląd</a>"));
        assert!(pl.contains(
            "<p>Usuń <strong>main</strong> z 3 źródłami? Jego historia wysyłek zostaje w cache.</p>"
        ));
        assert!(
            pl.contains("placeholder=\"https://example.com/rss\""),
            "URLs untouched"
        );
        assert!(pl.contains("title=\"Adres webhooka\""));
        assert!(
            pl.contains("<textarea>Save\nOverview</textarea>"),
            "config text untouched"
        );
        assert!(pl.contains("<code>Settings</code>"));
        assert!(pl.contains("4 feedy") && pl.contains("1 błąd") && pl.contains("22 wysłane"));
        assert!(
            pl.contains("<p>Tom &amp; Jerry</p>"),
            "unknown text kept as it was"
        );
        let test = to_polish(
            "<td>5.0 min (fresh entry)</td><td>892 ms (download 260 ms, parsing 8 ms, image check 46 ms)</td>",
        );
        assert!(test.contains("5.0 min (świeży wpis)"), "{test}");
        assert!(
            test.contains("892 ms (pobranie 260 ms, parsowanie 8 ms, sprawdzenie obrazka 46 ms)"),
            "{test}"
        );
        let report = to_polish(&crate::dashboard::ui::summary_html_for_tests(
            "# XFeeder diagnostics — 2026-11-21 (UTC)\n\nGenerated 2026-11-21 04:01:39 UTC · recorder running since 2026-11-21 03:59 UTC · events today: 785 · dropped: 0\n\n## Hints\n\n- Detection is 40% of the median delay (p50 3.1 min). It is driven by `TimeChecker`: an entry waits on average half an interval before the next check.\n- Queue p90 is 2.0 min: entries wait for `RequestSend` limits, backoff or 429s after being fetched.\n- A shorter interval would not help news, late: the median entry there is older than two intervals when it is first seen. Its feed lists it late, or XFeeder was not running.\n- 46 feeds answer 304 Not Modified to at least half of their checks: polling them more often is cheap.\n- 36 feeds send no ETag/Last-Modified: every check downloads them whole, 120 MB today. Most by https://a.example/feed (9.1 MB), https://b.example/feed (3.0 MB)\n- Discord rate-limited 3 sends (total wait 1.2 s): more posts at once than a webhook or a channel takes.\n\n## Discord\n\n- Rate limited (429): 0 times, waited p50 –, total –\n",
        ));
        for expected in [
            "Diagnostyka XFeedera — 2026-11-21 (UTC)",
            "zdarzenia dziś: 785",
            "Wykrycie to 40% mediany opóźnienia (p50 3.1 min). Zależy od",
            ": wpis czeka średnio pół odstępu do następnego sprawdzenia.",
            "Kolejka p90 to 2.0 min: wpisy czekają przez limity",
            "(lub backoff albo 429) po pobraniu.",
            "Limit zapytań (429): 0 razy",
            "Krótszy odstęp nie pomoże na: news, late.",
            "odpowiadają 304 Not Modified: 46.",
            "Feedy bez ETag/Last-Modified: 36. Każde sprawdzenie pobiera je całe, dziś 120 MB. Najwięcej: ",
            "Discord ograniczył 3 wysyłek (łącznie 1.2 s czekania): więcej postów naraz",
            ">Wskazówki<",
        ] {
            assert!(report.contains(expected), "{expected}\n{report}");
        }
        assert_eq!(plural(5, "a", "b", "c"), "c");
        assert_eq!(plural(13, "a", "b", "c"), "c");
        assert_eq!(plural(23, "a", "b", "c"), "b");
    }

    #[test]
    fn language_cookie_and_back_link() {
        let mut headers = HeaderMap::new();
        assert_eq!(from_headers(&headers), Lang::En);
        headers.insert(
            header::COOKIE,
            "xfeeder_session=abc; xf_lang=pl".parse().unwrap(),
        );
        assert_eq!(from_headers(&headers), Lang::Pl);
        assert_eq!(safe_back("/channels?x=1"), "/channels?x=1");
        assert_eq!(safe_back("//evil.example"), "/");
        assert_eq!(safe_back("https://evil.example"), "/");
    }

    #[test]
    fn every_entry_is_unique() {
        let mut keys: Vec<&str> = EXACT.iter().map(|(en, _)| *en).collect();
        let before = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), before, "duplicate English key in EXACT");
    }
}
