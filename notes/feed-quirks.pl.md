# Dziwactwa feedów z prawdziwych źródeł

[← Spis](../README.pl.md) · [English](feed-quirks.md)

To dziwne rzeczy znalezione przy sprawdzaniu prawdziwych feedów, najpierw 2026-11-23, potem w grudniu 2026. Każda z nich może zepsuć czytnik feedów, więc są zebrane w jednym miejscu. Poprawki w kodzie należą do gałęzi samego XFeedera; ten plik tylko opisuje, jak zachowują się źródła.

## Formaty

| Dziwactwo | Gdzie | Co robić |
|---|---|---|
| Atom wysyłany jako `Content-Type: text/html` | RSS Unreal Engine | rozpoznawać format po treści, nie po nagłówku |
| RSS 1.0 / RDF (root `<rdf:RDF>`, wpisy poza `<channel>`) | Slashdot, Debian News | szukać `item` pod `rdf:RDF` |
| Daty w `dc:date` zamiast `pubDate` | feedy RDF | czytać `dc:date` |
| Niestandardowa strefa czasowa `Z` w dacie RFC 822 | RSS s&box | przyjmować `Z` jako UTC |
| Data bez strefy czasowej | HoYoverse (`2026-11-04 07:00:00`), forum PoE | zakładać strefę wydawcy (HoYo: UTC+8) |
| Daty w formacie JS `Date.toString()` | Ubisoft (`Tue Nov 03 2026 10:30:00 GMT+0000 (…)`) | własne parsowanie |
| Kodowanie ISO-8859-1 | RSS Jagex | respektować deklarację kodowania w XML |
| Przestrzeń nazw `dc` bez końcowego ukośnika | RSS Jagex | dopasowywać przestrzeń nazw luźno |
| Tytuły opakowane w HTML (`&lt;p&gt;Title&lt;/p&gt;`) | Unreal Engine | usuwać tagi z tytułów |
| Tytuły ze spacjami / nowymi liniami na brzegach | RSS ESO, RSS Steama (`" Minor Update"`) | przycinać |
| Dwa `<link>`, obrazek pierwszy | Atom FFXIV Lodestone | używać `rel="alternate"` |
| Linki względne | Bungie (`/7/en/News/...`), Riot, obrazki Mojang | rozwijać względem strony |
| Adresy obrazków bez protokołu (`//host/...`) | Blizzard, Microsoft | dodać `https:` |
| Pole JSON, które samo jest napisem z JSON-em | Steam `jsondata`, HoYoverse `sExt` | parsować dwa razy; `jsondata` Steama to czasem `[]`, a nie obiekt (59 z 1978 postów) |
| Tagi BBCode z atrybutami | treści Steama: `[p align="start"]` (7072× w 1978 postach), `[url="…" style="…"]`, `[url= https://…]` (spacja po `=`), `[img src="…" style="…"]`, `[td colwidth="…"]`, `[color=#…]`, `[dynamiclink href="…"][/dynamiclink]` | dopasowywać tagi z opcjonalnymi atrybutami |
| Każda treść zaczyna się od `<?xml encoding="utf-8"?>` | RSS blender.org (`content:encoded`) | usuwać instrukcje przetwarzania przed HTML → tekst |
| Ścieżki grafik aplikacji z hashem | `header.jpg` Steama dla nowszych aplikacji | sprawdzić obrazek; potem `library_hero.jpg`, potem brak |
| Listy nieposortowane po dacie (przypięte wpisy pierwsze) | HoYoverse, Kuro, Jagex | sortować po dacie po parsowaniu |
| Jedna strona = wiele wpisów, bez linku do wpisu | release notes ChatGPT / aplikacji Claude | jako id używać nagłówka z datą |
| „Żywe” artykuły edytowane zamiast nowych postów | patch notes Diablo IV, patchnotes Call of Duty | śledzić czas edycji / hash treści |
| Logowanie kontem w SteamCMD (steampics:// z Login) | SteamCMD na VPS-ie | sprawdzone 2026-11-27: Deadlock (1422450) pokazuje depoty i build public tylko z kontem, które go ma (21 depotów, build 26966428); anonimowo jest tylko `common`. Z mobilnym Steam Guardem SteamCMD wypisuje „Please confirm the login in the Steam Mobile app” i czeka tylko ~68 s, potem `ERROR (Timeout)`; trzy logowania hasłem bez człowieka skończyły się timeoutem. Jedno interaktywne `steamcmd +login NAME +quit` w prawdziwym terminalu (zatwierdzone w aplikacji) zapisało sesję (`ConnectCache` w `~/.local/share/Steam/config/config.vdf`); potem `+@NoPromptForPassword 1 +login NAME` działa bez pytań. |
| Guild Wars 2: żadne źródło nie ma wszystkich aktualizacji | RSS forum (Invision, Cloudflare), Steam 1284210, guildwars2.com/en/feed/, api.guildwars2.com/v2/build | sprawdzone 2026-11-26: RSS forum z release notes ma jeden temat na zaplanowane wydanie i żadnego hotfixa (11-11, 11-12, 11-16, 11-17, 11-24 są tylko na wiki); ostatnie 12 wydarzeń Steama 1284210 to newsy z bloga (event_type 28), bez patch notes; guildwars2.com/en/feed/ to zapowiedzi newsów z WordPressa; /v2/build daje tylko numer buildu (limit 300 naraz, 5/s). Feed Atom Special:Ask z wiki (games/publishers.pl.md) obejmuje wydania i hotfixy. |
| Nowe linie to treść w postach Steama | JSON wydarzeń Steama `announcement_body.body` (BBCode) | Steam pokazuje `\n` jako nową linię; wiele patch notes to jeden punkt na linię bez `[list]` (Hades II `· …`, Marvel Rivals `- …`). Potraktowane jak HTML zlewają się w jedną linię. XFeeder zachowuje je od Bety e66c15e. |
| Wpisy JSON bez własnego linku | Mojang `javaPatchNotes.json` (424 wpisy) i `bedrockPatchNotes.json` (82) | tożsamość musi pochodzić z `id` wpisu, nie z adresu feedu; obrazek to obiekt (`{title, url}`, ścieżka względna wobec hosta); daty Bedrocka to same dni, a `shortText` zaczyna się od tytułu sklejonego z pierwszym zdaniem; adresów artykułów minecraft.net nie da się wyprowadzić z tytułu (6 z 9 prób to 404, 2026-11-26). XFeeder czyta oba od Bety 07c99af. |
| Kilka wpisów ma ten sam `<link>` | kernel.org `kdist.xml` | do tożsamości użyć `guid` |
| Załącznik to dźwięk, nie obrazek | feedy podcastów (NPR), czytane artykuły z Substacka (6 z 526 feedów) | sprawdzić `enclosure@type`, zanim użyje się go jako obrazka; długość jest w `itunes:duration`, w sekundach (`3120`) albo jako `52:00` i `1:02:10`. XFeeder ma przycisk „Listen (52 min)” od Bety a4d8b43 |
| JSON Feed z tekstem i obrazkami tylko w `content_html`, z plikami w `attachments` | 16 feedów JSON: 368 z 397 wpisów ma tam tekst, 108 obrazek, 18 ma pole `image` | czytać je jak HTML wpisu RSS; XFeeder od Bety fe87838 |
| Tytuły ucięte na 70 znakach z `…` | feedy commitów GitHuba (14 z 60 commitów) | tekst zaczyna się od całego tytułu; XFeeder od Bety c2a4e89 |
| Tylko początek każdego artykułu, zakończony `…` albo `[…]` | 38 z 526 feedów, 23 z nich zawsze: WordPress z ustawieniem „Zajawka” (55 słów) oraz Hytale, Techno Tim, Quanta Magazine, seclists.org | przeczytać artykuł: XFeeder z `FullText` od Bety 65b79e1. To, co daje feed, mówi, gdzie na stronie zaczyna się artykuł |
| Maile jako szereg `<pre>` między `<!--X-Body-of-Message-->` a jego końcem, łamane co 70–120 znaków, z podpisem PGP i stopką listy | archiwa z MHonArc: seclists.org (oss-sec, fulldisclosure, nmap-dev i inne) | to tekst, nie kod: złączyć wiersze każdego akapitu; XFeeder od Bety 781d00c |
| Kategoria jako obiekt (atrybut `domain` / `term`) | GitHub Changelog, feedy Atom | filtrować po tekście kategorii |
| Szum w feedzie wydań | `releases.atom` OpenClaw (`release-publish/...`) | filtr Include na tytule |
| Wszystkie linki chwilowo wskazują na host podglądu CI | RSS newsów Mesy 2026-11-25: przez jakiś czas 494 wpisy linkowały `mesa.pages.freedesktop.org/-/mesa3d.org/-/jobs/<job>/artifacts/…` zamiast `www.mesa3d.org`, więc tożsamość z linku uznała stare wydania za nowe i wysłała je ponownie; linki wróciły do normy | rozpoznawać po slugu niezależnym od hosta albo odrzucać stare wpisy (po dacie), gdy cały znany feed nagle robi się nowy |
| Te same wpisy pod nowymi linkami, guid bez zmian | Onet Wiadomości 2026-11-24: 21 wpisów dostało nowy format linku (`/1795482011830/4/...`) z tym samym guidem i poszło drugi raz | rozpoznawać po guidzie, gdy jest unikalny; XFeeder 3.1 zapisuje alias `guid:<g>` |
| Data zerowa zamiast żadnej | RSS statusu Star Citizen (`0001-01-01`, widziane w 2026-12) | 0001, 1900, 1970-01-01 i 9999 traktować jako „brak daty” |
| Treść inna przy każdym zapytaniu, choć nic nowego nie ma | Steam (czas zapytania, na zmianę host obrazków), YouTube (liczniki wyświetleń), strony z jednorazowym tokenem | porównywać wpisy, nie bajty; XFeeder tak robi (`Settings.SkipUnchangedBody`) |
| Linki opakowane w stronę „opuszczasz serwis” | każdy link na zewnątrz w RSS sklepu Steam: `steamcommunity.com/linkfilter/?u=https%3A%2F%2F…`; linki do miejsc na stronie stają się tam `http://#nazwa` | rozpakować, a te bez hosta usunąć; XFeeder od Bety 9dd0a9d |
| HTML zakodowany dwa razy, więc post pokazuje `<figure><img src=…` | RSS listy zmian Cursora | pominąć taki wiersz |
| BBCode zostawiony w HTML-u (`[h5]`, `[color=#33FFDD]`, `[expand …]`, czasem cały wpis), ukośnik wsteczny zapisany dwa razy | RSS sklepu Steam: 77 z 2035 wpisów 205 gier (2026-12-23) | odczytać tagi, które mają koniec; XFeeder od Bety 781c534. JSON zdarzeń ma je wszystkie, jako BBCode |
| HTML w nazwisku autora (`Adam Harvey &#38; Walter Pearce`) | `dc:creator` WordPressa (Rust Foundation) | zdekodować |
| Podpis pod obrazkiem, który czyta się jak zdanie tekstu | `<figcaption>` w 57 z 529 feedów (2230 sztuk 2026-12-23) | pominąć, gdy jego obrazka nie widać |
| Nazwa działu w tytułach (`[aktualnosci] …`) | ITHardware `/rss.xml` | brać `/feed` |
| Dwa adresy jednej strony, oba w linkach | Nauka w Polsce (naukawpolsce.pl, scienceinpoland.pl) | tożsamość po `guid` |
| Każdy wpis z datą chwili zapytania | Security Bez Tabu | tożsamość po linku; taki feed zawsze wygląda na nowy |
| Feed ma numer gry zamiast nazwy (`<title>251570 RSS Feed</title>`) | każdy feed sklepu Steam, JSON wydarzeń też | zapytać raz na grę `store.steampowered.com/api/appdetails?appids=N&filters=basic` (3 KB); XFeeder od Bety a85b9d0 |
| Tytuł to sama wersja (`0.17.8`) | feed projektu na PyPI, wydania na forge'ach | dopisać nazwę z linku; XFeeder od Bety 715c7c9 |
| Listy w nawiasach w środku HTML, często bez końca (`[LIST][*]Jeden[*]Dwa`) | Slickdeals | czytać je jako listy; XFeeder od Bety bc46b80 |
| Linki z opisu wersji prowadzą przez własną stronę sklepu (`…outgoing…/v1/<hash>/https%3A//…`) | API addons.mozilla.org | reszta ścieżki to adres |
| Data dla żartu albo z pomyłki (Prism Launcher 12.0.0: 2011-11-11) | opisy wydań na Flathubie, pisane przez autorów | nie sortować ani nie filtrować takich źródeł po wieku |
| Changelog w Markdownie, który bez słowa zmienia kształt: nagłówki poziom niżej, przed nim karty z tymi samymi nowościami, id jako `{#…}` zamiast `{% id="…" %}` | dokumentacja API OpenAI i Gemini, obie między 2026-12-18 a 22 | czytać nagłówki po treści, a nie po poziomie; XFeeder od Bety ca16c3d, a od 1c509fd jego log mówi, gdy wszystkie wpisy feedu straciły daty, linki albo teksty |
| Tekst powtarza tytuł jako pierwsze zdanie („Mesa 26.3.3 is released. This is a bug fix release.”) | Mesa, aktualności OpenAI, pojedyncze wpisy gdzie indziej (535 z 13 307, 2026-12-24) | pominąć to zdanie; XFeeder od Bety 59060a0 |
| Znaczniki silnika forum w tekście (`[shortcode id="5877328"/]`) | Pepper, hotukdeals, dealabs, mydealz (10 z 1050 okazji z jednego dnia) | pominąć je; XFeeder od Bety 6d78625 |
| `ETag` jednego języka daje `304 Not Modified` w innym | RSS i wydarzenia sklepu Steam po zmianie `l=` albo `lang_list=` | raz zapytać bez niego; XFeeder od Bety ae478a5 |
| Dzień wpisu zapisany w języku listy | Fortnite (`17 gru 2026`, `17. Dez. 2026`), Rockstar (`10.12.2026, 15:00`, `26. 12. 10. 오후 3:00`; miesiąc na początku ma tylko angielski) | czytać według języka; XFeeder od Bety 80f50a3 i f9f8d4a |
| Listy pisane znakami, jako zwykłe linijki | `·`, `・`, `●`, `‣`, `*`, `+`, `–`: 58 wpisów z 26 feedów (Hades II, Palworld, Hunt: Showdown, Valheim, Stardew Valley, notatki Valve po polsku) | dwie linijki z tym samym znakiem to lista, z kreską trzy; XFeeder od Bety 276a99b |
| Nazwy plików, z których czaty robią linki (`README.md`, `install.sh`, `lsposed.zip`) | opisy wydań wszędzie: `.md`, `.sh` i `.zip` to końcówki adresów, a taką stronę może mieć każdy | zapisać je tak, żeby link nie powstał; XFeeder od Bety 7855999 |
| Zajawka ucięta przez `…` nad akapitem, z którego powstała | blog NVIDII dla programistów, wszystkie 100 wpisów | pominąć ją; XFeeder od Bety de6f3d5 |
| Tytuły zakodowane dwa razy (`&lt;progress>`) | blog Servo | rozkodować jeszcze raz, tylko do pokazania; XFeeder od Bety d682b2d |
| Skrzynka biura jako autor (`hey`, `packages`, `support`) | paczki w PyPI: nazwa z adresu e-mail | bez autora; XFeeder od Bety bb3ebf6 |
| Mapa strony ma adresy, a nie ma tytułów | `x.ai/sitemap.xml` (`/news/grok-4-7`) | `og:title` strony; XFeeder od Bety 78b07c1 |
| Tytuł wpisu w ostatnim zdaniu („The article … appeared first on …”) za innymi słowami akapitu | thisiscolossal.com, 9 z 10 wpisów | pominąć to zdanie; XFeeder od Bety b7cf2b3 |
| Feed, który jest godziny za swoją stroną: pochodzi z jej własnej pamięci podręcznej | gsmmaniak.pl: 95, 98, 104, 162, 358 i 360 minut 25.12.2026 (mediana 1 694 postów ze wszystkich źródeł tego dnia: 5 minut) | czytać linki strony głównej: `https://www.gsmmaniak.pl/#links` (51 naraz; od Bety 6dab8d1, wcześniej `#links` brało feed ze strony, która go podaje) |
| Przez wiele godzin stara wersja całego feedu | thisiscolossal.com: od 12:57 25.12.2026 wpisy z lutego 2026, choć 23.12 były nowe. Obraz tygodnia esahubble.org i totylkoteoria.pl mają na zmianę dwie wersje: 44 z 95 odpowiedzi w trzy dni kończyły się na grudniu 2025, a 50 z 96 na wrześniu 2026. Któryś serwer albo pamięć podręczna za tym adresem jest nieaktualna | znane wpisy nie są nowe, tak samo jak wpis starszy od wszystkich, które feed miał; XFeeder od Bety 664afb2 (`Settings.SkipOldEntries`), a 7c7a54b nie nazywa takiego feedu milczącym |
| Lokalne godziny bez strefy | GamerPower: Nowy Jork | czytać je tak; XFeeder od Bety fcbe778 |

## Blokady i błędy

| Zachowanie | Gdzie | Co robić |
|---|---|---|
| HTTP 200 ze stroną błędu w HTML | `steamcommunity.com/games/<id liczbowe>/rss` dla aplikacji z nazwą własną | sprawdzić, czy treść to feed |
| HTTP 200 z `Success:"0"` | API sterowników NVIDII, nic nie znaleziono | traktować jako „brak danych” |
| HTTP 200 ze stroną wyzwania dla botów | Black Desert (Incapsula), gitlab.freedesktop.org (Anubis) | traktować jako blokadę, użyć zapasowego sposobu |
| UA przeglądarki zablokowany, UA bota dozwolony | intel.com (IP domowe), Codeberg, fortnite.com, osu.ppy.sh (z IP centrum danych, 2026-12-19); 2026-12-23 także Bleeping Computer, Schneier on Security, OMG! Ubuntu, SpaceNews, Rest of World, blogi na WordPress.com, Daniel Lemire (HTTP 520), Programista, Konsolowe.info: 11 z 290 stron, a tylko przeglądarkowy przyjmuje jedna (amd.com) | Beta XFeedera po 403, 405, 406, 418 albo 520 pyta drugi raz pod własną nazwą (`Settings.HonestUserAgent`); 3.1 potrzebuje `RequestHeaders` dla strony |
| UA bota się zawiesza, UA przeglądarki dozwolony | amd.com (IP domowe) | UA per host; IP z centrum danych mogą zachowywać się inaczej, więc testować z serwera |
| IP z centrum danych zablokowane (403) | lowcygier.pl, boop.pl (wyzwanie antybotowe) z VPS-a XFeedera; oba 200 z domu | zapasowa przeglądarka na serwerze |
| Obrazki zablokowane dla IP z centrum danych | obrazki `wp-content/uploads` z blender.org (403 z VPS-a) | wysłać post bez obrazka albo pobrać go z domu |
| IP z centrum danych zablokowane przy każdym UA | intel.com, en-forum.guildwars2.com (403 „Request not allowed from this Internet Service Provider”) z VPS-a XFeedera | zapasowa przeglądarka albo inne źródło (GW2: Steam 1284210) |
| Stronie brakuje bloku danych raz na 4 razy | amd.com | brak bloku znaczy „brak danych”, nigdy „usunięte” |
| 410 Gone po wycofaniu API | API danych v2 Artificial Analysis | usunąć źródło |
| Strona zabrania scrapowania | steamdb.info (FAQ + 403 dla klientów innych niż przeglądarka; robots.txt `Disallow: /api/PatchnotesRSS/`) | brać dane z samego Steama (anonimowy SteamCMD `app_info_print`) |
| Feedy, które się skończyły | Reddit (13 listopada 2026; `.rss` prowadzi teraz do logowania), wiki na Fandomie | usunąć źródło |
| 404 albo 500 dla kanałów, które istnieją | feedy kanałów YouTube, nocą nawet godzinami | nigdy nie brać tam 404 za „zniknęło”; zapytać później |
| Skrypt do rozwiązania przed stroną (JDM Shield) przy HTTP 200 | crazynauka.pl | traktować jako blokadę |
| Feed, który sieciom chmurowym wysyła co innego | Chris's Wiki (jeden stary wpis) | sprawdzać z maszyny, która będzie go czytać |
| Feed ogłoszony w `<head>`, ale zwraca HTML | RSS comm-linków Star Citizen | sprawdzić treść |
| Feed działu prowadzi do feedu całej strony | blog GitHuba, odkąd przeniósł się na blog.github.com (grudzień 2026): `/changelog/label/copilot/feed/`, `/engineering/feed/` | czytać cały feed i filtrować po `categories` |
| Przekierowanie 308 / 301 / 307 | WordPress `/rss` → `/feed/` (gry-wideo.pl, lowcygier.pl), RSS newsów Mesy (bez `www.`), RSS bloga Gemini, newsy Fall Guys i Rocket League (`?lang=`) | iść za nim i zapisać nowy adres |
| Strona działu wskazuje najpierw feed całego serwisu, dopiero potem swój | WordPress (`/feed/`, `/comments/feed/`, `/category/x/feed/`), Discourse (`/posts.rss`, `/latest.rss`, `/c/x/6.rss`): 18 z 60 stron działów 2026-12-23 | wziąć ten, którego adres jest adresem strony; na stronie pojedynczego wpisu WordPressa to feed jego komentarzy. XFeeder od Bety b4b637d |
| Strona odmawia programom, a feed nie | Kickstarter, Royal Road, Stack Overflow, Letterboxd (403), crates.io (404) | iść od razu pod adres feedu; XFeeder od Bety 1284a08 |
| Feed wskazany na każdej stronie jest feedem całego serwisu | PyPI (`/rss/updates.xml` przy każdym projekcie), Flathub (nowe aplikacje) | `/rss/project/NAZWA/releases.xml`; na Flathubie `/api/v2/appstream/ID` |
| 429 po kilku zapytaniach | steamcommunity.com (grupy, Warsztat) | dłuższe odstępy; hosta sklepu to nie dotyczy |

## Kulturalne odpytywanie

| Źródło | Cache / limit | Rozsądny interwał |
|---|---|---|
| JSON wydarzeń Steama | `max-age=300`, `If-Modified-Since` → 304 | 10–15 min na grę |
| RSS sklepu Steam | `max-age=120` | 10–15 min |
| Steam Web API | 100 000 wywołań dziennie (warunki API Steama) | — |
| Darmowe gry Epic | cache CDN | 30 min |
| Listy Game Pass | — | 6 h |
| NVIDIA / AMD / Intel | cache Akamai (AMD `max-age=900`) | 30–60 min |
| SteamDB PatchnotesRSS | `ttl` 3600, „heavily cached” | ≥ 60 min albo zastąpić SteamCMD/PICS |
| SteamCMD `app_info_print` (PICS) | jedno logowanie na przebieg; 8 aplikacji w 8 s | 10–15 min, wszystkie aplikacje w jednym przebiegu |
| Sam Steam (PICS, `steampics://`) | jedno połączenie dla wszystkich aplikacji; lista zmian sięga 3–4 godziny wstecz dla gier, pół doby dla pakietów (2026-12-23) | na żywo (`"SteamPics": { "Live": true }`) albo co 10 min |
| `releases.atom` GitHuba | tylko 10 wpisów | 15–30 min dla aktywnych repozytoriów |
