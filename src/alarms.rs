//! Warnings of weather, water and other dangers, from those who issue them.
//!
//! ```text
//! https://danepubliczne.imgw.pl/api/data/warningsmeteo#krakowski    weather in Poland, for a county
//! https://danepubliczne.imgw.pl/api/data/warningshydro#malopolskie rivers in Poland, for a voivodeship
//! https://komunikaty.tvp.pl/komunikaty/malopolskie/wszystkie       all kinds in a voivodeship (RSO)
//! https://feeds.meteoalarm.org/api/v1/warnings/feeds-czechia#Praha Europe, by country (MeteoAlarm)
//! https://services.swpc.noaa.gov/products/alerts.json#kp=6          magnetic storms (`aurora.rs`)
//! ```
//!
//! No key, no login (looked at on 25.12.2026). Each warning is one entry, with
//! its level as a light (🟡 1, 🟠 2, 🔴 3), when it is in force, and where. As
//! feeds these lists were of no use: IMGW's has names of its own for title
//! and text and numbers for the counties, MeteoAlarm's one entry for each of
//! 208 counties with the same fog, all warnings of a county behind one link.
//!
//! After `#`, separated by commas: counties and voivodeships by name or by
//! number (`krakowski`, `1206`, `malopolskie`, `12`), for MeteoAlarm a region by
//! its name or `EMMA_ID`; `level=2`: only from this level on; for MeteoAlarm
//! `lang=de`, the language of the texts (else that of the posts, English, or
//! what there is). Rivers are listed by voivodeship: a county stands for its
//! own. For RSO the region is in the address, and `Filter` finds the rest.
//!
//! IMGW lets everybody use its data in private for nothing, if its name is
//! there and that they were worked on (§ 5 of its rules): both are where the
//! author of a post is.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{Value, json};

use crate::js::{self, get};
use crate::parsers::Body;
use crate::words::pick;

/// The voivodeships by the numbers of the statistical office (02, 04, …, 32),
/// each with its counties from 01 on and its towns with the rights of one
/// from 61 on; `-` is a number that is not used any more. (Compared with the
/// list of the office's API on 25.12.2026: all 380.)
const POLAND: [(&str, &str, &str); 16] = [
    (
        "dolnośląskie",
        "bolesławiecki,dzierżoniowski,głogowski,górowski,jaworski,karkonoski,\
         kamiennogórski,kłodzki,legnicki,lubański,lubiński,lwówecki,milicki,oleśnicki,\
         oławski,polkowicki,strzeliński,średzki,świdnicki,trzebnicki,wałbrzyski,\
         wołowski,wrocławski,ząbkowicki,zgorzelecki,złotoryjski",
        "Jelenia Góra,Legnica,-,Wrocław,Wałbrzych",
    ),
    (
        "kujawsko-pomorskie",
        "aleksandrowski,brodnicki,bydgoski,chełmiński,golubsko-dobrzyński,grudziądzki,\
         inowrocławski,lipnowski,mogileński,nakielski,radziejowski,rypiński,sępoleński,\
         świecki,toruński,tucholski,wąbrzeski,włocławski,żniński",
        "Bydgoszcz,Grudziądz,Toruń,Włocławek",
    ),
    (
        "lubelskie",
        "bialski,biłgorajski,chełmski,hrubieszowski,janowski,krasnostawski,kraśnicki,\
         lubartowski,lubelski,łęczyński,łukowski,opolski,parczewski,puławski,radzyński,\
         rycki,świdnicki,tomaszowski,włodawski,zamojski",
        "Biała Podlaska,Chełm,Lublin,Zamość",
    ),
    (
        "lubuskie",
        "gorzowski,krośnieński,międzyrzecki,nowosolski,słubicki,strzelecko-drezdenecki,\
         sulęciński,świebodziński,zielonogórski,żagański,żarski,wschowski",
        "Gorzów Wielkopolski,Zielona Góra",
    ),
    (
        "łódzkie",
        "bełchatowski,kutnowski,łaski,łęczycki,łowicki,łódzki wschodni,opoczyński,\
         pabianicki,pajęczański,piotrkowski,poddębicki,radomszczański,rawski,sieradzki,\
         skierniewicki,tomaszowski,wieluński,wieruszowski,zduńskowolski,zgierski,\
         brzeziński",
        "Łódź,Piotrków Trybunalski,Skierniewice",
    ),
    (
        "małopolskie",
        "bocheński,brzeski,chrzanowski,dąbrowski,gorlicki,krakowski,limanowski,\
         miechowski,myślenicki,nowosądecki,nowotarski,olkuski,oświęcimski,proszowicki,\
         suski,tarnowski,tatrzański,wadowicki,wielicki",
        "Kraków,Nowy Sącz,Tarnów",
    ),
    (
        "mazowieckie",
        "białobrzeski,ciechanowski,garwoliński,gostyniński,grodziski,grójecki,\
         kozienicki,legionowski,lipski,łosicki,makowski,miński,mławski,nowodworski,\
         ostrołęcki,ostrowski,otwocki,piaseczyński,płocki,płoński,pruszkowski,\
         przasnyski,przysuski,pułtuski,radomski,siedlecki,sierpecki,sochaczewski,\
         sokołowski,szydłowiecki,-,warszawski zachodni,węgrowski,wołomiński,wyszkowski,\
         zwoleński,żuromiński,żyrardowski",
        "Ostrołęka,Płock,Radom,Siedlce,Warszawa",
    ),
    (
        "opolskie",
        "brzeski,głubczycki,kędzierzyńsko-kozielski,kluczborski,krapkowicki,\
         namysłowski,nyski,oleski,opolski,prudnicki,strzelecki",
        "Opole",
    ),
    (
        "podkarpackie",
        "bieszczadzki,brzozowski,dębicki,jarosławski,jasielski,kolbuszowski,\
         krośnieński,leżajski,lubaczowski,łańcucki,mielecki,niżański,przemyski,\
         przeworski,ropczycko-sędziszowski,rzeszowski,sanocki,stalowowolski,\
         strzyżowski,tarnobrzeski,leski",
        "Krosno,Przemyśl,Rzeszów,Tarnobrzeg",
    ),
    (
        "podlaskie",
        "augustowski,białostocki,bielski,grajewski,hajnowski,kolneński,łomżyński,\
         moniecki,sejneński,siemiatycki,sokólski,suwalski,wysokomazowiecki,zambrowski",
        "Białystok,Łomża,Suwałki",
    ),
    (
        "pomorskie",
        "bytowski,chojnicki,człuchowski,gdański,kartuski,kościerski,kwidzyński,\
         lęborski,malborski,nowodworski,pucki,słupski,starogardzki,tczewski,\
         wejherowski,sztumski",
        "Gdańsk,Gdynia,Słupsk,Sopot",
    ),
    (
        "śląskie",
        "będziński,bielski,cieszyński,częstochowski,gliwicki,kłobucki,lubliniecki,\
         mikołowski,myszkowski,pszczyński,raciborski,rybnicki,tarnogórski,\
         bieruńsko-lędziński,wodzisławski,zawierciański,żywiecki",
        "Bielsko-Biała,Bytom,Chorzów,Częstochowa,Dąbrowa Górnicza,Gliwice,\
         Jastrzębie-Zdrój,Jaworzno,Katowice,Mysłowice,Piekary Śląskie,Ruda Śląska,\
         Rybnik,Siemianowice Śląskie,Sosnowiec,Świętochłowice,Tychy,Zabrze,Żory",
    ),
    (
        "świętokrzyskie",
        "buski,jędrzejowski,kazimierski,kielecki,konecki,opatowski,ostrowiecki,\
         pińczowski,sandomierski,skarżyski,starachowicki,staszowski,włoszczowski",
        "Kielce",
    ),
    (
        "warmińsko-mazurskie",
        "bartoszycki,braniewski,działdowski,elbląski,ełcki,giżycki,iławski,kętrzyński,\
         lidzbarski,mrągowski,nidzicki,nowomiejski,olecki,olsztyński,ostródzki,piski,\
         szczycieński,gołdapski,węgorzewski",
        "Elbląg,Olsztyn",
    ),
    (
        "wielkopolskie",
        "chodzieski,czarnkowsko-trzcianecki,gnieźnieński,gostyński,grodziski,\
         jarociński,kaliski,kępiński,kolski,koniński,kościański,krotoszyński,\
         leszczyński,międzychodzki,nowotomyski,obornicki,ostrowski,ostrzeszowski,\
         pilski,pleszewski,poznański,rawicki,słupecki,szamotulski,średzki,śremski,\
         turecki,wągrowiecki,wolsztyński,wrzesiński,złotowski",
        "Kalisz,Konin,Leszno,Poznań",
    ),
    (
        "zachodniopomorskie",
        "białogardzki,choszczeński,drawski,goleniowski,gryficki,gryfiński,kamieński,\
         kołobrzeski,koszaliński,myśliborski,policki,pyrzycki,sławieński,stargardzki,\
         szczecinecki,świdwiński,wałecki,łobeski",
        "Koszalin,Szczecin,Świnoujście",
    ),
];

