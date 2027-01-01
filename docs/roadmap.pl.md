# Plan rozwoju: pomysły z podobnych projektów (2026-11)

[English](roadmap.md) · **Polski**

Przejrzano czterdzieści cztery podobne projekty (w dwóch rundach, a MonitoRSS w grudniu) pod kątem
funkcji wartych przeniesienia do XFeedera. Ta strona zapisuje, co zostało wzięte, co jest kandydatem, a co
odrzucone, żeby nie trzeba było powtarzać przeglądu.

## Zrobione w 3.0

| Funkcja | Skąd pomysł | Uwagi |
|---|---|---|
| `Solver` (API `/v1` FlareSolverr) | FlareSolverr, Byparr, TRAWL, byparr-proxy, fu_cloudflare | Włączany per feed albo `Auto`. |
| Wykrywanie feedu na stronach WWW | Easy-to-RSS, morss | Historia zapisywana pod znalezionym adresem. |
| Zdjęcie z podpisem na Telegramie, w razie błędu sam tekst | RSS-to-Telegram-Bot, rss-to-telegram-worker | `SendPhoto: false` wyłącza. |
| Stan wyjściowy przy pierwszym sprawdzeniu (`FirstRunSend`) | rss-to-telegram-worker („pierwsze pobranie ustala stan wyjściowy”), FeedCord (tylko posty nowsze niż start), rss-discord-bot (`lastPubDate`) | Bez tego nowy feed, nowy cel albo edytowany kanał (nowy klucz cache) wysyłał cały feed od nowa. |
| `Filters` kanału (include/exclude, regex, pola, wielkość liter, maksymalny wiek) | FeedCord `PostFilters` (podciąg + `label:`), RSSHub `filter`/`filterout`/`filter_case_sensitive`/`filter_time` | Dopasowanie kategorii pokrywa `label:` z FeedCorda. |
| Wykrywanie kodowania (nagłówek, `<?xml encoding>`, `<meta charset>`) | feedparser `encodings.py` | Naprawiło zepsuty tekst ISO-8859-2/windows-1250. |
| Zgodność ze Scraplingiem 0.5, przekazywanie `solve_cloudflare` | Scrapling `docs/migrating-to-v0.5.md` | 0.5 usunął `DynamicSession`; CDP przeszło do `RemoteSession`. |
| Ponowne użycie ciasteczka Cloudflare (`Scrapling.ReuseClearance`) | Pomiar XFeedera (zwykłe HTTP z ciasteczkiem i User-Agentem przeglądarki) | Tymczasowe, domyślnie wyłączone; `false` przywraca drogę przez przeglądarkę. |
| Osobny, adaptacyjny odstęp dla każdego feedu (`Settings.AdaptivePolling`) | Diagnostyka XFeedera (opóźnienie to prawie w całości czekanie na `TimeChecker`) | Nigdy rzadziej niż `TimeChecker`. |
| Edycja wysłanych postów (`sent.json`, `xfeeder rerender`) | – | Przebudowuje posty na Discordzie w obecnym wyglądzie. |
| Steam + SteamDB w jednym poście (`Settings.SteamMerge`) | – | Drugie źródło edytuje pierwszy post. |
| API REST GitHuba jako źródło (`Auth.GitHubToken`) | – | 5000 zapytań/h, prywatne repozytoria, tylko odczyt. |
| `xfeeder preview` i profile feedów | – | Co daje feed, czasy, testy na zapisanych kopiach. |
| Dashboard: logi, wykresy, strona kanału, sprawdzanie webhooków, historia wysyłek z *Zapomnij*, *Sprawdź teraz*, feedy z problemami | – | Zob. [przewodnik po dashboardzie](dashboard.pl.md). Pokrywa część kandydata o psujących się feedach (niżej), bez wyłączania feedów. |

## Zrobione w 3.2

