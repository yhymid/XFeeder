# Dashboard

[English](dashboard.md) · **Polski**

`xfeeder dashboard` to strona WWW działającego XFeedera: co wysłał, jakie strony śledzi i
dokąd, a dla chętnych także logi, diagnostyka i każde ustawienie. Jest częścią tego samego
pliku binarnego, nie używa JavaScriptu i nie wymaga instalowania niczego więcej. Powstał
przede wszystkim na telefon; [dlaczego wygląda tak, a nie inaczej](dashboard-design.pl.md).

## Uruchamianie

```sh
./xfeeder dashboard --data-dir /sciezka/do/folderu   # folder z config.json, .env, cache.json
# http://127.0.0.1:3000/
```

Na serwerze uruchamiaj go jako usługę systemd `xfeeder-dashboard` (zob.
[Wdrożenie](deployment.pl.md#dashboard)); startuje, zatrzymuje się i restartuje razem z
workerem.

Dashboard i worker to osobne procesy. Dashboard nigdy sam nie wysyła postów i nie
zapisuje plików historii workera (`cache.json`, `sent.json`): edytuje `config.json` i
`.env`, czyta telemetrię workera i przekazuje mu prośby, np. „sprawdź teraz”, przez małe
pliki (zob. [Prośby do workera](#prośby-do-workera)).

## Dostęp i bezpieczeństwo

| Sytuacja | Co zrobić |
|---|---|
| Własny komputer | Otwórz `http://127.0.0.1:3000/`. Na `127.0.0.1` hasło nie jest potrzebne. |
| Serwer | Zostaw adres `127.0.0.1` i otwórz tunel SSH: `SSH_KEY=~/.ssh/klucz scripts/dashboard-tunnel.sh user@serwer`. Działa dowolny port lokalny: `scripts/dashboard-tunnel.sh user@serwer 8080`. |
| Dostęp z sieci | Ustaw `XFEEDER_DASHBOARD_PASSWORD`, `XFEEDER_DASHBOARD_HOST=0.0.0.0`, a za reverse proxy z HTTPS także `XFEEDER_DASHBOARD_PUBLIC_ORIGIN=https://feeds.example.com`. |
| Ścieżka na stronie, którą już masz, np. `https://example.com/xfeeder/dashboard/` | Zobacz [pod ścieżką strony](#pod-ścieżką-strony). |

- Bez hasła dashboard odmawia nasłuchiwania na adresie innym niż lokalny (loopback).
- Przyjmowane są tylko zapytania z oczekiwaną nazwą hosta (lokalnie: `127.0.0.1`,
  `localhost`, `[::1]` z dowolnym portem), a formularze tylko z tego samego źródła.
- Ciasteczko logowania jest `HttpOnly`, `SameSite=Strict` (i `Secure` przez HTTPS) i
  ważne przez `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` (12 h).
- W ciągu minuty można spróbować dziesięciu haseł. Przeglądarka, z której już się
  logowano, ma dziesięć własnych, więc obcy, którzy zgadują, nie zablokują ci logowania.
  Poznaje ją ciasteczko `xfeeder_known`, przez 180 dni albo do zmiany hasła; samo nikogo
  nie loguje.
- Strony to zwykły HTML ze ścisłą polityką Content-Security-Policy
  (`default-src 'none'`): żadne skrypty nie są ładowane ani uruchamiane. Wyszukiwarki dostają
  informację, żeby ich nie pokazywać (`X-Robots-Tag: noindex`).
- Wartości sekretów z `.env` nigdy nie są pokazywane, tylko informacja, czy są ustawione.
  Adresy webhooków, tokeny i wartości ciasteczek są usuwane z logów, aktywności i
  diagnostyki.

| Zmienna | Domyślnie | Co robi |
|---|---|---|
| `XFEEDER_DASHBOARD_HOST` | `127.0.0.1` | Adres nasłuchiwania. |
| `XFEEDER_DASHBOARD_PORT` | `3000` | Port. |
| `XFEEDER_DASHBOARD_PASSWORD` | – | Hasło; wymagane dla adresu innego niż lokalny. |
| `XFEEDER_DASHBOARD_PUBLIC_ORIGIN` | – | Publiczny adres `https://…` za reverse proxy. |
| `XFEEDER_DASHBOARD_BASE_PATH` | – | Ścieżka tego adresu, pod którą jest dashboard, np. `/xfeeder/dashboard`. |
| `XFEEDER_DASHBOARD_WORKER_CONTROL` | `on` | `off` ukrywa Start/Stop/Restart i odrzuca je, gdy worker działa jako osobna usługa lub kontener (Docker). Drugi worker na tym samym `cache.json` i tak nie wystartuje: worker trzyma blokadę `cache.json.lock`. |
| `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` | `12` | Jak długo trwa logowanie. |
| `XFEEDER_DASHBOARD_LAYOUT` | – | `classic`: tylko strony z [sekcji Developer](#sekcja-developer), pod adresami i z menu, które miały, zanim powstały inne. |
| `XFEEDER_SERVICE_UNIT` | `xfeeder` | Usługa systemd, której dziennik czyta strona **Logi**. |
| `XFEEDER_UPDATES` | – | `off`: bez [aktualizacji](deployment.pl.md#aktualizacja) z dashboardu. `docker`, jak w obrazach: strona mówi, skąd wziąć nowy obraz. |

Można je ustawić w środowisku, w pliku usługi systemd albo w `.env`. Edytor `.env` w
dashboardzie ukrywa i chroni linie `XFEEDER_DASHBOARD_*` i
`XFEEDER_UPDATE*`.

### Pod ścieżką strony

Dashboard może dzielić adres z innymi stronami, tu z nginx pod
`https://example.com/xfeeder/dashboard/`. Sam zostaje na `127.0.0.1`:

```sh
XFEEDER_DASHBOARD_PASSWORD=WYBIERZ_MOCNE_HASŁO
XFEEDER_DASHBOARD_PUBLIC_ORIGIN=https://example.com
XFEEDER_DASHBOARD_BASE_PATH=/xfeeder/dashboard
```

```nginx
location /xfeeder/dashboard/ {
    proxy_pass http://127.0.0.1:3000;
    proxy_set_header Host $host;
}
```

Wszystkie jego linki, formularze i przekierowania mają wtedy tę ścieżkę, a reszta strony nie dostaje
ciasteczka logowania. Proxy może też samo zdejmować ścieżkę (`proxy_pass http://127.0.0.1:3000/;`),
a przez tunel SSH dashboard otwiera się bez niej, jak wcześniej.

## Język

Strony są w języku przeglądarki, po polsku albo po angielsku. Zmieniają go **Ustawienia**
(zapamiętany w ciasteczku `xf_lang`). Treść feedów, linie logów i zawartość plików są
pokazywane bez zmian.

## Strony

W menu są cztery miejsca: na dole telefonu, a na szerokim ekranie po lewej. Od 1200 pikseli to, co
na telefonie jest o jedno naciśnięcie dalej, stoi obok: lista kanałów przy otwartym kanale,
ostatnie posty przy stanie, a od 1800 pikseli także to, co otwarty kanał wysłał. Co da się nacisnąć,
ma szary kształt, reszta to tekst. Po każdej zmianie jest **Cofnij**, które przywraca
`config.json` sprzed niej (`config.json.bak`), dopóki nic innego się nie zmieniło.

### Start

Jedno zdanie mówi, jak jest: wszystko działa, coś jest do naprawy albo XFeeder jest wyłączony
(wtedy z przyciskiem, który go włącza, jeśli dashboard steruje workerem; czy worker działa, widać po
jego blokadzie na `cache.json`). Niżej: co dziś
wysłał, **Dodaj stronę**, co naprawić i ostatnie posty. Do naprawy trafia tylko to, przy czym
ktoś jest potrzebny:

- kanał, którego webhooka Discord już nie zna albo który żadnego nie ma: **Podaj nowy adres**;
- strona, która nie odpowiada od doby, z powodem w zwykłych słowach, albo taka, na której nie
  ma czego śledzić: **Spróbuj teraz** albo **Usuń stronę**.

### Dodawanie strony

Wklej adres strony, gry, kanału na YouTubie albo Twitchu, repozytorium (`https://` można
pominąć, a `@nazwa` to kanał na YouTubie). XFeeder zagląda tam raz i pokazuje ostatnie wpisy;
potem wybierasz kanał. Nową stronę worker sprawdza od razu, a nie dopiero przy następnym
sprawdzeniu jej kanału, a **Wyślij od razu najnowszy wpis** wysyła ten jeden, żeby było widać,
że działa, niezależnie od `FirstRunSend` (w czasie ciszy i przy `DigestAt` razem z następną
wiadomością; strona mówi, kiedy to będzie).

Kalendarz (`.ics`, `webcal://`, strona publicznego kalendarza Google) pokazuje najbliższe wydarzenia
i pyta, kiedy ma przyjść post: gdy wydarzenie się zaczyna, godzinę albo dzień wcześniej, albo gdy
ktoś doda nowe. [Inne pory](calendars.pl.md#kiedy-przychodzi-post) dopisuje się do adresu.

**Nie masz adresu? Wybierz** ma kilka takich, które działają od ręki: darmowe gry, Minecraft,
Fortnite, wyprzedaże na Steamie, zdjęcie dnia i inne, po polsku częściowo inne niż po angielsku.

**Inny kanał na Discordzie** pyta o adres webhooka, z trzema krokami na Discordzie, które do
niego prowadzą, i o nazwę. Adres trafia do `.env` jako `DISCORD_WEBHOOK_1`, `_2` i tak dalej;
`config.json` ma tylko tę nazwę. Pusta instalacja zaczyna się od tej strony.

### Kanały

Wszystkie kanały z włącznikiem (`Enabled`), liczbą stron i czasem ostatniego posta. Strona
kanału ma jego strony, krzyżyk, który usuwa jedną z nich, i dziewięć ustawień:

| Na stronie | W `config.json` |
|---|---|
| Bez dźwięku | `Silent` |
| Całe artykuły | `FullText` |
| Kogo pingować | `Ping`: nikogo, wszystkich online, wszystkich albo jedną rolę; przy każdym poście albo przy wybranych słowach. Kilka reguł, pojedyncze osoby, zniżki i ceny zostają w pełnym formularzu. Tylko z webhookiem. |
| Cisza nocna | `QuietHours`, z `Collect`, gdy jest nowa |
| Tylko wpisy ze słowami, Pomijaj wpisy ze słowami | `Filters.Include`, `Filters.Exclude`. Wzorce i reguły dla pojedynczych pól zostają w pełnym formularzu. |
| Jedna wiadomość dziennie | `DigestAt` |
| Jak często sprawdzać | `TimeChecker` |
| Gdzie wysyłać | `Webhook`: nowy adres, także gdy stary przestał działać |

### Posty

Ostatnie sto postów według dni i szukanie w tytułach i kanałach ostatnich 2000. Na szerokim
ekranie obok są kanały: naciśnięcie pokazuje posty jednego (`/posts?channel=NAZWA`).

### Ustawienia

Dla wszystkich kanałów (`ChannelDefaults`): bez dźwięku, całe artykuły, cisza nocna;
przypomnienie trzy godziny przed końcem darmowej gry (`Settings.GiveawayEnds`); język postów
(`Settings.Language`). Dla tej przeglądarki: jej język i **Tryb developera**, który dodaje do
menu sekcję poniżej (ciasteczko `xf_developer`; ukrywa strony, nie zamyka ich).

**Aktualizacja** mówi, która wersja działa i co jest nowe, i ma do tego jeden przycisk. Nowe wersje
pochodzą z **Main**, czyli gotowych wydań, albo z **Bety**, czyli najnowszego kodu, który jest
kompilowany na serwerze (`Settings.UpdateBranch`). W trakcie strona pokazuje, jak daleko to zaszło;
można ją wtedy zamknąć. Worker i dashboard same idą dalej jako nowa wersja, a wersja, która tu nie
działa, sama się cofa; ręcznie robi to **Wróć do …**. Otwarcie tej strony pyta GitHuba, co jest
nowe, a otwarcie ustawień najwyżej raz dziennie. Wszystko o tym i czego potrzebuje Beta:
[deployment.pl.md](deployment.pl.md#aktualizacja).

## Sekcja Developer

Wszystko, co dashboard miał wcześniej: na co dzień nic z tego nie jest potrzebne. Jej strony:

### Przegląd

- **Sterowanie workerem**: czy worker działa. Worker uruchomiony z dashboardu można tu
  uruchomić, zatrzymać i zrestartować; przy workerze z systemd zamiast przycisków jest
  polecenie `systemctl`. Z `XFEEDER_DASHBOARD_WORKER_CONTROL=off` (Docker) nie ma przycisków,
  tylko informacja.
- Liczniki od startu workera: sprawdzenia, posty, błędy, czasy.
- Wykresy **posty dziennie** (ostatnie 30 dni) i **posty na kanał** (ostatnie 7 dni).
- **Ostatnie posty** z linkami do wiadomości na Discordzie oraz **ostatnie problemy**.
- **Feedy z problemami**: feedy, które zwracają błędy, są blokowane albo odpowiadają
  wolno, z tym, co worker z każdym robi: ponawia przy następnym sprawdzeniu, wstrzymuje do
  danej godziny (po 3 błędach z rzędu przerwa podwaja się, do 6 h) albo wyłącza
  (`Settings.DisableAfterFailures`).
- **Buildy Steama (steampics://)**, tylko przy takich źródłach: stan (tryb na żywo, co kilka
  minut albo błąd; z SteamCMD lub bez niego), ile gier jest czytanych z konta Steam, gry, dla
  których Steam nie pokazuje depotów (bez buildów i gałęzi), ostatnia odpowiedź Steama i błąd,
  przerwa po nieudanym logowaniu oraz połączenie trybu na żywo, ostatnie zapytanie, numer zmiany
  Steama i uruchomione przez niego sprawdzenia. Aktualizowane po każdej odpowiedzi, w trybie na
  żywo co najmniej co `MinIntervalMinutes`.

### Pełne ustawienia kanałów

Lista kanałów w kolejności z `config.json`, z celem (nazwa webhooka i kanał Discorda,
sprawdzane zapytaniem tylko do odczytu; usunięty webhook jest pokazany jako ostrzeżenie),
rzeczywistym odstępem sprawdzania i feedami.

- **Edytuj**: wszystkie ustawienia kanału w jednym formularzu (`Label`, cel, feedy,
  odstęp, `Filters`, `FirstRunSend`, jedna wiadomość o stałych godzinach (`DigestAt`), ciche posty,
  obrazek i tekst ze strony artykułu, godziny ciszy); reszta jako JSON w **Innych ustawieniach**. Zapis kanału z grupy-listy przypina jego obecny
  klucz historii (`CacheKey`), więc edycja nie wyśle ponownie starych wpisów.
- **Duplikuj** i **Usuń** (ze stroną potwierdzenia).
- **OPML** (pod listą): **Eksportuj OPML** pobiera feedy wszystkich kanałów jako jeden plik
  OPML 2.0, folder na kanał, adresy tak, jak są zapisane w `config.json`. **Dodaj feedy**
  bierze wklejony tekst OPML (z innego czytnika, także z zagnieżdżonymi folderami, do 2 MB) i
  dodaje jego feedy do wybranego kanału: feedy, które kanał już ma, i adresy inne niż http(s),
  `rsshub://` i `steampics://` są pomijane, a klucz historii zostaje przypięty jak przy
  zapisie kanału, więc nowa lista nie wyśle niczego starego.
- Kliknięcie kanału otwiera **stronę kanału**:
  - cel, odstęp, posty z ostatnich 7 dni, liczba zapamiętanych wpisów, sprawdzenie
    webhooka;
  - wykres postów dziennie, tabela feedów i ostatnie posty;
  - dla kanału, który wysyła o stałych godzinach (`DigestAt`) albo zbiera wpisy w czasie ciszy:
    co czeka na następną wiadomość i kiedy ona będzie;
  - **Sprawdź teraz**: worker sprawdza wszystkie feedy kanału w następnym cyklu
    (najpóźniej po 30 s);
  - **Wstrzymaj** / **Wznów** (`Enabled` w configu): wstrzymany kanał nie jest sprawdzany, chyba
    że przez Sprawdź teraz. Po wznowieniu wysyła to, co jego feedy jeszcze wymieniają, a czego nie
    wysłał.
  - **Historia wysyłek**: wpisy, które kanał pamięta jako już wysłane, z tytułami.
    **Zapomnij** usuwa jeden z nich, więc wpis **zostanie wysłany ponownie** przy
    następnym sprawdzeniu, jeśli nadal jest w feedzie.

### Strona feedu

Otwierana z linku feedu: gdzie feed jest używany, jego rzeczywisty odstęp (także z
`AdaptivePolling`), stan, czy używana jest przeglądarka (Scrapling) lub solver, ostatnie
zapisane wpisy i podpowiedzi. Gdy kanał z tym feedem ma filtry: które z zapisanych wpisów
pomijają i dlaczego. Dla strony internetowej także to, który feed jest za nią
czytany, albo że żadnego nie znaleziono. **Testuj teraz** pobiera feed raz i pokazuje wpisy tak, jak
czyta je XFeeder; nic nie wysyła i nic nie zapisuje. Wstrzymany albo wyłączony feed ma
**Pobieraj znowu**: worker zdejmuje przerwę albo wyłączenie i pobiera feed od następnego
sprawdzenia (najpóźniej po 30 s).

### Przebudowa postów

Posty wysłane na Discorda (z `sent.json`), od najnowszych, z filtrami po kanale i
tekście. **Przebuduj** edytuje wysłaną wiadomość tak, by miała obecny wygląd (to samo co
`xfeeder rerender` dla jednego posta); nic nowego nie jest wysyłane.

### Aktywność

Zdarzenia workera w czytelnej postaci (sprawdzenia, wysyłki, błędy, decyzje Scraplinga),
z filtrami po kanale, feedzie i tekście. Kliknięcie nazwy kanału lub feedu filtruje po
niej.

### Logi

Ostatnie 200–5000 linii dziennika systemd workera (`journalctl -u xfeeder`), od
najnowszych, z filtrem „tylko ostrzeżenia i błędy” i wyszukiwarką. Sekrety są usuwane
przed wyświetleniem. Użytkownik dashboardu potrzebuje dostępu do odczytu dziennika
(członek grupy `adm` lub `systemd-journal`); `sudo` nie jest używane. Ustaw
`XFEEDER_SERVICE_UNIT`, jeśli usługa ma inną nazwę.

### Diagnostyka

- **System**: wersja i commit gita, PID i czas działania workera, pamięć workera i
  dashboardu, limit API GitHuba (pozostało / limit, czas odnowienia), rozmiary plików
  danych.
- **Rejestrator**: czy `Settings.Diagnostics` jest włączone, i najnowszy raport
  (`diagnostics/summary-*.md`: opóźnienie od publikacji do Discorda, najwolniejsze feedy,
  podpowiedzi).
- **Pliki**: pliki diagnostyki na dysku.

### Pełne ustawienia

- **Ogólne**: `Logs`, `DebugExpert`, `MaxConcurrentChannels`, `MaxConcurrentFeeds`, `FirstRunSend`.
- **Rejestrator diagnostyki**, **Adaptacyjne sprawdzanie**, **Steam + SteamDB w jednym
  poście** (`SteamMerge`), **Posty i feedy** (`Language`, `SteamLanguage`, `GiveawayEnds`,
  `TidyPosts`, `PostSubject`, `DropBrokenImages`, `PostVideos`, `FindFeeds`, `QuickRecovery`,
  `RoundTimes`, `HonestUserAgent`, `MovedEntries`, `SkipOldEntries`, `OncePerChannel`,
  `GiveawayStarts`, `OnTime`, `SendJournal`, `RetryUnconfirmed`, `SkipCrashingFeeds`), **Cloudflare**
  (`Scrapling.ReuseClearance`) i **Telegram** (domyślne dla wszystkich kanałów). Każda sekcja zapisuje ustawienie opisane w
  [przewodniku konfiguracji](configuration.pl.md), więc wyłączenie przywraca wcześniejsze
  działanie.
- **Sieć**: limity i limity czasu z sekcji `network`.
- **Sekrety (.env)**: które zmienne używane w `config.json` są ustawione; ustawienie lub
  podmiana wartości bez oglądania starej.
- **Zapisane ciasteczka Cloudflare**: strony z ciasteczkiem w `clearance.json`, z datą
  wygaśnięcia; **Zapomnij** usuwa jedną (worker sam zauważy zmianę).

### Pliki

- Edytor **.env**: wszystkie niezastrzeżone linie. Poprzedni plik zostaje jako `.env.bak`.
- Edytor **config.json**: cały plik, sprawdzany przed zapisem. Poprzedni plik zostaje
  jako `config.json.bak`.

## Jak działa zapis

- Każdy formularz niesie wersję pliku, z której powstał. Jeśli plik zmienił się w
  międzyczasie (ręcznie albo w innej karcie), zapis jest odrzucany („Konfiguracja
  zmieniła się na dysku od otwarcia tej strony”); odśwież stronę i spróbuj ponownie.
- Plik jest zapisywany atomowo z uprawnieniami `0600`; poprzednia wersja zostaje jako
  `.bak`.
- Worker sam przeładowuje `config.json` i `.env`, zwykle w ciągu kilku sekund; restart
  nie jest potrzebny (poza `Settings.Diagnostics`).

## Prośby do workera

**Sprawdź teraz**, **Zapomnij** i nowa strona zmieniają stan działającego workera, który trzyma
`cache.json` w pamięci. Dlatego dashboard zapisuje jeden mały plik JSON na prośbę do
folderu `requests/` obok `config.json` (folder `0700`, pliki `0600`). W każdym cyklu
harmonogramu (30 s) worker je czyta, wykonuje i usuwa pliki.

- **Sprawdź teraz** sprawia, że kanał jest od razu do sprawdzenia.
- **Zapomnij** usuwa jeden identyfikator z historii kanału i zapisuje `cache.json`. Jeśli
  kanał akurat pracuje, prośba czeka do następnego cyklu.
- **Nowa strona** jest od razu sprawdzana w każdym kanale, który ją ma; z **Wyślij od razu
  najnowszy wpis** wysyłany jest jej najnowszy wpis. Plik powstaje przed zapisem `config.json` i
  czeka na kanał z tą stroną najwyżej dziesięć minut.
- Z `--dry-run` prośby są wykonywane tylko w pamięci.
- Niepoprawne lub za duże pliki są usuwane; w jednym cyklu obsługiwanych jest najwyżej
  100 próśb.

## Rozwiązywanie problemów

| Objaw | Przyczyna i rozwiązanie |
|---|---|
| `403 Untrusted Host` | Adres w przeglądarce się nie zgadza. Użyj `127.0.0.1` lub `localhost`, a za proxy ustaw `XFEEDER_DASHBOARD_PUBLIC_ORIGIN`; proxy musi przekazywać tę nazwę (`proxy_set_header Host $host;`). |
| Za proxy strona nie ma kolorów albo jej linki prowadzą do innych podstron | Jest pod ścieżką, o której nie wie: ustaw [`XFEEDER_DASHBOARD_BASE_PATH`](#pod-ścieżką-strony). |
| Dashboard nie startuje z adresem innym niż lokalny | Ustaw `XFEEDER_DASHBOARD_PASSWORD`. |
| `Address already in use` | Na tym porcie działa już inny dashboard, np. usługa systemd. Użyj go albo ustaw inny `XFEEDER_DASHBOARD_PORT`. |
| Strona Logi: „Cannot run journalctl” albo brak linii | Dodaj użytkownika dashboardu do grupy `adm` lub `systemd-journal` albo ustaw `XFEEDER_SERVICE_UNIT`. |
| „zmieniła się na dysku od otwarcia tej strony” przy zapisie | Plik zmienił się po otwarciu strony. Odśwież stronę. |
| Sprawdź teraz / Zapomnij nic nie robi | Worker nie działa albo używa innego folderu danych. Pliki pozostawione w `requests/` zostaną odebrane po jego starcie. |
| Webhook pokazany jako brakujący | Webhook został usunięty na Discordzie: utwórz nowy i wpisz jego adres do `.env`. |