/// With more counties than this, those of a voivodeship are counted, not
/// named, unless they are `FEW`.
const NAMED: usize = 40;
const FEW: usize = 5;
/// More regions than this of another country are not named.
const REGIONS: usize = 25;
/// How long the text of a warning may be.
const LONGEST: usize = 1_500;

#[derive(Debug, PartialEq)]
enum Source {
    /// IMGW, weather.
    Weather,
    /// IMGW, rivers.
    Water,
    /// The regional warning system: the region and the kind in its address.
    Regional(String, String),
    MeteoAlarm,
    /// Magnetic storms.
    Storms,
}

fn source(url: &str) -> Option<Source> {
    let url = url::Url::parse(url).ok()?;
    if crate::aurora::is_alerts(&url) {
        return Some(Source::Storms);
    }
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    let plain = |word: &str| word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    match (url.host_str()?, parts.as_slice()) {
        ("danepubliczne.imgw.pl", ["api", "data", "warningsmeteo"]) => Some(Source::Weather),
        ("danepubliczne.imgw.pl", ["api", "data", "warningshydro"]) => Some(Source::Water),
        ("komunikaty.tvp.pl", ["komunikaty", region, kind, ..])
            if plain(region) && plain(kind) && *kind != "detale" =>
        {
            Some(Source::Regional(region.to_lowercase(), kind.to_lowercase()))
        }
        ("feeds.meteoalarm.org", ["api", "v1", "warnings", list]) if list.starts_with("feeds-") => {
            Some(Source::MeteoAlarm)
        }
        _ => None,
    }
}

pub fn is_warnings(url: &str) -> bool {
    source(url).is_some()
}

/// The list behind the page of the regional warning system.
pub fn api(url: &str) -> Option<String> {
    match source(url)? {
        Source::Regional(region, kind) => Some(format!(
            "https://komunikaty.tvp.pl/komunikaty/{region}/{kind}/0?_format=json"
        )),
        _ => None,
    }
}

/// While no warning is in force, IMGW answers with an error and a word on it
/// (404, `{"status":false,"message":"…"}`): an empty list, not a broken one,
/// or the first warning after it would count as the first check of the feed.
pub fn none_now(url: &str, status: u16, body: &str) -> bool {
    status == 404
        && matches!(source(url), Some(Source::Weather | Source::Water))
        && serde_json::from_str::<Value>(body).is_ok_and(|said| said["status"] == json!(false))
}

/// A valid answer, also when there is no warning.
pub fn answered(url: &str, body: &Body) -> bool {
    let Some(json) = &body.json else {
        return false;
    };
    match source(url) {
        Some(Source::Weather | Source::Water) => {
            json.is_array() || get(json, "status") == &json!(false)
        }
        Some(Source::Regional(..)) => get(json, "newses").is_array(),
        Some(Source::MeteoAlarm) => get(json, "warnings").is_array(),
        Some(Source::Storms) => json.is_array(),
        None => false,
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    parse_at(url, body, Utc::now())
}

fn parse_at(url: &str, body: &Body, now: DateTime<Utc>) -> Vec<Value> {
    let (Some(source), Some(json)) = (source(url), &body.json) else {
        return Vec::new();
    };
    let asked = Asked::of(url);
    let mut entries: Vec<Value> = match source {
        Source::Weather => list(json).filter_map(|w| weather(w, &asked)).collect(),
        Source::Water => list(json).filter_map(|w| water(w, &asked)).collect(),
        Source::Regional(region, kind) => list(get(json, "newses"))
            .filter_map(|message| regional(message, &region, &kind, asked.level))
            .collect(),
        Source::MeteoAlarm => meteoalarm(url, json, &asked, now),
        Source::Storms => {
            let storms = crate::aurora::storms(json, asked.kp).into_iter();
            let asked_for = storms.filter(|storm| storm.level >= asked.level);
            asked_for.map(Warning::entry).collect()
        }
    };
    entries.sort_by(|a, b| b["isoDate"].as_str().cmp(&a["isoDate"].as_str()));
    entries
}

// --- what is asked for ------------------------------------------------------

#[derive(Default)]
struct Asked {
    /// Regions as they are written.
    words: Vec<String>,
    /// The Polish ones among them, by number: two digits or four.
    codes: Vec<String>,
    /// From this level on.
    level: u8,
    /// Magnetic storms from this index on.
    kp: u8,
    language: Option<String>,
}

impl Asked {
    fn of(url: &str) -> Asked {
        let mut asked = Asked::default();
        let fragment = url.split_once('#').map_or("", |(_, fragment)| fragment);
        let fragment = crate::text::percent_decode_lossy(fragment);
        for word in fragment.split([',', '&']).map(str::trim) {
            match word.split_once('=').map(|(key, value)| (fold(key), value)) {
                Some((key, value)) if matches!(key.as_str(), "level" | "stopien") => {
                    asked.level = value.trim().parse().unwrap_or(0);
                }
                Some((key, value)) if key == "kp" => {
                    asked.kp = value.trim().parse().unwrap_or(0);
                }
                Some((key, value)) if key == "lang" => {
                    asked.language = Some(value.trim().to_lowercase());
                }
                None if !word.is_empty() => {
                    asked.codes.extend(numbers(word));
                    asked.words.push(word.to_string());
                }
                _ => {}
            }
        }
        asked
    }

    /// Whether a county (or a voivodeship, for rivers) is one that is asked
    /// for. Everything is when nothing known is asked for: too many warnings
    /// are better than none.
    fn has(&self, code: &str) -> bool {
        let meant = |asked: &String| match asked.len() <= code.len() {
            true => code.starts_with(asked.as_str()),
            false => asked.starts_with(code),
        };
        self.codes.is_empty() || self.codes.iter().any(meant)
    }
}

/// What is wrong with the regions of an address, for the check of the
/// configuration: with a slip in its name a county would have no warnings, or
/// all of them.
pub fn problem(url: &str) -> Option<String> {
    let source = source(url)?;
    let asked = Asked::of(url);
    let unknown = asked.words.iter().find(|word| numbers(word).is_empty());
    match source {
        Source::Weather | Source::Water => unknown.map(|word| {
            format!(
                "\"{word}\" is no county or voivodeship of Poland, so {url} is read as without it"
            )
        }),
        Source::Regional(..) => asked.words.first().map(|word| {
            format!("\"{word}\" after # does nothing in {url}: its region is in the address")
        }),
        Source::MeteoAlarm => None,
        Source::Storms => asked.words.first().map(|word| {
            format!("\"{word}\" after # does nothing in {url}: storms are asked for with #kp=6")
        }),
    }
}

/// Small letters without Polish marks, words apart by one space.
fn fold(text: &str) -> String {
    let small = text.to_lowercase();
    let plain = small.chars().map(|c| match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        '-' | '_' | '+' | '.' => ' ',
        other => other,
    });
    let plain: String = plain.collect();
    js::collapse_ws(&plain).trim().to_string()
}