| Funkcja | Skąd pomysł | Uwagi |
|---|---|---|
| Długie posty na Telegramie (`Telegram.LongPosts`) | RSS-to-Telegram-Bot, flowerss-bot | Tekst posta z Discorda jako HTML Telegrama, podzielony na wiadomości po najwyżej 4096; domyślnie wyłączone. |
| Albumy na Telegramie przy kilku obrazkach (`Telegram.MediaGroups`) | RSS-to-Telegram-Bot | Obrazki z galerii Discorda jako jedno `sendMediaGroup`; domyślnie wyłączone. |
| Pełny tekst dla wpisów z małą ilością tekstu (kanał `FullText`) | morss, rss-proxy | Domyślnie wyłączone; tylko adresy publiczne, pierwszy 1 MB, zapamiętane na godzinę. Obrazki: `OgImage`. |
| API REST WordPressa jako źródło (`/wp-json/wp/v2/posts`) | TheLovinator1/discord-rss-bot | Obrazek wyróżniający, autor, kategorie, tekst artykułu; link zostaje tożsamością. |
| Posty na kanałach-forach i kanałach multimediów (`Settings.ForumPosts`, kanał `ForumTags`) | – | Każdy wpis otwiera własny post nazwany swoim tytułem; webhook mógł pisać tylko do istniejącego wątku. Sprawdzone z dokumentacją Discorda i na lokalnej atrapie, nie na prawdziwym forum. |
| Szablony wiadomości na kanał (kanał `Template`, Discord i Telegram) | TheLovinator1/discord-rss-bot | Tekst posta z `{title}`, `{text}`, `{link}`, `{author}`, `{site}`, `{subject}`, `{date}`, `{categories}`, `{offer}`; obrazek i przyciski zostają. Całkiem własne układy (inne komponenty) nie są zrobione. |
| Powiadomienia i listy z feedów innych kanałów (`xfeeder://channels`, `xfeeder://channel/Wiadomości`) | – | Kanał wymienia inne zamiast ich feedów. Z `Filters` wysyła to, co wymienia dane słowo w dowolnym feedzie, z `DigestAt` daje listę z dnia. Nikt nie jest pytany dwa razy (`ShareFeeds`). |
| Filtry według ceny i zniżki (`MaxPrice`, `MinDiscount`), na oferty, które się skończyły (`SkipExpired`), na kilka pól naraz i na pojedyncze feedy (`Filters.Feeds`) | MonitoRSS (wyrażenia na kilku polach) | Cena jest czytana z oferty, z pierwszej linii okazji albo z tytułu. |
| Poprawki tego, co pokazują posty (kanał `Replace`) | MonitoRSS (kroki własnych pól) | Tekst albo wyrażenie regularne znika lub dostaje inne słowa, w tytułach, tekstach albo w obu. Filtry i historia widzą to, co napisała strona. `preview --channel` mówi, co reguły znalazły. |
| YouTube: strony kanału, zakładek i playlist jako feedy; kategoria `Shorts` | TheLovinator1/discord-rss-bot | `/videos` czyta filmy bez Shortów (`UULF…`), `/shorts` i `/streams` własne feedy; strona `@nazwa` jest pobierana raz. |
| Adres strony zamiast adresu feedu: feed jest znajdowany i zapamiętywany (`Settings.FindFeeds`) | Easy-to-RSS, morss | Domyślnie włączone. Linki na stronie, blog serwisu, typowe adresy; do feedu prowadzi 237 z 252 stron głównych (175 przez samo `<link rel="alternate">`). |
| Eksport i import OPML na stronie Kanały (`/channels/opml`, `/channels/import-opml`) | rss-to-telegram-worker, FreshRSS | Import dodaje feedy wklejonego pliku do jednego kanału, pomija te, które ma, i zachowuje jego klucz historii. |
| Godziny ciszy (kanał `QuietHours`) | MultiNotify | W oknie kanał nie jest sprawdzany automatycznie; następne sprawdzenie wysyła to, co przyszło. Czas lokalny albo `UtcOffset`. Z `Digest` to sprawdzenie wysyła na Discorda i Telegrama jedną wiadomość z listą (domyślnie wyłączone). Z `Collect` feedy są sprawdzane także w oknie, więc krótkie nic nie gubią (domyślnie wyłączone). |
| Bluesky jako źródło (`public.api.bsky.app` `getAuthorFeed`, `getFeed`, `getListFeed`) | DiscordNewsBot, Tausendsassa | Bez logowania. Reposty, cytaty, karty linków i obrazki; konta z etykietą `!no-unauthenticated` są pomijane. |
| Publiczne kanały Telegrama jako źródło (`https://t.me/<nazwa>`) | RSSHub, RSS-Bridge | Ze strony, którą Telegram pokazuje przeglądarce; bez konta i bota. |
| Webhooki Slacka, Mattermosta i JSON (kanał `Slack`, `Mattermost`, `JsonWebhook`) | MultiNotify | Każdy z własną historią, więc dodanie go nie wysyła starych wpisów. Tekst z feedu nikogo nie oznaczy (spacja o zerowej szerokości po `@`, escaping Slacka). Z własnym `Body` webhook JSON dociera też do ntfy, Gotify, Microsoft Teams i Google Chat. |
| `rsshub://ścieżka` z własną instancją (`Settings.RssHub`) | RSSHub, RSSWorker | Bez domyślnej instancji; feed zachowuje adres `rsshub://`. |
| Przekaźnik obrazków blokujących hotlinki (`Settings.ImageProxy`) | rsstt-img-relay | Domyślnie wyłączone; prefiks z `{url}` albo bez, opcjonalne hosty, także na kanał. |
| `og:image` dla wpisów bez obrazka (`OgImage` kanału) | FeedCord `ImageParserService` | Domyślnie wyłączone; tylko adresy publiczne, pierwsze 256 KB strony, zapamiętane 6 h. |
| Wyłączanie feedu po N błędach z rzędu (`Settings.DisableAfterFailures`) | rss-to-telegram-worker (10 błędów), FeedCord `EnableAutoRemove` | Domyślnie wyłączone. Dashboard pokazuje stan i ma **Pobieraj znowu**; nic nie jest usuwane z `config.json`. |
| Pomijanie parsowania, gdy treść się nie zmieniła (`Settings.SkipUnchangedBody`) | ifnmg-news-bot (`content_hash`) | Domyślnie włączone, `false` = zawsze parsuj. Klucz treści jest zapisany z kopią feedu, więc restart tej samej wersji też z niego korzysta. 106 lokalnych feedów bez `ETag`/`Last-Modified`, 5 sprawdzeń: 510 -> 102 parsowania, CPU 3,43 -> 1,92 s. |