/// The counties of a voivodeship with their numbers in it.
fn counties(names: &(&str, &'static str, &'static str)) -> Vec<(usize, &'static str)> {
    let from = |first: usize, names: &'static str| (first..).zip(names.split(','));
    let all = from(1, names.1).chain(from(61, names.2));
    all.filter(|(_, name)| *name != "-").collect()
}

/// The numbers that a word stands for: a number, a county or a voivodeship.
/// (Ten names have two counties: both, then.)
fn numbers(word: &str) -> Vec<String> {
    let mut word = fold(word);
    for kind in ["powiat ", "wojewodztwo ", "woj ", "miasto ", "m "] {
        if let Some(name) = word.strip_prefix(kind) {
            word = name.to_string();
        }
    }
    let digits = word.bytes().all(|b| b.is_ascii_digit());
    let mut found = Vec::new();
    for (at, region) in POLAND.iter().enumerate() {
        let region_code = format!("{:02}", 2 * at + 2);
        if fold(region.0) == word || region_code == word {
            return vec![region_code];
        }
        for (number, name) in counties(region) {
            let code = format!("{region_code}{number:02}");
            if (digits && code == word) || (!digits && fold(name) == word) {
                found.push(code);
            }
        }
    }
    found
}

/// "pomorskie: chojnicki, tczewski; całe: opolskie, śląskie".
fn places(codes: &[&str]) -> String {
    let (mut whole, mut parts) = (Vec::new(), Vec::new());
    let many = codes.len() > NAMED;
    for (at, region) in POLAND.iter().enumerate() {
        let own = format!("{:02}", 2 * at + 2);
        let all = counties(region);
        let named: Vec<&str> = all
            .iter()
            .filter(|(number, _)| codes.contains(&format!("{own}{number:02}").as_str()))
            .map(|(_, name)| *name)
            .collect();
        match named.len() {
            0 => {}
            count if count == all.len() => whole.push(region.0),
            count if many && count > FEW => parts.push(match pick("", "pl") {
                "" => format!("{} ({count} of {} counties)", region.0, all.len()),
                _ => format!("{} ({count} z {} powiatów)", region.0, all.len()),
            }),
            _ => parts.push(format!("{}: {}", region.0, named.join(", "))),
        }
    }
    if !whole.is_empty() {
        parts.insert(
            0,
            format!("{}: {}", pick("all of", "całe"), whole.join(", ")),
        );
    }
    parts.join("; ")
}

// --- entries ----------------------------------------------------------------

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Text as it is, or a number as text.
fn text(value: &Value) -> String {
    let text = match value {
        Value::Number(number) => number.to_string(),
        value => js::trimmed_str(value).unwrap_or("").to_string(),
    };
    crate::text::clean_invisible(&text).trim().to_string()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Paragraphs of plain text.
fn paragraphs(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.map(|line| format!("<p>{}</p>", html(line))).collect()
}

/// A time in Poland ("2026-12-25 22:00:00"), as it is written there: one hour
/// ahead of UTC, two in summer (from the last Sunday of March to that of
/// October, 1:00 UTC). None for the year 9999, "until further notice".
fn in_poland(value: &Value) -> Option<DateTime<Utc>> {
    let at = NaiveDateTime::parse_from_str(value.as_str()?.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    if !(2000..2200).contains(&at.year()) {
        return None;
    }
    let last_sunday = |month: u32| {
        let last = NaiveDate::from_ymd_opt(at.year(), month, 31)?;
        let back = Duration::days(last.weekday().num_days_from_sunday().into());
        (last - back).and_hms_opt(1, 0, 0)
    };
    let in_summer = at - Duration::hours(2);
    let summer = last_sunday(3)? <= in_summer && in_summer < last_sunday(10)?;
    let utc = if summer {
        in_summer
    } else {
        at - Duration::hours(1)
    };
    Some(Utc.from_utc_datetime(&utc))
}

/// One warning, before it is an entry.
#[derive(Default)]
pub struct Warning {
    pub key: String,
    pub title: String,
    /// 1–3, 0 for none.
    pub level: u8,
    /// HTML.
    pub body: String,
    pub link: String,
    pub author: String,
    pub issued: Option<DateTime<Utc>>,
    pub from: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    /// Voivodeships or the like, for `Filter` and the tags of a forum.
    pub regions: Vec<String>,
}

impl Warning {
    fn entry(self) -> Value {
        let title = match self.level {
            0 => self.title,
            level => format!("{} {}", light(level), self.title),
        };
        let iso = |at: Option<DateTime<Utc>>| at.map(crate::text::iso);
        let mut categories = vec![pick("Warning", "Ostrzeżenie").to_string()];
        categories.extend(self.regions);
        categories.dedup();
        json!({
            "title": title,
            "link": self.link,
            "contentSnippet": crate::parsers::snippet(&self.body, 500),
            "contentText": crate::parsers::rich(&self.body),
            "isoDate": iso(self.issued.or(self.from)),
            "enclosure": Value::Null,
            "author": self.author,
            "guid": self.key,
            "identityKey": self.key,
            // All there is: no article to read for more.
            "whole": true,
            "categories": categories,
            "offer": { "status": "In force", "starts": iso(self.from), "until": iso(self.until) },
        })
    }
}

/// Where a warning is in force, as the last line of its text says it.
pub fn place(entry: &Value) -> Option<String> {
    if js::path(entry, &["offer", "status"]) != "In force" {
        return None;
    }
    let text = js::trimmed_str(get(entry, "contentText"))?;
    let last = text.rsplit('\n').next()?;
    let place = ["**Where:** ", "**Gdzie:** "]
        .iter()
        .find_map(|name| last.strip_prefix(name))?;
    Some(place.replace('\\', ""))
}

fn light(level: u8) -> &'static str {
    match level {
        1 => "🟡",
        2 => "🟠",
        _ => "🔴",
    }
}

/// "Gęsta mgła – 1. stopień".
fn graded(event: &str, level: u8) -> String {
    match (level, pick("", "pl")) {
        (0, _) => event.to_string(),
        (level, "") => format!("{event} – level {level}"),
        (level, _) => format!("{event} – {level}. stopień"),
    }
}

/// "**Where:** …".
fn named(name: &str, said: &str) -> String {
    match said.is_empty() {
        true => String::new(),
        false => format!("<p>**{name}:** {}</p>", html(said)),
    }
}

fn whose() -> String {
    let worked = pick("data processed", "dane przetworzone");
    format!("Instytut Meteorologii i Gospodarki Wodnej – PIB ({worked})")
}

/// What IMGW says of a warning: what is to come, how sure it is, a remark.
fn said(what: &Value, probability: &Value, remark: &Value) -> String {
    let mut body = paragraphs(&text(what));
    let sure = text(probability);
    if !sure.is_empty() && sure.bytes().all(|b| b.is_ascii_digit()) {
        let name = pick("Probability", "Prawdopodobieństwo");
        body.push_str(&named(name, &format!("{sure}%")));
    }
    let remark = text(remark);
    if !matches!(remark.trim_end_matches('.'), "" | "Brak") {
        body.push_str(&paragraphs(&remark));
    }
    body
}

fn weather(warning: &Value, asked: &Asked) -> Option<Value> {
    let (id, event) = (
        text(get(warning, "id")),
        text(get(warning, "nazwa_zdarzenia")),
    );
    if id.is_empty() || event.is_empty() {
        return None;
    }
    let level = text(get(warning, "stopien")).parse().unwrap_or(0).min(3);
    let codes: Vec<&str> = list(get(warning, "teryt"))
        .filter_map(Value::as_str)
        .filter(|code| asked.has(code))
        .collect();
    if codes.is_empty() || level < asked.level {
        return None;
    }
    let body = said(
        get(warning, "tresc"),
        get(warning, "prawdopodobienstwo"),
        get(warning, "komentarz"),
    ) + &named(pick("Where", "Gdzie"), &places(&codes));
    Some(
        Warning {
            title: graded(&event, level),
            level,
            body,
            // (Its own page of all warnings; the number tells posts apart.)
            link: format!("https://meteo.imgw.pl/dyn/?osmet=true#{}", slug(&id)),
            key: format!("imgw:{id}"),
            author: whose(),
            issued: in_poland(get(warning, "opublikowano")),
            from: in_poland(get(warning, "obowiazuje_od")),
            until: in_poland(get(warning, "obowiazuje_do")),
            regions: voivodeships(&codes),
        }
        .entry(),
    )
}

fn voivodeships(codes: &[&str]) -> Vec<String> {
    let has = |own: String| codes.iter().any(|code| code.starts_with(&own));
    let known = POLAND.iter().enumerate();
    known
        .filter(|(at, _)| has(format!("{:02}", 2 * at + 2)))
        .map(|(_, region)| region.0.to_string())
        .collect()
}

fn slug(id: &str) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    id.chars().map(plain).collect()
}

fn water(warning: &Value, asked: &Asked) -> Option<Value> {
    let (number, event) = (text(get(warning, "numer")), text(get(warning, "zdarzenie")));
    let issued = text(get(warning, "opublikowano"));
    if number.is_empty() || event.is_empty() {
        return None;
    }
    // (A drought is "-1".)
    let level = text(get(warning, "stopień")).parse().unwrap_or(0).min(3);
    let areas: Vec<(String, String)> = list(get(warning, "obszary"))
        .map(|area| (text(get(area, "wojewodztwo")), text(get(area, "opis"))))
        .filter(|(region, _)| {
            let codes = numbers(region);
            codes.is_empty() || codes.iter().any(|code| asked.has(code))
        })
        .collect();
    if areas.is_empty() || level < asked.level {
        return None;
    }
    let office = text(get(warning, "biuro"));
    let key = crate::parsers::fnv(&format!("{office}\n{issued}"));
    // "pomorskie, zlewnia Raduni, susza hydrologiczna": the rest is said.
    let mut whereabouts: Vec<String> = Vec::new();
    for (_, area) in &areas {
        let area = area.strip_suffix(&event.to_lowercase()).unwrap_or(area);
        let area = area.trim_end_matches([' ', ',']).to_string();
        if !whereabouts.contains(&area) {
            whereabouts.push(area);
        }
    }
    let mut regions: Vec<String> = areas.into_iter().map(|(region, _)| region).collect();
    regions.sort();
    regions.dedup();
    let body = said(
        get(warning, "przebieg"),
        get(warning, "prawdopodobienstwo"),
        get(warning, "komentarz"),
    ) + &named(pick("Where", "Gdzie"), &whereabouts.join("; "));
    Some(
        Warning {
            title: graded(&event, level),
            level,
            body,
            link: format!(
                "https://hydro.imgw.pl/#/map?warn=hydro&nr={}-{key}",
                slug(&number)
            ),
            key: format!("imgw-hydro:{number}:{key}"),
            author: whose(),
            issued: in_poland(get(warning, "opublikowano")),
            from: in_poland(get(warning, "data_od")),
            until: in_poland(get(warning, "data_do")),
            regions,
        }
        .entry(),
    )
}