### Spoza tej strony

Co trafiło do 3.2, choć nie było go na liście. Każdą zmianę opisuje
[changelog](../CHANGELOG.md); „włączone” wyłącza `false`, a źródło działa, gdy jego adres jest
w `RSS`.

| Dziedzina | Co doszło | Domyślnie |
|---|---|---|
| Gry bez feedu | Rozdawnictwa z Epic, Steam, GOG i GamerPower; Riot, Blizzard, HoYoverse, Wuthering Waves, AION 2, Path of Exile 2, osu!, Fortnite, Rocket League, Fall Guys, Rockstar, EA, Ubisoft; Xbox Game Pass; awarie i prace serwisowe Epic, Discorda, Riotu, PlayStation, Xboksa, Nintendo i każdej strony Statuspage | źródła |
| Na co dzień | Ostrzeżenia przed pogodą, stanem rzek i innymi zagrożeniami dla powiatu, województwa albo kraju w Europie (IMGW, RSO, MeteoAlarm) | źródła |
| Programy bez feedu | Sterowniki NVIDIA i AMD, Unity, changelogi API OpenAI, Gemini i xAI, nowości ChatGPT; nowe wersje z Flathuba, AUR, Archa, npm, App Store, Google Play, Galaxy Store, Modrintha i innych rejestrów; bety i alphy Discorda i Chrome'a na Androida; Warsztat Steam | źródła |
| Dowolna strona, dowolne API | Listy kart (`Settings.HtmlLists`), JSON dowolnego API (`Settings.JsonLists`), ceny, ogłoszenia, mieszkania i wydarzenia, o których strona mówi wyszukiwarkom, linki strony z aktualnościami bez feedu (`Settings.PageLists`, [pages.pl.md](pages.pl.md)), sitemapy; strona kategorii, tagu, forum, pakietu, gry albo projektu na GitLabie prowadzi do swojego feedu (`Settings.FindFeeds`) | `HtmlLists`, `JsonLists` wyłączone, `PageLists`, `FindFeeds` włączone |
| Steam | Buildy bez SteamCMD (`SteamPics.Direct`), w kilka sekund (`Live`), ukrytych gier (`Tokens`), ze zmianami opisanymi słowami (`Details`) | wyłączone |
| | Każda rozdawana gra i darmowy weekend (`steampics://free`), przeceny wybranych gier (`#sales`), listy życzeń, nowe gry studia, osiągnięcia, bestsellery, najczęściej grane, promocje ze strony głównej, zmiany w buildach CS2, Dota 2 i Deadlock | źródła |
| Posty | Nazwa i obrazek dla każdego kanału (`Username`, `AvatarUrl`), posty po polsku (`Settings.Language`), ciche posty (`Silent`), wiele wpisów w jednej wiadomości (`DigestFrom`), wszystko z dnia albo tygodnia jako jedna (`DigestAt`) | wyłączone |
| | Filmy odtwarzane w poście (`PostVideos`), przycisk przy podcastach, gra albo repozytorium, o którym jest post (`PostSubject`), większe obrazki i bez zepsutych (`DropBrokenImages`) | włączone |
| Teksty | Bez menu, przycisków, spisów treści, podpisów zdjęć i powtórzonych tytułów; listy, tabele, kod i nagłówki jak na stronie (`TidyPosts`) | włączone |
| | `FullText` bierze też artykuły feedów, które dają zajawki, razem z filmami | z `FullText` |
| Żaden post dwa razy, żaden zgubiony | Wpis z dwóch feedów (`OncePerChannel`), nowe adresy (`MovedEntries`), feed, który się wydłuża albo przychodzi w starej wersji (`SkipOldEntries`), awaria w trakcie wysyłki (`SendJournal`), przestawiony config | włączone |
| | Feed, który nagle podaje inne linki (`RepostGuard`) | wyłączone |
| Worker, który działa dalej | Jeden zły feed (`SkipCrashingFeeds`), pełny dysk, uszkodzony stan, cofnięty zegar, długa przerwa na prośbę Discorda; feed, który wrócił, jest zauważany szybciej (`QuickRecovery`); watchdog dla systemd, `xfeeder health` | włączone |
| | Co jest z nim nie tak, jako posty: feedy, które nie odpowiadają, webhook, którego już nie ma, zepsuty `config.json` (`xfeeder://problems`) | źródło |
| Sieć | Nagłówki według adresu (`RequestHeaders`), treści przez proxy (`Proxy.Content`), inny adres Bot API (`Telegram.ApiUrl`) | wyłączone |
| | Strony, które odmawiają nazwie przeglądarki, są pytane jako XFeeder (`HonestUserAgent`) | włączone |
| Narzędzia | Kanał można wstrzymać, `--check-config` znajduje pomyłki, `xfeeder preview` podpowiada przełączniki dla feedu (`--pages`) i mówi, co pomijają filtry kanału (`--channel`), test na losowo zepsutych feedach, [notatki o Ruście](rust-notes/README.pl.md) | – |
| Mniej pracy | 668 feedów i stron sprawdzanych co minutę przez siedem minut, co dziesiąty z nowościami: 288 -> 61 MB pamięci, 51 -> 15 s CPU; 100 feedów: 9,3 -> 1,9 MB zapisu na minutę; teksty feedów: połowa pracy | włączone |