/// A message of the regional warning system (RSO): weather and water, roads,
/// drinking water, air, what the police and offices warn of.
fn regional(message: &Value, region: &str, kind: &str, from_level: u8) -> Option<Value> {
    let (id, title) = (text(get(message, "id")), text(get(message, "title")));
    if id.is_empty() || title.is_empty() {
        return None;
    }
    // "Gęsta mgła/1".
    let (event, level) = match title.rsplit_once('/') {
        Some((event, level)) => match level.trim().parse::<u8>() {
            Ok(level @ 1..=3) => (event.trim().to_string(), level),
            _ => (title.clone(), 0),
        },
        None => (title.clone(), 0),
    };
    if level < from_level {
        return None;
    }
    let (short, long) = (
        text(get(message, "shortcut")),
        text(get(message, "content")),
    );
    let mut body = String::new();
    // The summary, unless the text (or the title) says it.
    let told = |by: &str| fold(by).contains(fold(&short).trim_end_matches(' '));
    if !told(&long) && !told(&title) {
        body.push_str(&paragraphs(&short));
    }
    body.push_str(&paragraphs(&long));
    let regions: Vec<String> = get(message, "provinces")
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, province)| text(get(province, "name")).to_lowercase())
        .filter(|name| !name.is_empty())
        .collect();
    if region == "wszystkie" {
        body.push_str(&named(pick("Where", "Gdzie"), &regions.join(", ")));
    }
    let degrees = |key: &str| {
        let at: f64 = text(get(message, key)).parse().ok()?;
        (at != 0.0 && at.abs() <= 180.0).then(|| format!("{at:.4}"))
    };
    if let (Some(north), Some(east)) = (degrees("latitude"), degrees("longitude")) {
        body.push_str(&format!(
            "<p><a href=\"https://www.openstreetmap.org/?mlat={north}&amp;mlon={east}#map=13/{north}/{east}\">{}</a></p>",
            pick("On the map", "Na mapie")
        ));
    }
    let page = format!("https://komunikaty.tvp.pl/komunikaty/{region}/{kind}");
    Some(
        Warning {
            title: graded(&event, level),
            level,
            body,
            link: format!("{page}#{}", slug(&id)),
            // As the list was read before it had a parser of its own.
            key: format!("{page}/0?_format=json#{id}"),
            author: "Regionalny System Ostrzegania".into(),
            issued: in_poland(get(message, "created_at")),
            from: in_poland(get(message, "valid_from")),
            until: in_poland(get(message, "valid_to")),
            regions,
        }
        .entry(),
    )
}

/// The same thing in several regions, which MeteoAlarm lists one by one.
struct Group<'a> {
    info: &'a Value,
    level: u8,
    /// The number and the name of each region.
    areas: Vec<(String, String)>,
    issued: Option<DateTime<Utc>>,
}

fn meteoalarm(url: &str, json: &Value, asked: &Asked, now: DateTime<Utc>) -> Vec<Value> {
    let mut groups: Vec<Group> = Vec::new();
    for warning in list(get(json, "warnings")) {
        let alert = get(warning, "alert");
        let actual = get(alert, "status").as_str().is_none_or(|s| s == "Actual");
        if !actual || get(alert, "msgType") == &json!("Cancel") {
            continue;
        }
        let Some(info) = in_language(get(alert, "info"), asked.language.as_deref()) else {
            continue;
        };
        let over = time(get(info, "expires")).is_some_and(|until| until <= now);
        let clear = list(get(info, "responseType")).any(|kind| kind == &json!("AllClear"));
        let level = awareness(info);
        if over || clear || level == 0 || level < asked.level {
            continue;
        }
        let mut areas: Vec<(String, String)> = list(get(info, "area"))
            .map(|area| (code(area), text(get(area, "areaDesc"))))
            .collect();
        if !asked.words.is_empty() {
            areas.retain(|(code, name)| {
                let name = fold(name);
                let named =
                    |word: &String| code.eq_ignore_ascii_case(word) || name.contains(&fold(word));
                asked.words.iter().any(named)
            });
        }
        if areas.is_empty() {
            continue;
        }
        let same = |group: &&mut Group| {
            let fields = ["event", "description", "onset", "expires"];
            group.level == level && fields.iter().all(|f| get(group.info, f) == get(info, f))
        };
        let issued = time(get(alert, "sent"));
        match groups.iter_mut().find(same) {
            Some(group) => {
                for area in areas {
                    if !group.areas.contains(&area) {
                        group.areas.push(area);
                    }
                }
                group.issued = group.issued.max(issued);
            }
            None => groups.push(Group {
                info,
                level,
                areas,
                issued,
            }),
        }
    }
    let country = url.split('#').next().unwrap_or(url);
    let country = country.rsplit("feeds-").next().unwrap_or("").to_string();
    let entries = groups.into_iter();
    entries.map(|group| group.entry(&country)).collect()
}

impl Group<'_> {
    fn entry(mut self, country: &str) -> Value {
        self.areas.sort();
        let info = self.info;
        let event = text(get(info, "event"));
        let polish = |(code, _): &(String, String)| {
            code.len() == 6 && code.starts_with("PL") && !numbers(&code[2..]).is_empty()
        };
        let whereabouts = if self.areas.iter().all(polish) {
            let codes: Vec<&str> = self.areas.iter().map(|(code, _)| &code[2..]).collect();
            places(&codes)
        } else {
            let names: Vec<&str> = self.areas.iter().map(|(_, name)| name.as_str()).collect();
            let shown = &names[..names.len().min(REGIONS)];
            let rest = names.len() - shown.len();
            let more = match (rest, pick("", "pl")) {
                (0, _) => String::new(),
                (rest, "") => format!(" and {rest} more"),
                (rest, _) => format!(" i jeszcze {rest}"),
            };
            format!("{}{more}", shown.join(", "))
        };
        let mut body = paragraphs(&short(&text(get(info, "description"))));
        let advice = paragraphs(&short(&text(get(info, "instruction"))));
        if !advice.is_empty() {
            let name = pick("What to do", "Co robić");
            body.push_str(&format!("<p>**{name}:**</p>{advice}"));
        }
        body.push_str(&named(pick("Where", "Gdzie"), &whereabouts));
        // A warning is issued again every few hours under another number:
        // what makes it a new one is another end, level or region.
        let mut marks = vec![country.to_string(), kind(info), self.level.to_string()];
        marks.push(text(get(info, "expires")));
        marks.extend(self.areas.iter().map(|(code, name)| match code.as_str() {
            "" => name.clone(),
            code => code.to_string(),
        }));
        let key = crate::parsers::fnv(&marks.join("\n"));
        let page = Some(text(get(info, "web"))).filter(|page| page.starts_with("https://"));
        let page = page.unwrap_or_else(|| "https://meteoalarm.org/".into());
        let page = page.split('#').next().unwrap_or(&page).to_string();
        let sender = text(get(info, "senderName"));
        Warning {
            // (The event names its level in most languages.)
            title: event,
            level: self.level,
            body,
            link: format!("{page}#{key}"),
            key: format!("meteoalarm:{key}"),
            author: match sender.is_empty() {
                true => "MeteoAlarm".to_string(),
                false => format!("{sender} (MeteoAlarm)"),
            },
            issued: self.issued,
            from: time(get(info, "onset")),
            until: time(get(info, "expires")),
            regions: vec![kind(info)],
        }
        .entry()
    }
}

fn short(text: &str) -> String {
    match text.chars().count() > LONGEST {
        true => text.chars().take(LONGEST).collect::<String>() + "…",
        false => text.to_string(),
    }
}

/// The text in the language that is asked for, else in that of the posts, in
/// English, in the first.
fn in_language<'a>(infos: &'a Value, wanted: Option<&str>) -> Option<&'a Value> {
    let find = |language: &str| {
        list(infos).find(|info| {
            let own = get(info, "language").as_str().unwrap_or("").to_lowercase();
            own == language || own.split('-').next() == Some(language)
        })
    };
    let found = wanted.and_then(find);
    found
        .or_else(|| find(pick("en", "pl")))
        .or_else(|| find("en"))
        .or_else(|| list(infos).next())
}