## Po 3.2, na Becie

| Funkcja | Skąd pomysł | Uwagi |
|---|---|---|
| Aktualizacje z dashboardu: **Main** (wydania) albo **Beta** (najnowsza sprawdzona testami zmiana, kompilowana na serwerze) | użytkownik | `Settings.UpdateBranch`, strona **Aktualizacja**, `xfeeder update`. Bez przycisku nic się nie dzieje. Nowy program jest przedtem sprawdzany, działa dalej jako ten sam proces, a jeśli w pierwszych dwóch minutach trzy razy się wyłączy, sam się cofa. |
| Reguły oznaczeń (`Ping` jako lista: role, słowa, ceny dla każdej) i pytanie „Kogo pingować” na stronie kanału | użytkownik, MonitoRSS | W jednej wiadomości każda reguła oznacza raz. |
| Limit prób logowania osobno dla przeglądarki, która już się logowała | [audyt kodu](#audyt-kodu-beta-2026-12-31) | Obcy, którzy zgadują, nie blokują właściciela. |
| Ciaśniejsze ogrodzenie usług systemd (`hardening.conf.example`) | audyt kodu | Opcjonalne. |
| Krótka lista pakietów Pythona dla Scraplinga, z sumami kontrolnymi | audyt kodu | 23 zamiast 75. |

## Kandydaci

| Funkcja | Źródło | Dlaczego / koszt |
|---|---|---|
| Strony Telegraph dla długich postów na Telegramie | RSS-to-Telegram-Bot, flowerss-bot | Długie posty (`Telegram.LongPosts`) i albumy (`Telegram.MediaGroups`) są zrobione. Wymaga konta Telegraph i jego tokenu. Średni. |
| Klient HTTP podszywający się pod TLS przeglądarki | curl-impersonate-rs, warpsock, cuimp | Tylko jeśli `Solver`/Scrapling nie wystarczą; dodaje natywne zależności. |
| Osie czasu Mastodona/Misskey | cf-fedi-timeline-rss-worker | Publiczne konta Mastodona mają już `/@user.rss`; API potrzebne tylko dla osi domowych. Niski priorytet. |
| Fragmenty strony artykułu w szablonie (`{price}` z selektora CSS) | MonitoRSS | Jedno zapytanie na każdy wpis. Większość pokrywają `FullText`, `HtmlLists` i źródła, które same podają cenę. Średnie. |
| Nowy post, gdy zmieni się pole wpisu | MonitoRSS (porównania) | Wbrew zasadzie „żaden wpis dwa razy”, więc tylko dla wybranych feedów. Kroki cen, nowe buildy i koniec rozdawnictwa mają własne źródła. |

### Druga runda (26 kolejnych projektów)

Wzięte z niej: `Solver` zgodny z FlareSolverr (FlareSolverr, Byparr, TRAWL; użycie
zwróconej strony zamiast odtwarzania ciasteczek za byparr-proxy, włączanie per feed za
pluginem fu_cloudflare do TT-RSS), wykrywanie feedów (Easy-to-RSS, morss) i zdjęcia na
Telegramie (RSS-to-Telegram-Bot).

Nieprzydatne dla XFeedera: legitbot (weryfikacja botów po stronie serwera),
quality-playbook (metoda przeglądu z AI, nie funkcja), Major-project-list (lista ćwiczeń),
vinted-bot (scraper serwisu ogłoszeń; jego cichy pierwszy obieg odpowiada `FirstRunSend`),
workery proxy na Cloudflare (framer-proxy-worker, cloudflare-rss-feed-proxy,
rss-proxy-aggregator: strona hostingu), bimp (zamknięte środowisko),
simoniz0r/discord-rss-bot (skrypt powłoki).

## Nieplanowane

| Projekt | Powód |
|---|---|
| Reddit jako źródło (discord-feed-bot) | Już niemożliwe: Reddit wyłączył feedy RSS 13 listopada 2026 i do marca 2027 zamyka publiczne API (zostają zarejestrowane aplikacje, [TechCrunch, 30.9.2026](https://techcrunch.com/2026/09/30/reddit-is-killing-rss-feeds-ending-public-api-access-because-of-ai-bots/)). |
| RSS-Bridge, RSSHub (własny hosting), RSSWorker | *Generatory* feedów; uruchom je obok XFeedera i dodaj ich adresy jako feedy. |
| FreshRSS | Pełny czytnik. WebSub wymaga publicznego adresu zwrotnego, którego worker za NAT nie ma. |
| jpmonette/feed | Biblioteka Go do *tworzenia* feedów. |
| Jackett | Proxy indekserów torrentów (Torznab), niezwiązane. |
| plenaryapp/awesome-rss-feeds | Lista feedów, przydatna tylko razem z importem OPML. |
| Wersje na Cloudflare Workers (cf-fedi-timeline, rss-cloudflare, rss-discord-bot, ifnmg-news-bot) | Inne środowisko (D1/KV/Queues/cron); ich limity na czat pokrywa 500 ms odstępu między wysyłkami i obsługa 429. |
| Komendy slash Discorda do zarządzania feedami (ifnmg-news-bot, rss-discord-bot) | XFeeder wysyła przez webhooki i jest zarządzany przez `config.json`/dashboard; aplikacja bota byłaby nowym komponentem. |


## Audyt wersji 3.1 (2026-12-31)

[Badanie architektury, niezawodności i bezpieczeństwa 3.1](RESEARCH_3_1_ARCHITECTURE.md) (po angielsku)
dotyczyło `main` w wersji 3.1.0. Co stało się z jego priorytetami:

1. Na 429 Discorda XFeeder czeka tyle, ile mówi odpowiedź: naprawione w 3.2 (`50ebd1e`).
2. Adresy publiczne są rozpoznawane po zakresach z rejestrów IANA: naprawione w 3.2 (`23c1f2d`).
3. Post, którego nikt nie potwierdził: 3.2 zapisuje każdy post przed wysłaniem (`SendJournal`),
   a `RetryUnconfirmed` mówi, czy wysłać go znowu. Żaden program nie obieca „dokładnie raz” przez HTTP.
4. Na `retry_after` Telegrama XFeeder czeka w trakcie wysyłki do 60 sekund, dłuższe odkłada na późniejsze
   sprawdzenie.
5. Przeglądarka odpowiada najwyżej 64 MB (3.2, `a2d4811`). Długi test jej pamięci jest otwarty.
6. Pomiary są w changelogu przy każdej zmianie. Obciążenia testowe, które może uruchomić każdy, są otwarte.

## Audyt kodu Beta (2026-12-31)

[Beta source audit](BETA_SOURCE_AUDIT_2026-12.md) (po angielsku) to przegląd kodu przez samo czytanie.
Każde znalezisko zostało potem sprawdzone w kodzie, a gdzie się dało, wypróbowane. Co z nich wyszło,
według ich numerów:

**Naprawione w 3.2**

| Znalezisko | Co to było | Commit |
|---|---|---|
| DELIVERY-001, SENT-001 | Uszkodzony `cache.sending.json` albo `sent.json` był brany za pusty | `2042c35` |
| DELIVERY-002, DISCORD-001 | Zamknięty kanał (429, `shared`) był pytany znowu po sekundzie lub dwóch | `50ebd1e` |
| DELIVERY-004 | Zatrzymanie w chwili zapisywania posta liczyło go jako wysłany | `2e5fe56` |
| DELIVERY-006 | `SteamMerge` mógł wysłać aktualizację dwa razy, gdy Discord nie odpowiedział | `7a7bf7b` |
| SSRF-001, NET-002 | Trzy zakresy IPv6 do testów i dokumentacji uchodziły za publiczne | `23c1f2d` |
| SCRAPLING-001 | Odpowiedź przeglądarki nie miała limitu (teraz 64 MB) | `a2d4811` |
| PARSE-001, PARSE-002, XML-001 | 15 MB drobnych wpisów zajmowało 3,6 GB pamięci (teraz 39 MB) | `aebf711` |
| FEED-001 | Host, który tylko kończy się jak youtube.com, był czytany jak YouTube | `a84f716` |
| SCHEDULER-001 | Wszystkie strony w `.co.uk` albo `.com.pl` były brane za jedną | `5286bdb` |
| STEAMPICS-001 | Uszkodzony `steam_pics.json` był brany za pierwszy start | `5a51dbc` |
| STEAMPICS-002 | Nieudany zapis stanu Steam nie był ponawiany na koniec | `8a4cb0e` |
| DASHBOARD-001, -002, -003 | Nazwy webhooków, dwa formularze naraz, „połączone” bez odpowiedzi | `b79c04e` |
| DASH-001 | Od niezalogowanego przyjmowane było 2 MB (teraz 16 KB) | `fb4c118` |
| REQUEST-003 | Kliknięcie ginęło, gdy jego pliku nie dało się od razu odczytać | `a577b98` |
| OPML-001 | Bardzo długa lista OPML była porównywana sama ze sobą | `936be30` |
| DIAG-002 | `session`, `sid`, `jwt`, `code` było widać w logu | `333f2b7` |
| RELEASE-001 | Wydanie mogło mieć inny numer niż program | `cf76308` |
| SCRAPLING-002, DOCS-001 | Dokumentacja mówiła co innego niż kod | w samym audycie |

**Naprawione po 3.2**

- FEEDSTORE-001, -002: dwa kanały, które pytały o ten sam feed w tej samej chwili, mogły dostać dwie jego
  wersje, a jako ostatnia mogła zapisać się starsza. Teraz drugi czeka na odpowiedź dla pierwszego.
- DASHBOARD-004: dziesięć haseł na minutę było dla wszystkich razem, więc obcy, który zgadywał, blokował
  logowanie właścicielowi publicznego panelu. Przeglądarka, z której już się logowano, ma teraz własne
  dziesięć.
- STEAMPICS-003, -004, DIAG-001: stan Steam trzymał gry, których nikt już nie śledzi (teraz przez miesiąc),
  jego log mógł jednym zapisem przekroczyć 20 MB, a dzienna diagnostyka mieściła dowolnie wiele ostrzeżeń
  (teraz 5000 rodzajów; przy 668 feedach było ich 766).
- SUPPLY-001: pakiety Pythona dla przeglądarki mają teraz sumy kontrolne i jest ich 23 zamiast 75.
- DEPLOY-001: `deploy/systemd/hardening.conf.example` ogradza obie usługi. Jest opcjonalny i wypróbowany na
  prawdziwym systemd: start, feedy, posty, dashboard i jego dziennik, zawieszenie, stop.
- SSRF-002, NET-003: przy `Proxy.Content`, które jest wyłączone, dopóki go nie włączysz, proxy samo jeszcze
  raz szuka adresu strony. Stąd nie da się tego zmienić; przewodnik po konfiguracji mówi, jakie proxy tam
  podać.

**Błędne**

Wypróbowane 1 stycznia 2027: na programie, który celowo wywraca się na jednym feedzie, testami oraz na
26 342 wpisach z 1024 feedów i stron, które zapisał przebieg testowy.

- SCHED-001, RUNONCE-001: awaria na jednym feedzie miałaby zostawiać program półżywy, a `--once` zgłaszać
  sukces. Audyt przeoczył `panic = "abort"` w `Cargo.toml`: kończy się cały program, `--once` z kodem 134,
  a po następnym starcie `SkipCrashingFeeds` pomija ten feed i pozostałe są czytane.
- MOVED-002: wpis miałby uchodzić za stary, przeniesiony, gdy zgadza się tytuł *albo* data i początek tekstu.
  Musi się zgadzać tytuł *i* godzina, po jednym takim na każdej liście, a stary musi zniknąć. Z 54 wpisów
  uznanych za przeniesione wszystkie były przeniesione.
- ONCE-002: wpisy z różnym guid miałyby być różne. Z 1290 par tego samego artykułu w dwóch feedach 386 ma
  dwa różne guid: każda z nich poszłaby podwójnie.
- Połowa FEED-001 o JSON-ie: tekst, w którym stoi `"votes_up":1`, nie jest brany za licznik, bo JSON stawia
  przed cudzysłowami ukośnik. A `5f00::/16` z NET-002 było odrzucane już wcześniej.
- STATE-002: audyt sam to wycofał.

**Prawdziwe na papierze**

- IDENTITY-001: linki, które różnią się tylko za `#` (`/#/article/a`), są jednym wpisem, gdy feed pokazuje
  po jednym naraz i nie ma guid. Żaden z 1024 feedów taki nie jest. Zmiana tego, czym jest wpis, wymagałaby
  przeniesienia wszystkich historii.
- DELIVERY-005, -007: dysk odmawia zapisu, a program ginie przed następnym. DELIVERY-008: jeden zapis trwa
  dłużej niż cały czas, jaki program ma na zatrzymanie (5 s).
- REQUEST-001, -002: sto kliknięć „Zapomnij”, które wszystkie czekają na jeden zajęty kanał.
- MOVED-001, ONCE-001, -003: wpis jest uznany za znany, gdy zgadza się kilka rzeczy: adres albo tytuł oraz
  data albo treść. Dwa z jednym adresem, których tytuły różnią się dopiero za 160. znakiem, to jedna
  historia. Żadnego takiego nie było wśród 26 342 wpisów.
- BUILD-001: obrazy bazowe Dockera nie są przypięte, dzięki czemu każde budowanie bierze poprawki
  bezpieczeństwa z danego dnia. Z czego powstał opublikowany obraz, stoi w jego danych o pochodzeniu.
- STOP-001: bez listy feedów, które wywracają program, próbowane są wszystkie, a to jest bezpieczna strona.
- STEAMNET-001 do -004: wymagają, żeby same serwery Steam wysyłały zepsute odpowiedzi, przez TLS.
- STEAM-001, -002: hasło SteamCMD leży w `.env` z takimi samymi prawami jak w jego skrypcie.
- DASHBOARD-005: cofnięcie nowego webhooka zostawia jego adres w `.env`, gdzie nic go nie używa.
- MARKUP-001: nikt nie znalazł sposobu, żeby zrobić z tego szkodę, audyt też nie.
- RESOURCE-001: 44 GB to 176 odpowiedzi po 256 MiB naraz, przy każdym ustawieniu na maksimum. Bez zmian w
  ustawieniach jest ich najwyżej 16 po 16 MiB; 668 feedów i stron zajęło 61 MB.