fn parameter<'a>(info: &'a Value, name: &str) -> Option<&'a str> {
    let mut all = list(get(info, "parameter"));
    let found = all.find(|parameter| get(parameter, "valueName") == &json!(name))?;
    get(found, "value").as_str()
}

/// "2; yellow; Moderate" is level 1 of three; green is none.
fn awareness(info: &Value) -> u8 {
    let level = parameter(info, "awareness_level").and_then(|v| v.split(';').next());
    let level = level.and_then(|level| level.trim().parse::<u8>().ok());
    match (level, get(info, "severity").as_str()) {
        (Some(level), _) => level.saturating_sub(1).min(3),
        (None, Some("Extreme")) => 3,
        (None, Some("Severe")) => 2,
        (None, Some("Moderate")) => 1,
        _ => 0,
    }
}

/// "Fog", "Wind": the same word in all languages.
fn kind(info: &Value) -> String {
    let kind = parameter(info, "awareness_type").and_then(|v| v.split(';').nth(1));
    let kind = kind.map(str::trim).filter(|kind| !kind.is_empty());
    kind.map_or_else(|| text(get(info, "event")), str::to_string)
}

fn code(area: &Value) -> String {
    let mut codes = list(get(area, "geocode"));
    let own = codes.find(|code| get(code, "valueName") == &json!("EMMA_ID"));
    let first = || list(get(area, "geocode")).next();
    own.or_else(first)
        .map(|code| text(get(code, "value")))
        .unwrap_or_default()
}

fn time(value: &Value) -> Option<DateTime<Utc>> {
    crate::text::parse_date_str(value.as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::in_polish;

    const METEO: &str = "https://danepubliczne.imgw.pl/api/data/warningsmeteo";
    const HYDRO: &str = "https://danepubliczne.imgw.pl/api/data/warningshydro";
    const EUROPE: &str = "https://feeds.meteoalarm.org/api/v1/warnings/feeds-";

    fn read(url: &str, json: &Value) -> Vec<Value> {
        let now = crate::text::parse_date_str("2026-12-25T18:00:00Z").unwrap();
        parse_at(url, &Body::new(json.to_string()), now)
    }

    fn at(text: &str) -> Option<String> {
        in_poland(&json!(text)).map(crate::text::iso)
    }

    #[test]
    fn the_table_of_counties() {
        let count = |region| counties(region).len();
        assert_eq!(POLAND.iter().map(count).sum::<usize>(), 380);
        let of = |word: &str| numbers(word).join(" ");
        for (word, codes) in [
            ("tczewski", "2214"),
            ("Powiat Tczewski", "2214"),
            ("Łódź", "1061"),
            ("lodz", "1061"),
            ("m. Warszawa", "1465"),
            ("warszawski-zachodni", "1432"),
            ("żyrardowski", "1438"),
            ("Wałbrzych", "0265"),
            ("żywiecki", "2417"),
            ("łobeski", "3218"),
            ("pomorskie", "22"),
            ("woj. warmińsko-mazurskie", "28"),
            ("22", "22"),
            ("2262", "2262"),
            // Two counties of one name.
            ("bielski", "2003 2402"),
            // Numbers that are not used (any more).
            ("1431", ""),
            ("0263", ""),
            ("2299", ""),
            ("01", ""),
            ("tczew", ""),
            ("", ""),
        ] {
            assert_eq!(of(word), codes, "{word}");
        }
    }

    #[test]
    fn times_of_poland() {
        for (local, utc) in [
            ("2026-12-25 22:00:00", "2026-12-25T21:00:00.000Z"),
            ("2026-07-03 09:25:00", "2026-07-03T07:25:00.000Z"),
            // The clocks go forward on 29 March 2026 and back on 25 October.
            ("2026-03-29 01:59:59", "2026-03-29T00:59:59.000Z"),
            ("2026-03-29 03:00:00", "2026-03-29T01:00:00.000Z"),
            ("2026-10-25 01:59:59", "2026-10-24T23:59:59.000Z"),
            ("2026-10-25 03:00:00", "2026-10-25T02:00:00.000Z"),
            ("2027-03-28 03:00:00", "2027-03-28T01:00:00.000Z"),
        ] {
            assert_eq!(at(local).as_deref(), Some(utc), "{local}");
        }
        assert_eq!(at("9999-12-31 23:59:59"), None);
        assert_eq!(at("2026-12-25"), None);
        assert_eq!(in_poland(&Value::Null), None);
    }

    fn fog(id: &str, level: &str, counties: Value) -> Value {
        json!({ "id": id, "nazwa_zdarzenia": "Gęsta mgła", "stopien": level,
                "prawdopodobienstwo": "70", "obowiazuje_do": "2026-12-26 09:00:00",
                "obowiazuje_od": "2026-12-25 22:00:00", "opublikowano": "2026-12-25 12:10:00",
                "tresc": "Miejscami prognozuje się gęste mgły.", "komentarz": "Brak.",
                "biuro": "Centralne Biuro Prognoz Meteorologicznych w Warszawie",
                "teryt": counties })
    }

    #[test]
    fn weather_of_poland() {
        let list = json!([
            fog(
                "Sk20261225111033190",
                "1",
                json!(["2214", "2262", "0405", "0999"])
            ),
            fog("Sk20261225111037394", "2", json!(["3201"])),
        ]);
        let items = in_polish(|| read(METEO, &list));
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0],
            json!({
                "title": "🟡 Gęsta mgła – 1. stopień",
                "link": "https://meteo.imgw.pl/dyn/?osmet=true#Sk20261225111033190",
                "contentSnippet": items[0]["contentSnippet"],
                "contentText": "Miejscami prognozuje się gęste mgły.\n**Prawdopodobieństwo:** 70%\n**Gdzie:** kujawsko-pomorskie: golubsko-dobrzyński; pomorskie: tczewski, Gdynia",
                "isoDate": "2026-12-25T11:10:00.000Z",
                "enclosure": null,
                "author": "Instytut Meteorologii i Gospodarki Wodnej – PIB (dane przetworzone)",
                "guid": "imgw:Sk20261225111033190",
                "identityKey": "imgw:Sk20261225111033190",
                "whole": true,
                "categories": ["Ostrzeżenie", "kujawsko-pomorskie", "pomorskie"],
                "offer": { "status": "In force", "starts": "2026-12-25T21:00:00.000Z", "until": "2026-12-26T08:00:00.000Z" },
            })
        );
        let titles = |url: &str| -> Vec<String> {
            let items = read(url, &list);
            items.iter().map(|item| text(&item["title"])).collect()
        };
        let (yellow, orange) = ("🟡 Gęsta mgła – level 1", "🟠 Gęsta mgła – level 2");
        for (asked, expected) in [
            ("", vec![yellow, orange]),
            ("#tczewski", vec![yellow]),
            ("#2214", vec![yellow]),
            ("#22", vec![yellow]),
            ("#Pomorskie, zachodniopomorskie", vec![yellow, orange]),
            ("#%C5%82obeski", vec![]),
            ("#bia%C5%82ogardzki", vec![orange]),
            ("#level=2", vec![orange]),
            ("#pomorskie,level=2", vec![]),
            // Nothing that is known: as without it.
            ("#tczew", vec![yellow, orange]),
        ] {
            assert_eq!(titles(&format!("{METEO}{asked}")), expected, "{asked}");
        }
        // Only the counties that are asked for are named.
        let one = &read(&format!("{METEO}#tczewski"), &list)[0];
        assert!(text(&one["contentText"]).ends_with("**Where:** pomorskie: tczewski"));
        assert_eq!(one["identityKey"], "imgw:Sk20261225111033190");
    }

    #[test]
    fn many_counties_are_counted() {
        let every: Vec<String> = POLAND
            .iter()
            .enumerate()
            .flat_map(|(at, region)| {
                let code = move |(n, _)| format!("{:02}{n:02}", 2 * at + 2);
                counties(region).into_iter().map(code)
            })
            .collect();
        let of = |from: usize, to: usize| {
            let codes: Vec<&str> = every[from..to].iter().map(String::as_str).collect();
            in_polish(|| places(&codes))
        };
        assert_eq!(of(0, 2), "dolnośląskie: bolesławiecki, dzierżoniowski");
        assert_eq!(of(0, 30), "całe: dolnośląskie");
        assert_eq!(
            of(0, 32),
            "całe: dolnośląskie; kujawsko-pomorskie: aleksandrowski, brodnicki"
        );
        assert_eq!(
            of(0, 65),
            "całe: dolnośląskie, kujawsko-pomorskie; lubelskie (12 z 24 powiatów)"
        );
        // A few are named among many.
        assert_eq!(
            of(0, 55),
            "całe: dolnośląskie, kujawsko-pomorskie; lubelskie: bialski, biłgorajski"
        );
        assert!(of(0, 380).starts_with("całe: dolnośląskie, kujawsko-pomorskie, lubelskie,"));
        assert_eq!(of(0, 0), "");
    }

    #[test]
    fn rivers_of_poland() {
        let drought = json!({
            "opublikowano": "2026-06-12 09:24:48", "stopień": "-1", "data_od": "2026-06-12 09:25:42",
            "data_do": "9999-12-31 23:59:59", "prawdopodobienstwo": "90", "numer": "41",
            "biuro": "Biuro Prognoz Hydrologicznych w Gdyni", "zdarzenie": "Susza hydrologiczna",
            "przebieg": "Na odcinku Wisły od Torunia do Tczewa niskie przepływy.", "komentarz": "Brak",
            "obszary": [
                { "wojewodztwo": "kujawsko-pomorskie", "opis": "kujawsko-pomorskie, Wisła od Torunia do Tczewa (rz), susza hydrologiczna", "kod_zlewni": ["R_G_KP_2_C"] },
                { "wojewodztwo": "pomorskie", "opis": "pomorskie, Wisła od Torunia do Tczewa (rz), susza hydrologiczna", "kod_zlewni": ["R_G_PM_2_C"] }] });
        let list = json!([drought]);
        let items = in_polish(|| read(HYDRO, &list));
        assert_eq!(items[0]["title"], "Susza hydrologiczna");
        assert_eq!(
            items[0]["contentText"],
            "Na odcinku Wisły od Torunia do Tczewa niskie przepływy.\n**Prawdopodobieństwo:** 90%\n**Gdzie:** kujawsko-pomorskie, Wisła od Torunia do Tczewa (rz); pomorskie, Wisła od Torunia do Tczewa (rz)"
        );
        // Until further notice.
        assert_eq!(items[0]["offer"]["until"], Value::Null);
        assert_eq!(items[0]["offer"]["starts"], "2026-06-12T07:25:42.000Z");
        let key = text(&items[0]["identityKey"]);
        assert!(key.starts_with("imgw-hydro:41:"), "{key}");
        // A county stands for its voivodeship.
        for (asked, found) in [
            ("#tczewski", 1),
            ("#22", 1),
            ("#lubelskie", 0),
            ("#level=1", 0),
        ] {
            let items = read(&format!("{HYDRO}{asked}"), &list);
            assert_eq!(items.len(), found, "{asked}");
        }
        let one = &read(&format!("{HYDRO}#tczewski"), &list)[0];
        assert!(
            text(&one["contentText"])
                .ends_with("**Where:** pomorskie, Wisła od Torunia do Tczewa (rz)")
        );
    }

    #[test]
    fn the_regional_system() {
        let page = "https://komunikaty.tvp.pl/komunikaty/pomorskie/wszystkie";
        for (address, expected) in [
            (page, "pomorskie/wszystkie"),
            (
                "https://komunikaty.tvp.pl/komunikaty/pomorskie/wszystkie/0?_format=xml",
                "pomorskie/wszystkie",
            ),
            (
                "https://komunikaty.tvp.pl/komunikaty/wszystkie/Wszystkie",
                "wszystkie/wszystkie",
            ),
        ] {
            let expected =
                format!("https://komunikaty.tvp.pl/komunikaty/{expected}/0?_format=json");
            assert_eq!(api(address), Some(expected), "{address}");
        }
        assert_eq!(
            api("https://komunikaty.tvp.pl/komunikaty/6b2e5045204505f8644c09de/detale"),
            None
        );
        assert_eq!(api(METEO), None);
        let list = json!({ "pagination": { "totalitems": 2 }, "newses": [
            { "id": 23635741, "title": "Gęsta mgła/1", "shortcut": "Woj. pomorskie, ostrzeżenie o mgłach",
              "content": "Powiaty: chojnicki i tczewski. \r\nMiejscami gęste mgły.",
              "valid_from": "2026-12-25 12:15:00", "valid_to": "2026-12-26 09:00:00", "longitude": null, "latitude": null,
              "created_at": "2026-12-25 12:15:17", "provinces": { "11": { "id": "11", "name": "Pomorskie" } } },
            { "id": 23636537, "title": "Zablokowana DK 8", "shortcut": "Zablokowana DK 8, 108 km.",
              "content": "Zablokowana DK 8, 108 km. Na wysokości miejscowości Magnice.",
              "valid_from": "2026-12-25 18:45:00", "valid_to": "2026-12-25 23:59:00",
              "longitude": "16.949863217390842", "latitude": "50.992834099348926",
              "created_at": "2026-12-25 18:46:55", "provinces": { "1": { "name": "dolnośląskie" } } }] });
        let items = in_polish(|| read(page, &list));
        assert_eq!(items[0]["title"], "Zablokowana DK 8");
        assert_eq!(
            items[0]["contentText"],
            "Zablokowana DK 8, 108 km. Na wysokości miejscowości Magnice.\n[Na mapie](https://www.openstreetmap.org/?mlat=50.9928&mlon=16.9499#map=13/50.9928/16.9499)"
        );
        assert_eq!(items[1]["title"], "🟡 Gęsta mgła – 1. stopień");
        assert_eq!(
            items[1]["contentText"],
            "Woj. pomorskie, ostrzeżenie o mgłach\nPowiaty: chojnicki i tczewski.\nMiejscami gęste mgły."
        );
        assert_eq!(items[1]["link"], format!("{page}#23635741"));
        assert_eq!(items[1]["isoDate"], "2026-12-25T11:15:17.000Z");
        assert_eq!(items[1]["offer"]["until"], "2026-12-26T08:00:00.000Z");
        // As the list was read before.
        assert_eq!(
            items[1]["identityKey"],
            format!("{page}/0?_format=json#23635741")
        );
        let everywhere = "https://komunikaty.tvp.pl/komunikaty/wszystkie/wszystkie";
        let items = in_polish(|| read(everywhere, &list));
        assert!(text(&items[1]["contentText"]).ends_with("**Gdzie:** pomorskie"));
        assert_eq!(read(&format!("{page}#level=1"), &list).len(), 1);
    }

    fn cap(region: (&str, &str), level: &str, kind: &str, expires: &str) -> Value {
        let info = |language: &str, event: &str| {
            json!({ "language": language, "event": event, "severity": "Moderate", "onset": "2026-12-25T22:00:00+01:00",
                    "expires": expires, "description": format!("{event}."), "instruction": "Be careful.",
                    "responseType": [kind], "senderName": "IMGW-PIB", "web": "https://meteo.imgw.pl/dyn/?osmet=true",
                    "area": [{ "areaDesc": region.1, "geocode": [{ "value": region.0, "valueName": "EMMA_ID" }] }],
                    "parameter": [{ "value": level, "valueName": "awareness_level" }, { "value": "4; Fog", "valueName": "awareness_type" }] })
        };
        json!({ "uuid": "x", "alert": { "identifier": format!("a.{}", region.0), "status": "Actual", "msgType": "Alert",
                "sent": "2026-12-25T12:10:00+01:00", "info": [info("pl-PL", "Żółty alert"), info("en-GB", "Yellow Fog warning")] } })
    }

    #[test]
    fn one_warning_of_meteoalarm_for_many_regions() {
        let (until, over) = ("2026-12-26T09:00:00+01:00", "2026-12-25T18:00:00+01:00");
        let yellow = "2; yellow; Moderate";
        let mut cancelled = cap(("CZ1", "Praha"), yellow, "None", until);
        cancelled["alert"]["msgType"] = json!("Cancel");
        let list = json!({ "warnings": [
            cap(("PL2214", "powiat tczewski"), yellow, "None", until),
            cap(("PL2262", "powiat Gdynia"), yellow, "None", until),
            cap(("PL2263", "powiat Słupsk"), "4; red; Extreme", "None", until),
            cap(("PL2201", "powiat bytowski"), yellow, "None", over),
            cap(("PL2202", "powiat chojnicki"), "1; green; Minor", "None", until),
            cap(("PL2203", "powiat człuchowski"), yellow, "AllClear", until),
            cancelled,
        ] });
        let url = format!("{EUROPE}poland");
        let items = read(&url, &list);
        assert_eq!(items.len(), 2, "{items:#?}");
        assert_eq!(items[0]["title"], "🟡 Yellow Fog warning");
        assert_eq!(
            items[0]["contentText"],
            "Yellow Fog warning.\n\n**What to do:**\nBe careful.\n**Where:** pomorskie: tczewski, Gdynia"
        );
        assert_eq!(items[0]["author"], "IMGW-PIB (MeteoAlarm)");
        assert_eq!(items[0]["categories"], json!(["Warning", "Fog"]));
        assert_eq!(items[0]["offer"]["starts"], "2026-12-25T21:00:00.000Z");
        assert_eq!(items[1]["title"], "🔴 Yellow Fog warning");
        let titles = |url: &str| -> Vec<String> {
            let items = read(url, &list);
            items.iter().map(|item| text(&item["title"])).collect()
        };
        assert_eq!(
            in_polish(|| titles(&url)),
            ["🟡 Żółty alert", "🔴 Żółty alert"]
        );
        assert_eq!(
            titles(&format!("{url}#lang=pl,level=3")),
            ["🔴 Żółty alert"]
        );
        for asked in ["PL2214", "pl2214", "tczewski", "Tczew"] {
            assert_eq!(
                titles(&format!("{url}#{asked}")),
                ["🟡 Yellow Fog warning"],
                "{asked}"
            );
        }
        assert!(titles(&format!("{url}#Praha")).is_empty());
        // Issued again under another number: the same. For longer: a new one.
        let key = |list: &Value| read(&format!("{url}#tczewski"), list)[0]["identityKey"].clone();
        let mut again = list.clone();
        again["warnings"][0]["alert"]["identifier"] = json!("b.PL2214");
        again["warnings"][0]["alert"]["sent"] = json!("2026-12-25T15:00:00+01:00");
        assert_eq!(key(&again), key(&list));
        for info in again["warnings"][0]["alert"]["info"]
            .as_array_mut()
            .unwrap()
        {
            info["expires"] = json!("2026-12-26T12:00:00+01:00");
        }
        assert_ne!(key(&again), key(&list));
    }

    #[test]
    fn what_is_an_answer() {
        let yes = |url: &str, body: &str| answered(url, &Body::new(body.to_string()));
        let region = "https://komunikaty.tvp.pl/komunikaty/pomorskie/atak-z-powietrza";
        let europe = format!("{EUROPE}malta");
        let none = r#"{"status":false,"message":"No warnings"}"#;
        assert!(yes(METEO, "[]") && yes(HYDRO, none));
        assert!(yes(
            region,
            r#"{"pagination":{"totalitems":0},"newses":[]}"#
        ));
        assert!(yes(&europe, r#"{"warnings":[]}"#));
        for (url, broken) in [
            (METEO, r#"{"error":"x"}"#),
            (METEO, "<html></html>"),
            (region, "{}"),
            (europe.as_str(), "[]"),
            ("https://a.example/", "[]"),
        ] {
            assert!(!yes(url, broken), "{url} {broken}");
            assert!(read(url, &json!(broken)).is_empty());
        }
        assert!(none_now(METEO, 404, none));
        assert!(!none_now(METEO, 500, none) && !none_now(METEO, 404, "<html>"));
        assert!(!none_now(region, 404, none));
    }

    #[test]
    fn slips_in_the_name_of_a_region() {
        let said = |url: &str| problem(url).unwrap_or_default();
        assert!(said(&format!("{METEO}#tczew")).starts_with("\"tczew\" is no county"));
        assert!(
            said("https://komunikaty.tvp.pl/komunikaty/pomorskie/wszystkie#tczewski")
                .contains("does nothing")
        );
        for fine in [
            format!("{METEO}#tczewski,level=2"),
            format!("{METEO}#1465"),
            METEO.to_string(),
            format!("{EUROPE}czechia#Praha"),
            "https://a.example/feed#tczew".to_string(),
        ] {
            assert_eq!(problem(&fine), None, "{fine}");
        }
    }
}
