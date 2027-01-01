# Konfiguracja XFeedera (`config.json`)

[English](configuration.md) · **Polski**

Dokument ma dwie części:

- **Część 1: przewodnik w trzech poziomach.** Zacznij od poziomu łatwego i idź dalej tylko
  wtedy, gdy czegoś potrzebujesz.
  - [Poziom 1: Łatwy](#poziom-1-łatwy-pierwszy-działający-config): jeden feed na jeden kanał
    Discorda, 5 minut.
  - [Poziom 2: Średni](#poziom-2-średni-kilka-kanałów-wątki-filtry-telegram): kilka kanałów,
    wątki na forum, filtry, Telegram, diagnostyka.
  - [Poziom 3: Trudny](#poziom-3-trudny-strony-które-blokują-boty-cloudflare): strony, które
    blokują boty (Cloudflare i inne zabezpieczenia).
- **Część 2: [wszystkie parametry](#część-2-wszystkie-parametry)**: co robi każdy klucz,
  wartości domyślne i wymagania.

Pełny przykładowy plik: [`config.json.example`](../config.json.example).

**Jak to działa w skrócie:**
- XFeeder co jakiś czas sprawdza **kanały**. Kanał to lista feedów (RSS, Atom, JSON Feed,
  YouTube, zwykła strona z linkiem do feedu) i miejsce, gdzie trafiają nowe wpisy: webhook
  Discorda, Telegram albo oba.
- Każdy wpis jest wysyłany do każdego celu **dokładnie raz**. Historia wysłanych wpisów jest
  w `cache.json`.
- **Zmiany w `config.json` i `.env` są wczytywane same**, przy następnym obiegu (co około
  30 s). Restart jest potrzebny tylko dla `Settings.Diagnostics` i po instalacji Scraplinga.
- Wielkość liter w nazwach kluczy ma znaczenie: `TimeChecker` działa, `timechecker` nie.

---

# Część 1: przewodnik

## Poziom 1: Łatwy (pierwszy działający config)

**Cel:** nowe wpisy z jednego feedu trafiają na jeden kanał Discorda.

**Krok 1. Webhook.** W Discordzie: ustawienia kanału → *Integracje* → *Webhooki* →
*Nowy webhook* → *Kopiuj adres URL webhooka*.

**Krok 2. Plik `.env`** (w tym samym folderze co `config.json`):

```dotenv
DISCORD_WEBHOOK=https://discord.com/api/webhooks/123456/abcdef
```

**Krok 3. Plik `config.json`:**

```json
{
  "channels": {
    "news": {
      "Webhook": "${DISCORD_WEBHOOK}",
      "RSS": ["https://wiadomosci.onet.pl/.feed"],
      "FirstRunSend": 1
    }
  }
}
```

**Krok 4. Sprawdzenie i start:**

```sh
./xfeeder --check-config      # musi pokazać "warnings": []
./xfeeder --dry-run --once    # pobiera feedy, nic nie wysyła: widać, czy feed działa
./xfeeder                     # właściwe uruchomienie
```

### Co znaczy każda linia

| Linia | Znaczenie |
|-------|-----------|
| `"channels": { … }` | Grupa kanałów. Nazwa musi zaczynać się od `channels`. |
| `"news": { … }` | Kanał o nazwie `news`. Nazwa pojawia się w logach, a historia wysłanych wpisów jest pod nią zapisana, więc kanał można potem dowolnie edytować. |
| `"Webhook": "${DISCORD_WEBHOOK}"` | Gdzie wysyłać. `${…}` bierze wartość z `.env`, dzięki czemu adres webhooka nie leży w configu. |
| `"RSS": [ … ]` | Lista feedów. Może być ich wiele. |
| `"FirstRunSend": 1` | Przy pierwszym sprawdzeniu wyślij 1 najnowszy wpis, żeby od razu zobaczyć, że działa. Bez tego XFeeder za pierwszym razem tylko zapamiętuje istniejące wpisy i wysyła dopiero nowe. |

### Co dzieje się domyślnie (nie trzeba tego wpisywać)

| Ustawienie | Domyślnie | Kiedy zmienić |
|------------|-----------|---------------|
| `TimeChecker` (co ile minut sprawdzać) | 30 | Chcesz szybciej: wpis czeka średnio pół interwału, więc przy 30 min to około 15 min opóźnienia. |
| `RequestSend` (ile wpisów na raz z jednego feedu) | 5 | Feed publikuje dużo naraz, a chcesz wszystko: zwiększ. |
| `FirstRunSend` | 0 | Patrz wyżej. |
| `DigestAt` (jedna wiadomość na dzień, na tydzień) | post na każdy wpis | Za dużo postów: `"DigestAt": "18:00"` wysyła o osiemnastej jedną listę ze wszystkim, co nowe. |

**Najczęstsze problemy na tym poziomie:**
- `missing delivery target`: zmienna z `${…}` nie istnieje w `.env` albo jest literówka.
- Nic nie przyszło: pierwsze sprawdzenie tylko zapamiętuje wpisy. Ustaw `FirstRunSend` albo
  poczekaj na nowy wpis.
- `--dry-run` pokazuje 403: strona blokuje boty, patrz [Poziom 3](#poziom-3-trudny-strony-które-blokują-boty-cloudflare).

## Poziom 2: Średni (kilka kanałów, wątki, filtry, Telegram)

```json
{
  "Settings": {
    "MaxConcurrentChannels": 2,
    "FirstRunSend": 1,
    "Diagnostics": true
  },
  "ChannelDefaults": {
    "Webhook": "${DISCORD_WEBHOOK}",
    "TimeChecker": 15
  },
  "Telegram": {
    "BotToken": "${TELEGRAM_BOT_TOKEN}",
    "ChatID": "${TELEGRAM_CHAT_ID}",
    "Enabled": false
  },
  "channels": {
    "news": {
      "Thread": "1419684809055272960",
      "RSS": ["https://wiadomosci.onet.pl/.feed", "https://lowcygier.pl/rss"],
      "Filters": { "Exclude": ["sponsorowany"], "MaxAgeHours": 24 }
    },
    "cs2": {
      "Thread": "1424422020971499670",
      "RSS": [
        "https://store.steampowered.com/feeds/news/app/730",
        "https://steamdb.info/api/PatchnotesRSS/?appid=730"
      ],
      "TimeChecker": 60
    },
    "github": {
      "Thread": "1419683936510148810",
      "RSS": ["https://github.com/yhymid/XFeeder/commits/main.atom"],
      "Telegram": { "Enabled": true },
      "Filters": { "Exclude": ["/^Merge (pull request|branch)/"] }
    }
  }
}
```

### Co włączyć, żeby działało prawidłowo

| Co | Po co |
|----|-------|
| **Kanały z nazwami** (`"news": {…}` zamiast listy `[…]`) | Historia wysłanych wpisów zależy tylko od nazwy, więc przy zmianie webhooka, wątku albo listy feedów nic nie trzeba przenosić. W kanałach w liście `[…]` XFeeder przenosi historię do zmienionego kanału. |
| **`ChannelDefaults`** | Wspólny webhook i interwał wpisujesz raz; kanał może je nadpisać (`cs2` ma 60 min). |
| **`Thread`** | Webhook pisze do wątku albo posta na forum zamiast do samego kanału. ID wątku: prawy klik na wątek → *Kopiuj ID* (włącz tryb dewelopera w ustawieniach Discorda). Webhook z **kanału-forum** nie potrzebuje `Thread`: każdy wpis otwiera tam post. |
| **`MaxConcurrentChannels: 2`** | Wolny kanał (np. strona przez przeglądarkę) nie blokuje pozostałych. |
| **`Filters`** | Odrzucanie niechcianych wpisów (`Exclude`) albo przepuszczanie tylko pasujących (`Include`). Szczegóły w [2.3](#23-filters-filtrowanie-wpisów). |
| **`Telegram`** z `"Enabled": false` w sekcji głównej | **Ważne:** gdy główna sekcja ma token i czat, a nie ma `Enabled: false`, na Telegram idzie **każdy** kanał. Tutaj Telegram jest wyłączony globalnie i włączony tylko w `github`. |
| **`Diagnostics: true`** | Raport `diagnostics/summary-*.md` co 15 minut: ile trwa droga od publikacji do Discorda, które feedy są wolne i które można sprawdzać częściej. Wymaga restartu. |

### Jak dobrać `TimeChecker`

- Opóźnienie to średnio **połowa interwału**: przy 15 min wpis czeka około 7 minut.
- Feedy z GitHuba, Steama i SteamDB zwykle odpowiadają „bez zmian” (304), więc częste
  sprawdzanie prawie nic nie kosztuje.
- SteamDB trzyma odpowiedź w cache przez godzinę: sprawdzanie częściej niż co 60 min nic nie
  da.
- Feedy rzadko aktualizowane (patche gier, commity) mogą mieć 30–60 min; newsy 5–15 min.
- `Settings.AdaptivePolling` sam dobiera krótszy interwał dla każdego feedu (patrz
  [4](#4-settings-ustawienia-ogólne)).
- Raport diagnostyki pokazuje dla każdego feedu, jak często publikuje
  (`publishes every`), i podpowiada, który można sprawdzać częściej.

## Poziom 3: Trudny (strony, które blokują boty, Cloudflare)

Niektóre strony odrzucają programy, które nie są przeglądarką. Najczęściej to Cloudflare
(strona „Just a moment…”, „Verify you are human”). Wtedy XFeeder dostaje błąd 403 zamiast
feedu. Rozwiązanie: **Scrapling**, czyli pobieranie prawdziwą przeglądarką (Chromium), która
sama przechodzi sprawdzenie Cloudflare.

### Krok 1. Upewnij się, że strona naprawdę blokuje

Sprawdź **z serwera, na którym działa XFeeder** (blokady często zależą od adresu IP):

```sh
curl -sI -A "Mozilla/5.0" https://boop.pl/rss | grep -iE "^HTTP|^server|^cf-mitigated"
```

| Wynik | Znaczenie |
|-------|-----------|
| `HTTP/2 200` | Strona nie blokuje. Problem jest gdzie indziej (zły adres, to nie jest feed). |
| `HTTP/2 403` + `cf-mitigated: challenge` | Wyzwanie Cloudflare. Przejdź dalej. |
| `HTTP/2 403` + `server: cloudflare`, bez `cf-mitigated` | Cloudflare blokuje (reguła firewalla). Przeglądarka może pomóc, ale nie musi. |
| `403` / `429` / `503` bez Cloudflare | Inne zabezpieczenie (DataDome, Akamai, Sucuri…) albo limit zapytań. |

W logu XFeedera widać to jako 403 albo
`returned a challenge/block page; no entries this time`.

### Krok 2. Zainstaluj Scrapling (raz)

W folderze z `config.json` (szczegóły w [`scrapling/README.pl.md`](../scrapling/README.pl.md)):

```bash
python3 -m venv scrapling/.venv
scrapling/.venv/bin/pip install --no-deps -r /ścieżka/do/repo/scrapling/requirements.lock.txt
scrapling/.venv/bin/python -m playwright install chromium
scrapling/.venv/bin/python -m patchright install chromium
```

Zrestartuj XFeedera. Gdy włączysz `Logs`, w logu pojawi się
`[Scrapling] Runtime available (scrapling 0.4.x)`.

### Krok 3. Najprostsze ustawienie: przeglądarka tylko gdy trzeba

```json
"Scrapling": {
  "AutoFallback": false,
  "PerUrlConfig": {
    "https://boop.pl/rss": { "fallback": true, "mode": "stealthy-fetch" }
  }
}
```

Adres w `PerUrlConfig` musi być **dokładnie taki sam** jak w kanale.

Co się wtedy dzieje:
1. XFeeder pobiera feed zwykłym zapytaniem (ułamek sekundy).
2. Gdy dostanie 403/429/503 albo stronę wyzwania, otwiera przeglądarkę w trybie
   `stealthy-fetch`.
3. `stealthy-fetch` sam rozwiązuje wyzwanie Cloudflare (`solveCloudflare` jest w tym trybie
   domyślnie włączone, a limit czasu podniesiony do 60 s).

> **Bez `PerUrlConfig` też zadziała:** `AutoFallback` jest domyślnie `true`, więc każdy
> zablokowany feed sam przejdzie na przeglądarkę. `AutoFallback: false` + `fallback` dla
> konkretnych adresów daje kontrolę nad tym, gdzie przeglądarka jest używana (jest wolna
> i zużywa kilkaset MB RAM).

### Krok 4. Strona blokuje zawsze: od razu przeglądarka

Gdy zwykłe zapytanie nigdy nie przechodzi, nie ma sensu go próbować:

```json
"https://boop.pl/rss": { "enabled": true, "mode": "stealthy-fetch" }
```

| `PerUrlConfig` | Zwykłe zapytanie | Przeglądarka | Dla jakich stron |
|----------------|------------------|--------------|------------------|
| `"fallback": true` | najpierw | tylko przy blokadzie | blokują czasem albo przestały blokować |
| `"enabled": true` | nigdy | zawsze | blokują zawsze |
| `"enabled": false` | zawsze | nigdy | nigdy nie używaj przeglądarki dla tego adresu |

Pomiar z produkcji: boop.pl przez przeglądarkę to około 26 s na sprawdzenie; gry-wideo.pl
przestało blokować, więc z `fallback` schodzi z 10,5 s do 0,3 s. Z
`Scrapling.ReuseClearance: true` (tymczasowe, patrz [9.2](#92-parametry-główne)) boop.pl po
pierwszym przejściu przeglądarki zajmuje 8–11 ms.

### Krok 5. Przeglądarka przechodzi, ale wpisów brak albo są niepełne

Strona ładuje treść z opóźnieniem. Dodaj czekanie:

```json
"https://gry-wideo.pl/rss": {
  "fallback": true,
  "mode": "stealthy-fetch",
  "wait": 8000,
  "networkIdle": true
}
```

| Opcja | Kiedy |
|-------|-------|
| `"wait": 8000` | Treść pojawia się po kilku sekundach (czas w ms). |
| `"networkIdle": true` | Czekaj, aż strona skończy pobierać dane. |
| `"waitSelector": ".post"` | Czekaj na konkretny element strony. |
| `"timeoutMs": 90000` | Wolna strona albo długie wyzwanie: więcej czasu (ms). |

Jeśli adres to zwykła strona, a nie feed, dodaj `htmlParseOptions` z selektorami CSS wpisów
(patrz [9.5](#95-htmlparseoptions-strona-bez-feedu)).

### Krok 6. Nadal zablokowane: diagnoza

1. Włącz wyjaśnienia w logu:
   ```json
   "Scrapling": { "AntiBot": { "LogDecisions": true }, "PerUrlConfig": { … } }
   ```
   W logu zobaczysz `Mode stealthy-fetch looks blocked for … score=…` i powody.
2. Spróbuj kolejnych opcji w `PerUrlConfig` (po jednej):
   - `"realChrome": true`: prawdziwy Chrome zamiast Chromium (musi być zainstalowany);
   - `"locale": "pl-PL"`, `"extraHeaders": {"Accept-Language": "pl"}`: wygląda jak polski
     użytkownik;
   - `"proxy": "http://user:hasło@host:port"`: inny adres IP, gdy strona zablokowała IP
     serwera.
3. Alternatywa: zewnętrzny solver FlareSolverr albo Byparr (zwykle w Dockerze), patrz
   [`Solver`](#10-solver-flaresolverr--byparr):
   ```json
   "Solver": { "Url": "http://127.0.0.1:8191", "Feeds": ["https://boop.pl/rss"] }
   ```

### Krok 7. Wydajność przy przeglądarce

| Ustawienie | Po co |
|------------|-------|
| `"Settings": { "MaxConcurrentChannels": 2 }` | Kanał czekający 30 s na przeglądarkę nie blokuje innych kanałów. |
| `"network": { "maxConcurrentScraplingRequests": 1 }` | Najwyżej jedna przeglądarka naraz: mniej RAM-u na małym serwerze. |
| `fallback` zamiast `enabled` | Przeglądarka tylko wtedy, gdy naprawdę trzeba. |
| Nie używaj `ForceGlobal: true` | Przeglądarka dla każdego feedu: kilkadziesiąt razy wolniej. |

**Fałszywe alarmy.** Zdrowy feed RSS/Atom nie jest sprawdzany pod kątem tekstów typu
„captcha”, więc artykuł o captchach nie wywoła przeglądarki. Gdy jakaś zwykła strona HTML
jest błędnie uznawana za blokadę, podnieś `AntiBot.MinConfidence` (domyślnie 40, zakres
0–100) dla tego adresu w `PerUrlConfig[…].antiBot`.

### Inne zaawansowane rzeczy

- Kanał Discorda jako źródło wpisów: [rozdział 6](#6-auth-i-kanał-discorda-jako-źródło).
- Issue, pull requesty, wydania i gałęzie z GitHuba: [6.1](#61-github-api-jako-źródło-authgithubtoken).
- Proxy dla wszystkich zapytań: [rozdział 7](#7-proxy).
- Limity łącza, czasy, blokada adresów prywatnych: [rozdział 8](#8-network-limity-i-czasy).

---

# Część 2: wszystkie parametry

Spis parametrów:

1. [Sekrety i `.env`](#1-sekrety-i-env)
2. [Kanały](#2-kanały)
3. [`ChannelDefaults`](#3-channeldefaults-wspólne-ustawienia-kanałów)
4. [`Settings`](#4-settings-ustawienia-ogólne)
5. [`Telegram`](#5-telegram)
6. [`Auth` i kanał Discorda jako źródło](#6-auth-i-kanał-discorda-jako-źródło)
7. [`Proxy`](#7-proxy)
8. [`network`](#8-network-limity-i-czasy)
9. [`Scrapling`](#9-scrapling-przeglądarka-dla-stron-które-blokują-boty)
10. [`Solver`](#10-solver-flaresolverr--byparr)
11. [Polecenia i zmienne środowiskowe](#11-polecenia-i-zmienne-środowiskowe)
12. [Sprawdzanie configu i częste problemy](#12-sprawdzanie-configu-i-częste-problemy)

## 1. Sekrety i `.env`

Wartość, która w całości ma postać `"${NAZWA}"`, jest zastępowana zmienną `NAZWA`:

1. najpierw ze zmiennych środowiskowych procesu,
2. potem z pliku `.env` leżącego **obok `config.json`**.

| Zapis w configu                         | Wynik                                      |
|-----------------------------------------|--------------------------------------------|
| `"Webhook": "${DISCORD_WEBHOOK}"`       | wartość z `.env`                           |
| `"Webhook": "https://…/${TOKEN}"`       | **nie działa**: zamiana tylko całej wartości; `--check-config` to zgłosi |
| `"${BRAK}"` (brak zmiennej)             | pusty tekst; `--check-config` to zgłosi    |

Zasady:
- Nazwa zmiennej: litery, cyfry i `_`, nie może zaczynać się od cyfry.
- W `.env` jedna zmienna na linię: `NAZWA=wartość` (albo `export NAZWA=wartość`). Cudzysłowy
  wokół wartości są zdejmowane, linie zaczynające się od `#` są pomijane.
- Webhooki i tokeny trzymaj w `.env`, nie w `config.json`. Pliku `.env` nie wrzucaj do gita.

## 2. Kanały

### 2.1 Grupy kanałów: lista albo nazwy

Kanały są w kluczach, których nazwa zaczyna się od `channels` (`channels`, `channels2`,
`channelsNews`…). Każda grupa może być **listą** albo **obiektem z nazwami**:

```json
{
  "channels": [
    { "Webhook": "${HOOK_A}", "RSS": ["https://a.example/feed"] },
    { "Webhook": "${HOOK_B}", "RSS": ["https://b.example/feed"] }
  ],
  "channelsNamed": {
    "news":  { "Webhook": "${HOOK_NEWS}",  "RSS": ["https://news.example/rss"] },
    "steam": { "Webhook": "${HOOK_STEAM}", "RSS": ["https://store.steampowered.com/feeds/news/app/730"] }
  }
}
```

| Rodzaj grupy        | Nazwa kanału w logach | Historia wysłanych wpisów (`cache.json`) |
|---------------------|-----------------------|-------------------------------------------|
| lista `[...]`       | `channels#1`, `channels#2`… | klucz liczony z webhooka, wątku i listy feedów |
| obiekt `{"nazwa": …}` | `news`, `steam`     | klucz `grupa:nazwa`, stały                |

> **Ważne:** w grupie-liście zmiana `Webhook`, `Thread` albo listy feedów daje kanałowi nowy
> klucz historii; w grupie z nazwami robi to nowa nazwa kanału, a w obu nowa nazwa grupy.
> Kanał, który czyta te same feedy i wysyła w te same miejsca co przedtem, jest tym samym
> kanałem pod każdą nazwą, także gdy dwa zamienią się nazwami albo jeden dostanie nazwę używaną
> dawno temu. Kanał przy okazji zmieniony przejmuje to, co jego feedy miały przed zmianą
> configu. Nic więc nie idzie dwa razy ani nie ginie: kanały można edytować, zmieniać
> im nazwy, przestawiać, łączyć i dzielić, a listę zamienić na kanały z nazwami. Działa to
> przez 24 godziny od zniknięcia kanału z configu; kanał, który wróci później w innej postaci,
> zaczyna od nowa (`FirstRunSend`), bo inaczej wysłałby wszystko, co jego feedy opublikowały
> w międzyczasie. Nową historię feedu zaczynają dwie rzeczy: inny adres i dodanie go do
> kanału, który ma już swoją historię. Adres tylko poprawiony nie jest inny: ten, który log
> podaje po stałym przekierowaniu („has moved permanently to …”), albo `https` zamiast `http`,
> `www.` i ostatni ukośnik mniej lub więcej. Własny stały klucz można ustawić parametrem `ID` /
> `CacheKey` (patrz niżej).

Skróty: zamiast obiektu kanał może być samym adresem albo listą adresów. Wtedy wszystkie
pozostałe ustawienia (np. `Webhook`) muszą przyjść z [`ChannelDefaults`](#3-channeldefaults-wspólne-ustawienia-kanałów):

```json
"channels": [
  "https://example.com/feed.xml",
  ["https://a.example/rss", "https://b.example/rss"]
]
```

### 2.2 Parametry kanału

| Parametr       | Typ                    | Domyślnie | Co robi |
|----------------|------------------------|-----------|---------|
| `Label` | tekst | – | Nazwa pokazywana w logach i dashboardzie, np. `"Changelog"`. Nie wchodzi do klucza historii: można ją zmieniać w dowolnej chwili. |
| `Enabled`      | `true` / `false`       | `true`    | `false` wstrzymuje kanał: nic nie jest pobierane ani wysyłane, „Sprawdź teraz” w dashboardzie nadal sprawdzi go raz. Historia zostaje, więc po wznowieniu kanał wyśle to, co jego feedy jeszcze wymieniają, a czego nie wysłał (po `RequestSend`), jak po przerwie całego XFeedera. Strona kanału w dashboardzie ma przycisk **Wstrzymaj**. |
| `RSS` / `Feeds` / `URLs` / `Sources` | lista adresów (lub jeden adres) | – | Feedy kanału. Cztery nazwy znaczą to samo; jeśli użyjesz kilku, listy są łączone, a duplikaty usuwane. |
| `Webhook`      | tekst                  | –         | Webhook Discorda, do którego idą wpisy. |
| `Thread`       | tekst lub liczba       | –         | ID wątku albo posta na forum, do którego webhook ma pisać (wątek musi być w kanale webhooka). |
| `ForumTags`    | lista ID (albo jedno, albo tekst z przecinkami) | – | Dla webhooka z kanału-forum albo kanału multimediów bez `Thread`: każdy wpis otwiera tam własny post nazwany tytułem wpisu (`Settings.ForumPosts`) i dostaje on te tagi, najwyżej pięć. Forum, które wymaga tagu, bez nich postów nie przyjmie. Aplikacja Discorda nie pokazuje ID tagu; widzi je bot w `available_tags` kanału (`GET /channels/<id kanału>`). |
| `Username`, `AvatarUrl` | tekst, URL | takie, jak ma webhook | Nazwa i obrazek nad postami kanału na Discordzie, żeby odróżnić kanały, które piszą przez jeden webhook: `"Username": "Okazje"`. `{site}` to host artykułu wpisu, `{author}` i `{subject}` (gra albo repozytorium) też są z wpisu: z `"Username": "{site}"` i `"AvatarUrl": "https://www.google.com/s2/favicons?domain={site}&sz=128"` każdy post przychodzi od swojej strony, z jej ikoną (usługa Google, którą Discord pyta o obrazek). Najwyżej 80 znaków; Discord nie przyjmuje nazwy z „discord” ani „clyde”: taki post ma nazwę webhooka. Zbiorcza wiadomość ma to, co jej wpisy mają wspólne. Edycja ich nie zmienia. Slack i Mattermost mają [własne](#25-slack-mattermost-i-webhook-json). Także w `ChannelDefaults`. |
| `Slack` / `Mattermost` | adres albo obiekt | – | Webhook przychodzący Slacka albo Mattermosta, do którego wpisy też idą, zob. [2.5](#25-slack-mattermost-i-webhook-json). |
| `JsonWebhook`  | adres albo `{ "Webhook", "Body", "Headers" }` | –         | Każdy wpis idzie też jako JSON (POST) na ten adres, zwykły albo w kształcie, którego chcą ntfy, Gotify, Teams i inne, zob. [2.5](#25-slack-mattermost-i-webhook-json). |
| `TimeChecker`  | liczba (minuty)        | `30`      | Co ile minut sprawdzać kanał. Wartość ≤ 0 lub niepoprawna = 30. |
| `RequestSend`  | liczba                 | `5`       | Ile najwyżej wpisów wysłać na jedno sprawdzenie i jeden feed. Reszta poczeka na kolejne sprawdzenie. |
| `FirstRunSend` | liczba ≥ 0             | z `Settings.FirstRunSend`, inaczej `0` | Ile najnowszych wpisów wysłać, gdy feed jest widziany pierwszy raz. Pozostałe są tylko oznaczane jako widziane. Feed, który nie ma jeszcze wpisów (nowy blog, repozytorium bez wydań), dostaje swoje pierwsze wpisy wysłane. |
| `DigestFrom`   | liczba ≥ 2             | –         | Wiele nowych wpisów naraz jako jedna wiadomość: przy `4` sprawdzenie, które znajdzie co najmniej cztery nowe wpisy jednego feedu, wysyła na Discorda i Telegrama jedną wiadomość z ich listą (tytuł prowadzi do wpisu, od najstarszego; czego nie mieści jedna wiadomość, idzie w kilku, 200 w jednym sprawdzeniu, a reszta przy następnym) zamiast posta na każdy: dziesięć gier dodanych do Game Passa, strona, która w południe publikuje cały dzień, to, co przyszło, gdy XFeeder był wyłączony. Jej pierwszy wiersz mówi, co przyszło i skąd: `🗂️ 15 nowych commitów · yhymid/XFeeder · Beta`, `🗂️ 8 nowych gier · Steam`. Mniej wpisów to zwykłe posty. `RequestSend` nie ogranicza listy. Slack, Mattermost i webhooki JSON dostają zwykłe posty, a Discord i Telegram także, gdy odrzucą wiadomość. Także w `ChannelDefaults`. |
| `DigestAt`     | godzina albo ich lista | –         | Wszystko nowe jako jedna wiadomość o stałych godzinach: `"18:00"`, `["08:00", "18:00"]`, `"Fri 18:00"` (raz w tygodniu; od `Mon` do `Sun`). Feedy są sprawdzane jak zawsze, a pomiędzy tymi godzinami nic nie jest wysyłane; to, co przyszło, jest zachowywane, także po restarcie. Wiadomość wymienia wszystkie wpisy, tytuł prowadzi do wpisu: feedy z kilkoma pod swoją nazwą, w kolejności z kanału, potem reszta, każdy ze swoją stroną (albo grą, repozytorium, kanałem na YouTube); darmowa gra, promocja, premiera i wydarzenie mówią też, do kiedy albo od kiedy trwają i ile teraz kosztują. Długa lista to kilka wiadomości, pojedynczy nowy wpis to zwykły post. Slack, Mattermost i webhooki JSON dostają o tej godzinie zwykłe posty. Jeśli XFeeder był wtedy wyłączony, wiadomość przychodzi po jego starcie; jeśli Discord nie odpowiadał, przychodzi, gdy znów odpowiada, ze wszystkim, co było nowe do tej pory. To, co jest stanem, a nie nowością (rozdania, trwające ostrzeżenia, ceny, kto nadaje), jest sprawdzane tylko o tej godzinie. „Sprawdź teraz” wysyła wiadomość od razu. Godziny są czasem maszyny (zmienna `TZ`, `/etc/localtime`); z własnym przesunięciem: `{ "At": "18:00", "UtcOffset": "+01:00" }`. `QuietHours` wtedy się nie liczą, poza `"Silent": true` w nich. Także w `ChannelDefaults`. |
| `Filters`      | obiekt                 | –         | Filtr wpisów, patrz [2.3](#23-filters-filtrowanie-wpisów). |
| `Replace`      | lista                  | –         | To, co strona dopisuje do każdego posta, znika albo dostaje inne słowa, patrz [2.6](#26-replace-co-strona-dopisuje-do-każdego-posta). Także w `ChannelDefaults`. |
| `Ping`         | ID roli albo obiekt    | –         | Wzmianka roli, osób albo @everyone nad postem na Discordzie, patrz [2.4](#24-ping-wzmianki). |
| `OgImage`      | `true` / `false`       | `false`   | Wpis bez obrazka dostaje ten, który jego strona artykułu podaje dla podglądów linków (`og:image`, inaczej `twitter:image`). Jedno zapytanie na artykuł (tylko adresy publiczne, pierwsze 256 KB, najwyżej 8 s), zapamiętane na 6 godzin. Także w `ChannelDefaults`. |
| `FullText`     | `true` / `"short"` / `false` | `false`   | Wpis z małą ilością własnego tekstu (poniżej 200 znaków: feed z samymi tytułami), wpis, którego tekst urwał sam feed („[…]”, zwykły skrót z WordPressa), i każdy wpis feeda, który ma same streszczenia (co najmniej pięć tekstów, żaden nie ma 1000 znaków ani linku, nagłówka czy listy), dostają tekst swojej strony artykułu jako treść posta; streszczenie, którego artykuł sam nie powtarza, zostaje nad nim; strona pracy naukowej daje swój abstrakt; wpis bez tekstu, którego strona nie ma artykułu (gra, program, mapa), dostaje to, co strona mówi o sobie (`"short"`: tylko wpisy z małą ilością tekstu i tylko artykuły). Wpis, który prowadzi do części strony (`…/release-notes/#v2`), dostaje tę część; jedna z wielu wersji opisanych na wspólnej stronie i wpis, którego strona nie mówi więcej niż feed (GitHub, sterowniki, paczki, Telegram, Bluesky, YouTube), zostają przy swoim tekście. Listy wiadomości Blizzarda, Riot, EA, Ubisoftu, Epic, Rockstar i AMD mają najwyżej streszczenia, więc ich wpisy zawsze dostają to, co ma strona; dla Minecrafta, AION 2 i Wuthering Waves pochodzi on z pliku, który czyta strona. Artykuł: `<article>` strony (albo `main`, albo typowe klasy treści artykułu), a jeśli ich nie ma, blok z największą ilością tekstu w akapitach, a w braku i tego tekst, który strona podaje wyszukiwarkom (`articleBody`, nie w płatnych artykułach); nagłówki, akapity, listy, cytaty i kod z linkami, jego filmy jako linki, bez menu, tagów, przycisków udostępniania, notek o autorze, daty i autora pod tytułem, komentarzy, próśb o subskrypcję albo obserwowanie, podpisów o autorze zdjęcia, linków do innych artykułów i tego, co było też w ostatnich artykułach serwisu (`Settings.TidyPosts: false` je zostawia). Okazja z serwisów Peppera (pepper.pl, mydealz.de, hotukdeals.com, dealabs.com i pozostałych) ma cały tekst, kod, rabat względem następnej najlepszej ceny, początek (gdy jeszcze nie trwa), koniec i koszt dostawy. Jedno zapytanie na artykuł (tylko adresy publiczne, pierwszy 1 MB, najwyżej 10 s), zapamiętane na godzinę. Także w `ChannelDefaults`. |
| `FoldText`     | `true` / liczba / `false` | `false` | Długi tekst rozwija się w swoim poście na Discordzie: widać jego początek, a „Czytaj dalej” pod nim pokazuje resztę w tej samej wiadomości temu, kto naciśnie. Dzięki temu kanał z długimi postami nadal da się przejrzeć. `true` = na wierzchu zostaje około 600 znaków, liczba = tyle znaków (100–3000). Tekst jest dzielony tam, gdzie kończy się akapit albo linia; nagłówek idzie razem z tekstem pod nim, a jego nazwa stoi pod „Czytaj dalej”. W poście jest wtedy tyle tekstu, ile mieści wiadomość (3500 znaków, niezależnie od `PostText.Length`). Krótkie teksty zostają bez zmian, tak samo post z `Template.Discord`. Discord ma to od grudnia 2026; starsza wersja aplikacji może tego nie pokazać. W Telegramie służy do tego `<blockquote expandable>` w `Template.Telegram`. Także w `ChannelDefaults`. |
| `YouTubePlayer` | `true` / `false`      | `false`   | Film z YouTube można obejrzeć w jego poście na Discordzie: tytuł, kanał i czas, a pod nimi własny odtwarzacz Discorda dla linku, który pojawia się mniej więcej sekundę po poście. Także Shorty i transmisje. Odtwarzacz dostaje tylko klasyczna wiadomość, więc post nie ma ramki, własnego obrazka ani przycisku. Wzmianka z `Ping` stoi nad nim. Telegram robi swój odtwarzacz sam. Także w `ChannelDefaults`. |
| `AudioPlayer`  | `true` / `false`       | `false`   | Odcinka podcastu albo artykułu czytanego na głos można posłuchać w jego poście na Discordzie: tytuł, tekst, autor i czas, a pod nimi własny odtwarzacz Discorda dla pliku dźwiękowego, który pojawia się kilka sekund po poście. Discord ma go od listopada 2026. Odtwarzacz dostaje tylko klasyczna wiadomość, więc post nie ma ramki, obrazka ani przycisku, a jego tekst ma najwyżej około 1700 znaków. Bez tej opcji taki post ma przycisk „Listen (52 min)”, który otwiera plik w przeglądarce. Nie działa z `Template.Discord`. Także w `ChannelDefaults`. |
| `Silent`       | `true` / `false`       | `false`   | Posty przychodzą bez powiadomienia: bez pusha i dźwięku na Discordzie i Telegramie, wzmianka na Discordzie nadal oznacza kanał. Nie dotyczy Slacka, Mattermosta i webhooków JSON. Tylko w nocy: `QuietHours` z `"Silent": true`. Także w `ChannelDefaults`. |
| `QuietHours`   | `{ "From": "23:00", "To": "07:00" }` | –         | W tych godzinach kanał nie jest sprawdzany automatycznie, więc nic wtedy nie idzie; pierwsze sprawdzenie po tym czasie wysyła to, co przyszło w międzyczasie (`RequestSend` na feed nadal to ogranicza). Godziny są czasem lokalnym maszyny (zmienna `TZ` albo `/etc/localtime`; w Dockerze ustaw `TZ`), albo dodaj `"UtcOffset": "+01:00"` (stałe przesunięcie, bez zmiany czasu). Okno może przechodzić przez północ. „Sprawdź teraz” w dashboardzie i `--once` sprawdzają mimo to. Feed, który trzyma tylko kilka wpisów, może część z nich zgubić przed końcem okna (listy okazji Peppera i mydealz sięgają od jednej do czterech godzin wstecz). Z `"Collect": true` feedy są sprawdzane także w oknie: nic nie jest wysyłane, to, co mają, jest zachowywane, również po restarcie, i wszystko idzie na końcu okna (`RequestSend` tego nie wstrzymuje). To, co jest stanem, a nie nowością (rozdania, trwające ostrzeżenia, ceny, kto nadaje), jest sprawdzane dopiero na końcu. Z `"Digest": true` to pierwsze sprawdzenie wysyła na Discorda i Telegrama jedną wiadomość z listą nowych wpisów ze wszystkich feedów kanału (tytuł z linkiem do wpisu, autor albo strona; od najstarszego, najwyżej 50, z `Collect` wszystkie, długa lista w kilku wiadomościach) zamiast posta dla każdego; pojedynczy nowy wpis dostaje zwykły post, Slack, Mattermost i webhooki JSON dostają zwykłe posty. Gdy Discord albo Telegram nie odpowiada, wiadomość zbiorcza jest próbowana przy następnych sprawdzeniach, a z `Collect` feedy są dalej sprawdzane i zachowywane, aż dojdzie; wpisy z odrzuconej idą zwykłymi postami. Z `"Silent": true` nic nie czeka: kanał jest sprawdzany i wysyła jak zawsze, a jego posty w tym oknie przychodzą bez powiadomienia (wtedy nie ma wiadomości zbiorczej). Także w `ChannelDefaults`. |
| `Template`     | `{ "Discord": "📰 **{title}**\n{text}", "Telegram": "<b>{title}</b>\n\n{text}" }` | –         | Tekst postów z feedów kanału własnymi słowami: `{title}`, `{text}` (tekst posta, który pokazuje zwykły układ), `{link}`, `{author}`, `{site}` (host linku), `{subject}` (gra albo repozytorium, patrz `Settings.PostSubject`), `{date}` (w strefie czasowej czytającego), `{categories}`, `{offer}` (linia oferty darmowej gry). Wartości są escapowane dla celu, więc tytuł nie zmieni układu. Linia, w której wszystkie pola są puste, znika (na Telegramie zostaje z niej znacznik, który otwiera albo zamyka dla innych linii); reszta tekstu i nieznane `{słowo}` zostają. Obrazek, przyciski i linia Steam/SteamDB zostają; filmy YouTube, wiadomości z Discorda i zmiany Steam PICS mają swój układ. Szablon, który nie daje tekstu, tekst na Telegrama dłuższy niż 4096 znaków albo HTML, którego Telegram nie przyjmuje (niezamknięty znacznik, `<br>`, samo `<`), wraca do zwykłego układu; `--check-config` pisze, co jest nie tak z HTML-em. `xfeeder rerender` używa aktualnego szablonu. Także w `ChannelDefaults`. |
| `ImageProxy`   | prefiks URL albo `false` | `Settings.ImageProxy` | Przekaźnik obrazków tego kanału albo `false` bez niego; patrz `Settings.ImageProxy`. `ImageProxyHosts` tak samo. |
| `Telegram`     | obiekt                 | –         | Ustawienia Telegrama dla tego kanału, patrz [Telegram](#5-telegram). |
| `Discord`      | obiekt                 | –         | Kanał Discorda jako **źródło** wpisów, patrz [rozdział 6](#6-auth-i-kanał-discorda-jako-źródło). |
| `AdaptivePolling` | `false` / obiekt     | z `Settings` | Interwał na feed dla tego kanału, patrz [4](#4-settings-ustawienia-ogólne). |
| `ID` / `Key` / `CacheKey` | tekst       | –         | Własny, stały klucz historii kanału (zamiast liczonego). |

Wymagania kanału (sprawdza je `--check-config`):
- co najmniej jedno źródło: feed (`RSS`…) albo `Discord`;
- co najmniej jeden cel: `Webhook` albo pełny Telegram (`BotToken` i `ChatID`).

#### Jakie adresy działają jako feed

| Źródło | Przykład | Uwagi |
|--------|----------|-------|
| RSS / Atom | `https://example.com/feed.xml` |
| JSON Feed / JSON API | `https://example.com/feed.json` |
| Kanał YouTube | `https://www.youtube.com/feeds/videos.xml?channel_id=UC…` albo strona kanału: `https://www.youtube.com/@nazwa` (także `/channel/UC…`, `/c/…`, `/user/…`); jej zakładka dla części filmów: `…/videos` (filmy bez Shortów), `…/shorts`, `…/streams`; playlista: `https://www.youtube.com/playlist?list=…` | Strona jest czytana jako jej feed (`/channel/UC…/videos` to `?playlist_id=UULF…`, `/shorts` `UUSH…`, `/streams` `UULV…`). Strona `@nazwa`, `/c/` albo `/user/` nie pokazuje id kanału w adresie, więc jest pobierana raz (około 2,5 MB), a potem, także po restarcie, używany jest feed, który podaje (`Settings.FindFeeds`). Historia idzie za adresem feedu, więc zamiana adresu strony na adres feedu jej nie gubi. Short (feed linkuje go jako `/shorts/<id>`) dostaje kategorię `Shorts`; `"Filters": { "Exclude": ["/^Shorts$/"], "Fields": ["categories"] }` pomija Shorty. |
| Strona WordPress (REST API) | `https://wordpress.org/news/wp-json/wp/v2/posts?per_page=10&_embed` (bez ładnych linków: `https://example.com/?rest_route=/wp/v2/posts&_embed`; filtry: `categories=12`, `tags=`, `search=`) | Czytana własnym parserem: tytuł bez encji, zajawka, tekst artykułu (`Settings.PostText`), obrazek wyróżniający, autor i kategorie (`_embed` daje je w tej samej odpowiedzi). RSS strony też działa, bez obrazka i autora. |
| Commity na GitHubie | `https://github.com/user/repo/commits/main.atom` |
| Newsy gry na Steamie | `https://store.steampowered.com/feeds/news/app/730`, a z `/?l=polish` na końcu po polsku tam, gdzie studio tłumaczy swoje newsy (Valve, CD PROJEKT RED, Rockstar), poza tym po angielsku. Wpisy są te same, więc po dopisaniu tego do adresu nic nie idzie drugi raz. Dla wszystkich gier naraz: `Settings.SteamLanguage` |
| Newsy gry ze Steama z podziałem na łatki i newsy | `https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730&count_before=0&count_after=5&lang_list=0`: te same posty i identyfikatory co w RSS (historia jest zapisywana per adres, więc po zmianie źródła stare posty powstrzymuje `FirstRunSend`), ale każdy wpis dostaje kategorię `Patch`, `Major update`, `Beta`, `Release` albo `News`, a transmisje są pomijane. Notatki do buildu z gałęzi beta lub testowej (`public-beta`, `latest_experimental`, …) dostają `Beta`. Darmowy okres próbny (weekend "Play for Free", typ wydarzenia 31) zostaje `News` i dostaje też `Free trial`; każdy wpis ma też surowy typ, `event_type:<n>`. Data to chwila publikacji posta, a nie początek wydarzenia. `count_after=5` zmniejsza pobieranie o połowę (5 najnowszych postów). `lang_list=12`: po polsku tam, gdzie jest tłumaczenie; kategorie zostają. Same łatki: `"Filters": { "Include": ["Patch", "Major update"], "Fields": ["categories"] }`. Obrazki pochodzą z samego posta. Steam nie dokumentuje tego adresu; powrotem jest RSS z wiersza wyżej. |
| Issue, PR, wydania, gałęzie z GitHuba | `https://api.github.com/repos/user/repo/releases`, patrz [6.1](#61-github-api-jako-źródło-authgithubtoken) |
| Buildy i gałęzie gier prosto ze Steama | `steampics://730`: nowy build `public` (kategoria `Build`, link do strony patch notes na SteamDB, ten sam co w RSS SteamDB; historia jest zapisywana per adres, więc po zmianie źródła stare posty powstrzymuje `FirstRunSend`), dodana lub usunięta gałąź (`Branch added` / `Branch removed`, np. `1.42.0.0` w CS2) i nowy build innej gałęzi (`Branch build`). Nie wymaga innego programu ani konta: XFeeder pyta samego Steama, o wszystkie adresy `steampics://` z configu naraz i najwyżej co 10 minut, a z `"SteamPics": { "Live": true }` w ciągu sekund. Pierwsza odpowiedź daje jeden wpis, aktualny build, który pierwsze sprawdzenie oznacza jako widziany (albo wysyła przy `FirstRunSend`). Ustawienia: [`Settings.SteamPics`](#settingssteampics). Niektóre gry Steam ukrywa (Deadlock, Risk of Rain 2, NARAKA 23.11.2026): bez [ich tokena dostępu](#settingssteampics) nie dają wpisów, więc zostaw dla nich feed sklepu. Używaj tego zamiast `steamdb.info/api/PatchnotesRSS/`, którego SteamDB prosi nie odpytywać automatycznie. |
| Darmowe gry (Epic, Steam, GOG) | Epic: `https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=PL&allowCountries=PL` (gry darmowe teraz i następne jako `Upcoming`; taka gra przychodzi jeszcze raz, gdy już jest za darmo: `Settings.GiveawayStarts`). Steam (do zatrzymania): `https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={"query":{"start":0,"count":50,"filters":{"price_filters":{"min_discount_percent":99},"type_filters":{"include_apps":true,"include_dlc":true}}},"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true,"include_all_purchase_options":true}}`. GOG: `https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack,dlc&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:trending&page=1` (to, co w katalogu nic nie kosztuje, i gra, którą GOG rozdaje na stronie głównej; tylko ona: `https://www.gog.com/#giveaway`; bez niej: `#catalog` na końcu adresu). Wysyłane są tylko gry darmowe i normalnie płatne (bez promocji, dem i free-to-play). Post pokazuje „🎁 Free now · until …” w strefie czasowej czytającego, przekreśloną normalną cenę i przycisk `Claim` (oferta, która jeszcze się nie zaczęła, dostaje `Open`, bo nie da się jej jeszcze odebrać). Kategorie: `Free now` albo `Upcoming` oraz `Epic Games`, `Steam` albo `GOG`, a dla dodatków `DLC` (Steam często rozdaje same DLC: odfiltrujesz je przez `"Filters": { "Exclude": ["/^DLC$/"], "Fields": ["categories"] }`). To backendy samych sklepów, a nie opisane API; dzień bez darmowej gry to pusty feed. Gra, którą Epic albo Steam rozdaje znowu po co najmniej 30 dniach, jest wysyłana ponownie; tak samo ta ze strony głównej GOG-a, ale jego katalog nie podaje dat, więc druga oferta stamtąd nie przychodzi. Odpowiedź Epica jest cache'owana przez około 30 minut, więc częstsze sprawdzanie nic nie daje. Świąteczne gry-niespodzianki Epica (grudzień) nie mają ceny, ale też są wysyłane: gra dnia jako `Free now`, następna jako `Upcoming`, gdy ma już nazwę, mniej więcej godzinę wcześniej (dopóki to tylko „Mystery Game 11”, z kategorią `Mystery`, posta o niej nie ma, chyba że `GiveawayStarts` to `false`). Darmowe weekendy Steama dla wybranych gier: `https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":236390},{"appid":1172470}],"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true}}` (appid gier do obserwowania). Gra, w którą Steam pozwala wszystkim grać za darmo przez kilka dni, jest wysyłana jako `Upcoming` z `Free weekend` przed startem i jako `Free weekend`, gdy się zacznie, z „🎁 Free weekend · until …” i przyciskiem `Open` (gra zostaje płatna: bez przekreślonej ceny i bez `Claim`); jej następny darmowy weekend jest wysyłany ponownie. Nie ma kategorii `Free now`, więc kanał z rozdawnictwami filtrowany po `Free now` ich nie dostaje. |
| Kiedy na Steamie jest wyprzedaż: cztery w całym sklepie, Next Fest i festiwale jednego rodzaju gier | `https://partner.steamgames.com/doc/marketing/upcoming_events` | Kalendarz, który Valve prowadzi dla twórców gier, na miesiące naprzód. Wydarzenie to post, gdy się zaczyna, z dniem i godziną końca; wyprzedaże w całym sklepie i Next Fest także wtedy, gdy znane są ich dni, gdy się zmienią albo gdy zostaną odwołane. Kategorie do filtrowania: `Sale`, `Next Fest`, `Fest` oraz `Started`, `Announced`, `Cancelled`: `"Filters": { "Include": ["/^(?:Sale\|Next Fest)$/"], "Fields": ["categories"] }` pomija około dwudziestu małych festiwali rocznie. Wystarczy `"TimeChecker": 60`. |
| Wydarzenia z kalendarza: mecze, wyścigi, koncerty, spotkania, dni wolne | Adres jego pliku `.ics`, także `webcal://…` i strona publicznego kalendarza Google: `https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h` | Post, gdy wydarzenie się zaczyna; `#before=1h` = godzinę wcześniej, `#new` = gdy pojawi się w kalendarzu. Worker budzi się na tę porę. Wszystko o nich: [calendars.pl.md](calendars.pl.md) |
| Ktoś zaczyna nadawać na Twitchu | Strona kanału: `https://www.twitch.tv/gamesdonequick` | Post, gdy zaczyna się transmisja: „🔴 GamesDoneQuick nadaje na żywo: …”, z tytułem, kategorią (grą), kadrem i godziną startu. Transmisja, która się zerwie i wróci w pół godziny, to ta sama. Bez konta i klucza: strona mówi to wyszukiwarkom. Sprawdzenie to około 90 KB, więc daj takim kanałom własne `"TimeChecker": 5`, a nie najkrótsze możliwe. Kategorie do filtrowania: `Live` i gra, `"Include": ["Counter-Strike"], "Fields": ["categories"]`. Ostatnie filmy albo klipy kanału: ten sam adres z `#list`. |
| Rozdawnictwa i darmowe weekendy na Steamie, wszystkich gier | `steampics://free`, albo `steampics://free?cc=pl` z cenami i ofertami jednego kraju. Od samego Steama: dla niego taka oferta to pakiet, który zmienia się, gdy przychodzi jej czas, a XFeeder pyta, które pakiety się zmieniły. Dlatego znajduje darmowy weekend każdej gry, nie tylko tych, które kazano mu śledzić, a z `"SteamPics": { "Live": true }` kilka sekund po starcie. Wpisy są takie same jak z adresów Steama wyżej (`Free now`, `Free weekend`, `Upcoming`, `DLC` w kategoriach), więc kanał z oboma źródłami wysyła ofertę raz. Pierwsze sprawdzenie sięga około dziesięciu godzin wstecz. Steam pamięta pół doby: ofert, które zaczną się, gdy XFeeder jest wyłączony dłużej, nie znajdzie. Ustawienia: [`Settings.SteamPics`](#settingssteampics). |
| Przeceny (Steam, GOG) | Jedna gra na Steamie: jej strona w sklepie z `#sales` na końcu, `https://store.steampowered.com/app/1245620/ELDEN_RING/?cc=pl&l=polish#sales` (`cc`: kraj, którego cenę podać, bez niego USA; `l=polish`: język opisu). Od 50 % w górę: `#sales=50`. Kilka gier: adres `GetItems` z wiersza wyżej z ich numerami i `#sales`. To, co Valve pokazuje na stronie głównej sklepu (oferty dnia i dziesięć najlepiej sprzedających się przecen): `https://api.steampowered.com/IStoreMarketingService/GetItemsToFeature/v1/?input_json={"context":{"language":"polish","country_code":"PL","steam_realm":1},"data_request":{"include_assets":true,"include_basic_info":true},"include_dailydeals":true,"include_top_specials_count":10}#sales`. Popularne gry w promocji: adres `Query` z wiersza wyżej z `"min_discount_percent":50` i `#sales` albo katalog GOG bez `price=between:0,0`: `https://catalog.gog.com/v1/catalog?limit=20&order=desc:trending&discounted=eq:true&productType=in:game,pack&countryCode=PL&currencyCode=PLN&locale=pl-PL#sales=80` | Jeden post na promocję: "ELDEN RING −35%: 161,85 zł", ze zwykłą ceną, a na Steamie także z końcem promocji; kategoria `Sale`. Darmowe gry przychodzą jak w wierszu wyżej. Gdy gra była tak samo tania w ostatnich 30 dniach, Steam w UE sam nie pokazuje przeceny: post o tym mówi. Promocja, która trwa w chwili dodania adresu, liczy się jako widziana (`FirstRunSend`). |
| To, co Steam pokazuje graczom: wyprzedaże, oferty weekendu, nowe gry | `https://api.steampowered.com/IMarketingMessagesService/GetActiveMarketingMessages/v1/?country=PL&anonymous_user=true&l=polish` (`l`: język obrazków) | Wiadomości z okna, które Steam otwiera przy starcie: początek wyprzedaży, oferta weekendu lub środka tygodnia, darmowy weekend, nowa gra, playtest. Niewiele, wybrane przez Valve. Każda z obrazkiem i końcem; kategoria mówi, co to jest (`Weekend deal`, `Free weekend`, `Now available`, `New game`, …). |
| Bestsellery tygodnia na Steamie | Strona sklepu: `https://store.steampowered.com/charts/topselling/PL?l=polish`, dla całego świata `https://store.steampowered.com/charts/topselling/global` (`l`: język nazw; `cc=pl`: ceny listy światowej) | Jeden post na tydzień, we wtorek: dziesięć pozycji, które zarobiły najwięcej (darmowe gry tym, co się w nich kupuje; Steam Deck też), z ceną i przeceną, z miejscem sprzed tygodnia (▲ ▼) i z nowościami (🆕). Obrazek jest najlepszej nowości. |
| Najczęściej grane gry tygodnia na Steamie | Strona sklepu: `https://store.steampowered.com/charts/mostplayed` (`?l=polish`: język nazw) | Jeden post na tydzień, we wtorek: dziesięć gier z największą liczbą graczy dziennie, najwięcej grających naraz w ostatniej dobie i miejsce sprzed tygodnia. |
| Nowe gry studia lub serii, nowe dodatki do gry, to, na co czekają gracze (Steam) | Strona sklepu. Producenta, wydawcy lub serii, taka jak link pod nazwą na stronie gry: `https://store.steampowered.com/developer/FromSoftware`, `https://store.steampowered.com/publisher/capcom`, `https://store.steampowered.com/franchise/battlefield`. Jednej gry, z `#new` na końcu, dla wszystkiego, co do niej należy (dodatki, dema, ścieżki dźwiękowe): `https://store.steampowered.com/app/1245620/ELDEN_RING/#new`. Wyszukiwarki, też z `#new`: `https://store.steampowered.com/search/?filter=popularcomingsoon#new` (trzydzieści zapowiedzianych gier, które gracze najczęściej dodają teraz do listy życzeń, czyli duże zapowiedzi), `?filter=popularwishlist#new` (trzydzieści najbardziej wyczekiwanych w ogóle), `?filter=popularnew#new` (dwadzieścia najlepiej sprzedających się spośród wydanych w ostatnich dwóch tygodniach; dolna połowa tylko do trzech dni po premierze); `&tags=1716` zostawia gry z danym tagiem sklepu, `&deck_compatibility=3` te zweryfikowane na Steam Decku (`2` = grywalne). `cc=pl`: kraj cen, `l=polish`: język tekstów. Własne pytanie: powyższy adres `Query` z `#new` | Post, gdy strona gry pojawia się w sklepie (`Coming soon`), gdy gra dostaje dzień premiery albo inny niż dotąd (`Release date`, `New release date`) i gdy wychodzi (`Out now`, `Early Access`, `Out of Early Access`), z obrazkiem, studiem, dniem, ceną i tym, jak działa na Steam Decku. To pierwsza kategoria; to, co nie jest grą, ma jeszcze jedną (`DLC`, `Demo`, `Soundtrack`, `Hardware`, …), więc `Filters` może pominąć dodatki dużego wydawcy. To, co wyszło ponad 60 dni temu, nie jest nowe. Bez klucza i konta, 1–10 KB na sprawdzenie; sama strona studia jest czytana raz dziennie. |
| Lista życzeń konta Steam: przeceny, daty premier, premiery | Sama strona: `https://store.steampowered.com/wishlist/profiles/<17 cyfr>/` albo `https://store.steampowered.com/wishlist/id/<nazwa>/`, z `?cc=pl` (kraj cen) i `&l=polish` (język tekstów). Lista, którą widzą tylko znajomi, a tak Steam ustawia domyślnie: adres, który robi jej przycisk „Udostępnij” (z `?st=…`), albo „Game details” (szczegóły gier) ustawione na publiczne w [ustawieniach prywatności profilu](https://steamcommunity.com/my/edit/settings). Liczą się też filtry strony (`&platform=linux`, `&deck_filters=verified,playable`, `&type_filters=games`, `&tagids=…`), oprócz najwyższej ceny. `#sales` na końcu: tylko przeceny, `#sales=50`: od 50 % w górę; `#new`: tylko daty i premiery | Post, gdy gra z listy tanieje (jak w wierszu o przecenach), jest za darmo na zawsze albo na weekend, dostaje dzień premiery albo inny niż dotąd i gdy wychodzi. Bez posta o tym, co właściciel wie: o grze dodanej, gdy przecena już trwała, albo po premierze. Gdy zaczyna się duża wyprzedaż, tanieje wiele gier naraz: `DigestFrom` kanału robi z nich jedną wiadomość. Bez klucza i konta; dwa zapytania na sprawdzenie, 40 KB dla 44 gier. Część po `st=` otwiera listę i w logach jest ukryta. |
| Wersja gry Valve | `https://api.steampowered.com/IGCVersion_1422450/GetClientVersion/v1/` (Deadlock; także `570` Dota 2, `440` TF2) albo wersja, której potrzebują jej serwery: `https://api.steampowered.com/ISteamApps/UpToDateCheck/v1/?appid=730&version=1` (CS2 jako `1.42.0.2`; także `440`, `550` L4D2 i wiele innych) | Post, gdy zmienia się numer: aktualizacja wyszła i serwery jej chcą. Także dla Deadlocka, którego buildy Steam ukrywa, bez tokena i bez konta. |
| Nowe osiągnięcia gry na Steamie | Strona z nimi: `https://steamcommunity.com/stats/1245620/achievements`, z numerem gry (`?l=polish`: język nazw) | Jeden post, gdy gra dostaje nowe, z ich nazwami i tym, za co są (ukryte po kliknięciu): przychodzą z aktualizacją albo dodatkiem, czasem na kilka dni przed zapowiedzią. Pierwsze sprawdzenie zapamiętuje, co gra ma. Bez klucza i konta; 3 do 25 KB na sprawdzenie. |
| Czy usługa działa: awarie i prace serwisowe | Każda strona statusu zrobiona w Statuspage, przez jej udokumentowane API: `https://status.epicgames.com/api/v2/summary.json` (Fortnite, Rocket League, sklep), a także `discordstatus.com`, `www.githubstatus.com`, `www.cloudflarestatus.com`, `status.openai.com`, `status.claude.com`, `status.twitch.com`, `status.geforcenow.com`, `www.faceitstatus.com`, `status.playfab.com`, … Riot: `https://status.riotgames.com/lol?region=eun1` (także `valorant?region=eu`, `tft`, `lor`, `wildrift`, `2xko`; `&locale=pl_PL` to własny język). PlayStation: `https://status.playstation.com/data/statuses/region/SCEE.json#PL` (Europa; `SCEA` to Ameryki, `SCEJA` Azja; po `#` kraj). Xbox: `https://support.xbox.com/pl-PL/xbox-live-status`. Nintendo: `https://www.nintendo.co.jp/netinfo/en_US/status.json` | Post, gdy coś się zepsuje (`🔴 Discord: Message delays`, z tym, co mówi producent, i których części to dotyczy), gdy są zaplanowane prace (`🔧`, z godzinami) i gdy jest po wszystkim (`🟢 … – naprawione`, z tym, ile to trwało). To, co psuje się naraz, jest jednym postem, tak samo to, co znowu działa. Pierwsze sprawdzenie tylko zapisuje stan. `#incidents` na końcu pomija prace serwisowe (Cloudflare ma jakieś codziennie; dla PlayStation `#PL,incidents`). Riot, PlayStation i Xbox w języku postów, o ile go mają. `Filters` na `categories` zostawia jedną część (`Fortnite`). Te strony zmieniają się bez zapowiedzi: daj im własny kanał z `"TimeChecker": 5` |
| To, co śledzi inny kanał albo wszystkie pozostałe | `xfeeder://channel/Wiadomości` (nazwa kanału albo jego `Label`), `xfeeder://channels` | Feedy tamtego kanału, bez wypisywania ich drugi raz; gdy dostanie nowy, ten kanał też go ma. Z `Filters` to powiadomienie o słowie: `"RSS": ["xfeeder://channels"], "Filters": { "Include": ["steam deck"], "ShowMatch": true }` wysyła wszystko, co je wymienia, w dowolnym feedzie, i pokazuje gdzie. Z `DigestAt` to lista z całego dnia. Nikt nie jest pytany drugi raz (`ShareFeeds`): kanał bierze to, co przeczytał tamten, gdy tylko jest tam coś nowego. Historię ma własną, więc pierwsze sprawdzenie nic nie wysyła (`FirstRunSend`). Wyłączony kanał może trzymać listę dla innych. |
| Co jest nie tak z XFeederem i jego feedami | `xfeeder://problems` w `RSS` kanału, najlepiej osobnego. Po jednym poście o każdej z tych rzeczy: feed nie odpowiada od doby, z powodem (`xfeeder://problems?hours=6`: po sześciu godzinach), i drugi post, gdy znów odpowiada; adres, który nie prowadzi do żadnego feedu; feed, który odpowiada, ale od 45 dni nie ma w nim nic nowego, a dawniej wpisy były co najmniej osiem razy częściej (strony przenoszą się i zostawiają stary feed); kanał, którego webhook, wątek albo czat zniknął; `config.json`, którego nie da się odczytać, i to, co w nim nic nie robi; feed, na którym zatrzymał się sam XFeeder. To worker wie i tak: nikogo o nic nie pyta, więc `"TimeChecker": 5` nic nie kosztuje. Kategorie do `Filters`: `Feed`, `Quiet`, `Destination`, `Configuration`, `Stop` oraz `Problem` albo `Over`; wiele naraz to jedna wiadomość z `"DigestFrom": 4`. Pierwsze sprawdzenie nie mówi o tym, co było nie tak wcześniej: to pokazuje dashboard. |
| Burze magnetyczne, podczas których zorzę widać daleko od bieguna | `https://services.swpc.noaa.gov/products/alerts.json#kp=6` | Alerty amerykańskiego centrum pogody kosmicznej (NOAA) jako posty, z których wiadomo, co robić: burza możliwa danego dnia, burza, która nadchodzi, i taka, która się zaczęła, z siłą (Kp od 5 do 9, klasa od G1 do G5), czasem i tym, gdzie w Polsce jest szansa na zorzę (w postach po angielsku: jak daleko na południe). Z pozostałych komunikatów listy (80 w miesiącu: szumy radiowe, elektrony, przedłużone ostrzeżenia) nic nie wychodzi. `#kp=6` = dopiero od tej siły: cztery posty w grudniu 2026. |
| Ostrzeżenia przed pogodą, wodą i innymi zagrożeniami | Polska, pogoda (IMGW): `https://danepubliczne.imgw.pl/api/data/warningsmeteo#krakowski`; rzeki: `https://danepubliczne.imgw.pl/api/data/warningshydro#malopolskie`. Polska, wszystkie rodzaje w województwie (RSO: pogoda, drogi, woda pitna, powietrze, policja, atak z powietrza): `https://komunikaty.tvp.pl/komunikaty/malopolskie/wszystkie` albo jeden rodzaj (`meteorologiczne`, `hydrologiczne`, `informacje-drogowe`, `ogolne`, `atak-z-powietrza`). Europa, według kraju (MeteoAlarm): `https://feeds.meteoalarm.org/api/v1/warnings/feeds-czechia#Praha` | Post na każde ostrzeżenie: stopień jako światło (🟡 1, 🟠 2, 🔴 3), co ma nadejść, od kiedy do kiedy w czasie czytającego i gdzie. Po `#`, po przecinkach: powiaty i województwa z nazwy albo numeru (`krakowski`, `1206`, `malopolskie`); `level=2` = tylko od tego stopnia; dla MeteoAlarm nazwa albo `EMMA_ID` regionu i `lang=de` jako język (inaczej język postów, angielski albo język kraju). `--check-config` wskazuje region, którego nie ma. Listy IMGW mają 2–10 KB; te z MeteoAlarm są duże (Polska 0,9 MB, Niemcy 4,6 MB) i nigdy nie odpowiadają „bez zmian”, więc daj im `"TimeChecker": 30` albo więcej. Niektóre urzędy ostrzegają każdy powiat osobno, 48 postów o gołoledzi na Słowacji: `"DigestFrom": 5` robi z nich jedną wiadomość, z jedną linią na wszystkie miejsca ostrzeżenia. Danych IMGW wolno używać prywatnie za darmo, gdy podane jest źródło, co post robi. To nie zastępuje oficjalnych alarmów w telefonie (Alert RCB): wyłączona maszyna przed niczym nie ostrzeże |
| Gry na Linuksie i Steam Decku; słowa na Hacker News; starty rakiet; kursy NBP; powietrze na stacji | `https://www.protondb.com/app/1245620`, `https://areweanticheatyet.com/`, `https://hn.algolia.com/?query=rust`, `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10`, `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json`, `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729` | API, które XFeeder zna; ocena, stan albo godzina są śledzone: post przychodzi, gdy się zmienią, i mówi, co było przedtem. Co robi każde z nich i jak śledzić dowolne inne API: [json-lists.pl.md](json-lists.pl.md) |
| Darmowe gry z innych sklepów | `https://www.gamerpower.com/api/giveaways?type=game` ([GamerPower](https://www.gamerpower.com/api-read)): itch.io, rozdawnictwa GOG, klucze Steam, Ubisoft, EA, Prime Gaming i inne. Kategorie to `Free now`, platformy (`Itch.io`, `Epic Games Store`, `DRM-Free`, …) i `DLC` dla dodatków. Lista zawiera też darmowe gry Epica, Steama i GOG; kanał, który czyta także sam sklep, wysyła je raz, z tego źródła, które ma je pierwsze ([`Settings.OncePerChannel`](#4-settings-ustawienia-ogólne)). Tylko te ze sklepu: `"Filters": { "Exclude": ["/^Epic Games Store$/"], "Fields": ["categories"] }`. GamerPower jest darmowy pod warunkiem linku do GamerPower.com: przycisk i linia ze stroną w poście prowadzą do strony rozdawnictwa na GamerPower. Najwyżej 10 zapytań na sekundę. |
| Patch notes Riot (League of Legends, TFT, Valorant) | `https://www.leagueoflegends.com/en-us/news/tags/patch-notes/` (także `teamfighttactics.leagueoflegends.com` i `playvalorant.com`, dowolna strona `/news`): Riot nie ma RSS, więc XFeeder czyta karty ze strony (tytuł, data, obrazek, zajawka), 30 najnowszych. Kategorie to kategoria i tagi karty (`Game Updates`, `Patch Notes`); karta, która jest filmem z YouTube (TFT wstawia je między patch notes), dostaje też `Video`, więc `"Filters": { "Exclude": ["/^Video$/"], "Fields": ["categories"] }` zostawia same artykuły. |
| Wiadomości Legends of Runeterra | `https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10` (`locale`: `pl-pl`, `de-de`, …) | Lista artykułów, którą wczytuje strona newsów (sama strona nie ma danych w HTML). Artykuł linkuje do swojej strony; taki, który tylko wskazuje gdzie indziej (post na YouTube), linkuje tam, bo strona serwisu i tak tam przekierowuje. Kategorie to kategoria i tagi (`Game Updates`, `Patch Notes`); film z YouTube dostaje też `Video`. `"Filters": { "Include": ["/^Patch Notes$/"], "Fields": ["categories"] }` zostawia same patch notes. |
| Wiadomości Blizzarda (World of Warcraft, Diablo II: Resurrected, Diablo III, Diablo IV, Diablo Immortal, StarCraft II, Heroes of the Storm, wiadomości Overwatch) | `https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=<id>`, jedna gra na URL: WoW `blt2caca37e42f19839`, Diablo IV `blt795c314400d7ded9`, Diablo III `blt2031aef34200656d`, Diablo II: Resurrected `blt54fbd3787a705054`, Diablo Immortal `blt525c436e4a1b0a97`, StarCraft II `bltede2389c0a8885aa`, Heroes of the Storm `blt2e50e1521bb84dc6`, Overwatch `blt376fb94931906b6f` | Własne API wiadomości Blizzarda (nie ma RSS). 24 najnowsze artykuły; artykuł rozpoznaje się po identyfikatorze, więc edycja nie jest wysyłana ponownie. Artykuły innej gry niż ta z URL są pomijane (feed Diablo III miesza Diablo IV). Kategorie to gra i kategoria Blizzarda; same patch notes: `"Filters": { "Include": ["/patch notes/i"], "Fields": ["title"] }`. Data to ostatnia aktualizacja (API nie ma innej). |
| Notki aktualizacji Overwatch | `https://overwatch.blizzard.com/en-us/news/patch-notes/` (miesiąc: `…/patch-notes/live/2026/12/`) | API wiadomości Blizzarda nie ma notek aktualizacji; ta strona je ma, jeden blok na łatkę. Jeden wpis na łatkę: tytuł (`Overwatch Retail Patch Notes – December 17, 2026`), dzień, notki, link do kotwicy łatki i kategorie `Patch notes` oraz `Retail`, `Experimental` albo `Technical test`. Blizzard poprawia łatkę na miejscu po publikacji: poprawka nie jest wysyłana ponownie. |
| Wiadomości HoYoverse (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero) | Genshin: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us` (kanały `396` informacje, `397` aktualizacje, `398` wydarzenia); Star Rail: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=5&sLangKey=en-us&isPreview=0&iChanId=250` (`249` wiadomości, `250` ogłoszenia, `251` wydarzenia); Zenless Zone Zero: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296` (`295` wiadomości, `296` ogłoszenia, `297` wydarzenia) | API, z którego czytają strony wiadomości gier (nie mają RSS). Najnowsze wpisy, posortowane po dacie (API daje przypięte wpisy na początku); link prowadzi do wpisu na oficjalnej stronie, obrazek to baner, kategorie to kanał (`Updates`, `Notices`, …) i tagi wpisu. Godziny API są w UTC+8 i są przeliczane. `iPageSize` lepiej trzymać małe: jedna notka aktualizacji ma około 50 KB. Same notki aktualizacji: `"Filters": { "Include": ["/Update Details/"], "Fields": ["title"] }` (Zenless Zone Zero nazywa je `Update Announcement`). |
| Wiadomości Wuthering Waves (Kuro Games) | `https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json` (`en` może być innym folderem językowym strony, np. `ja`) | Lista artykułów, z której korzysta oficjalna strona (bez RSS): całe archiwum, z którego czytanych jest 30 najnowszych artykułów według daty (przypięte FAQ są na początku listy). Lista ma tylko tytuły, więc wpis to tytuł i link do artykułu na oficjalnej stronie, a z `FullText` także jego tekst i pierwszy obrazek; kategorie `Patch notes`, `Maintenance` albo `News` z tytułu. Godziny są w UTC+8 i są przeliczane. Same notki aktualizacji: `"Filters": { "Include": ["Patch notes"], "Fields": ["categories"] }`. Pełne teksty ma steamowy feed gry (aplikacja 3513350). |
| Rockstar Newswire (Grand Theft Auto VI, GTA Online, Red Dead Online, …) | GTA Online: `https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D`; inna gra: to samo z `tagId%3A666` (Grand Theft Auto VI), `736` (Red Dead Online), `591` (Grand Theft Auto V) albo `40` (Red Dead Redemption); wszystkie wpisy: bez `%2CtagId%3A702`; po polsku: `pl_pl` zamiast `en_us` (są też `de_de`, `fr_fr`, `it_it`, `es_es`, `es_mx`, `pt_br`, `ru_ru`, `ja_jp`, `ko_kr`, `zh_tw`) | API GraphQL, z którego czyta Newswire (strona w JavaScripcie bez RSS); odpowiada też na GET z zapytaniem w adresie. Skopiuj adres bez zmian: zapytanie prosi dokładnie o pola, które czyta XFeeder, a nieznane pole robi z całej odpowiedzi błąd. `limit` to liczba czytanych wpisów. Wpis to tytuł, link do artykułu oraz tagi gry i tematu jako kategorie (gra także jako autor); lista nie ma tekstu ani obrazków. Posortowane po dacie (lista daje przypięty wpis na początku); godziny API są w UTC. |
| Wiadomości Fortnite, Rocket League i Fall Guys (Epic) | Fortnite: `https://www.fortnite.com/news.data?lang=en-US` (po polsku `?lang=pl`; jeden tag: `https://www.fortnite.com/news/tag/battle-royale.data?lang=en-US`, tagi jak na stronie wiadomości: `battle-royale`, `fortnite-festival`, `lego-fortnite`, `reload`, `save-the-world`, …); Rocket League: `https://www.rocketleague.com/news.data?lang=en`; Fall Guys: `https://www.fallguys.com/news?lang=en-US` (po polsku `?lang=pl`) | Bliźniacza strona danych strony wiadomości (`.data` po ścieżce), z której czytają same strony; RSS nie ma. Odpowiedź jest w kodowaniu turbo-stream React Routera, z którego czytana jest tylko trasa wiadomości. Wpis to tytuł, link do artykułu, dzień (bez godziny, 00:00 UTC) i obrazek karty; Fortnite dodaje swoje tagi jako kategorie, Rocket League ich nie ma (same notki: `"Filters": { "Include": ["/Patch Notes/"], "Fields": ["title"] }`). Lista ma 12 wpisów i wyróżnione, posortowane po dacie. Rocket League odpowiada HTTP 403 klientom, które nie są przeglądarką (sprawdzone 19.12.2026): potrzebuje przeglądarki Scrapling (sekcja 9). Strona Fall Guys jest zbudowana inaczej: sama strona wiadomości ma 20 najnowszych wpisów (dane Next.js), z datą i godziną, obrazkiem karty i autorem („Team Fall Guys”). |
| Wiadomości gier EA (Apex Legends, EA SPORTS FC, …) | Aktualizacje Apex Legends: `https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates`; EA SPORTS FC 27: `https://www.ea.com/games/ea-sports-fc/fc-27/news`; dowolna gra: `https://www.ea.com/games/<seria>/<gra>/news` (`?type=`: `news-article`, `game-updates`, `patch-notes`, `guides`, te, które gra ma) | EA nie ma RSS; strona wiadomości ma wyróżniony artykuł i 13 najnowszych (dane Next.js). Wpis to tytuł, streszczenie, obrazek, data z godziną, typ jako kategoria i studio gry jako autor. |
| Wiadomości gier Ubisoftu (Rainbow Six Siege, The Division 2, …) | Rainbow Six Siege: `https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates`; inna gra: jej strona `…/game/<seria>/<gra>/news-updates`, np. `https://www.ubisoft.com/en-us/game/the-division/the-division-2/news-updates` | Ubisoft nie ma RSS; strona wiadomości trzyma swój stan (`window.__PRELOADED_STATE__`) z wyróżnionym artykułem i sześcioma najnowszymi. Wpis to tytuł, streszczenie, obrazek, data z godziną i kategorie serwisu (`game-updates`, `community`, …). |
| Tablice gier NC (AION 2) | Ogłoszenia AION 2: `https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0`; notki aktualizacji: to samo z `update_en`; inne języki: `_de`, `_fr`, `_es`, `_pt` | Strona AION 2 to aplikacja JavaScript; jej tablice czytają tę listę. Post to tytuł, skrót (lista ucina go po 200 znakach; z `FullText` całe notki), miniatura, czas i link do artykułu na stronie. Kategorie: znacznik na początku tytułu (`Notice`, `Event`) i tablica (`Announcements`, `Updates`). |
| Path of Exile 2: notki aktualizacji, wiadomości | Strony jego forum: `https://pathofexile2.com/community/patch-notes`, `https://pathofexile2.com/community/announcement` (wiadomości) | Od pełnego wydania notki aktualizacji są na własnej stronie gry, już nie na forum www.pathofexile.com. Strona to program bez feedu; czyta listę, którą XFeeder czyta według tagu z adresu. Post to tytuł, cały tekst, czas, autor, a w wiadomościach także obrazek; godzina wydarzenia w tekście jest w UTC. Pozostałe tagi (`discussion`, `feedback`, `support`, `gameplay`, …) i `https://pathofexile2.com/community` to wpisy graczy, po kilkadziesiąt na godzinę. |
| Notki aktualizacji Minecrafta (Java, Bedrock) | `https://launchercontent.mojang.com/v2/javaPatchNotes.json`, `https://launchercontent.mojang.com/v2/bedrockPatchNotes.json` | Pliki, które czyta launcher. Post to tytuł, krótki tekst (lista ucina go po 255 znakach; z `FullText` cała lista zmian) i obrazek; nie ma strony, do której można by linkować. Kategorie: `release` albo `snapshot` (Java), `retail` albo `beta` (Bedrock) i wersja. Same wydania: `"Filters": { "Include": ["/^(release\|retail)$/"], "Fields": ["categories"] }`. |
| Bluesky (konto, własny feed albo lista) | Konto bez odpowiedzi: `https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=bsky.app&filter=posts_no_replies` (`actor` = handle albo `did:plc:…`; `filter`: `posts_no_replies`, `posts_with_media`, `posts_and_author_threads`, `posts_with_replies`; `limit` do 100); własny feed: `…/app.bsky.feed.getFeed?feed=at://did:plc:…/app.bsky.feed.generator/…`; lista: `…/app.bsky.feed.getListFeed?list=at://did:plc:…/app.bsky.graph.list/…` | Publiczne API Bluesky, bez logowania. Post nie ma tytułu, więc tytułem jest jego pierwsza linia, a resztą tekst, z linkami wypisanymi w całości; pierwszy obrazek (albo obrazek wideo lub karty linku) to obrazek wpisu, pozostałe obrazki posta (razem do czterech) dołączają do niego w jednej galerii na Discordzie (`images`, także przez `ImageProxy`), a karta linku albo cytowany post idą pod tekstem. Repost to osobny wpis, z czasem repostu i „🔁 kto udostępnił” w linii autora. Kategorie `Repost`, `Reply`, `Quote`, `Pinned`, `Video`, `Sensitive` (etykieta moderacji: bez obrazka), dla `Filters`. Konta, które prosiły, żeby nie pokazywać ich osobom niezalogowanym (`!no-unauthenticated`), są pomijane, a ich słowa nie trafiają do cytatów. `https://bsky.app/profile/…` (strona profilu i jej `/rss`) działa jak dotąd. |
| Publiczny kanał na Telegramie | `https://t.me/durov` albo `https://t.me/s/durov`; tylko posty z podanymi słowami lub hashtagiem: `https://t.me/s/durov?q=%23tag` | Czytany ze strony, którą Telegram pokazuje przeglądarce, bez konta i bota: około 20 najnowszych postów. Pierwsza linia jest tytułem; obrazki, miniatura filmu, karty linków, pliki i ankiety przechodzą razem z postem, tekst pod spoilerem zostaje ukryty (`▮▮▮`). `Filters` może używać kategorii `Forwarded`, `Reply`, `Video`, `File`, `Poll` i `Telegram only` (strona nie pokazuje, co jest w poście). Grupy, kanały prywatne i kanały bez podglądu nie mają takiej strony; log o tym mówi. |
| Sterowniki NVIDIA (GeForce Game Ready, Studio, Linux x64) | Game Ready: `https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=120&pfid=929&osID=57&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=3`; Studio: to samo z `upCRD=1` zamiast `isWHQL=1`; Linux: `psid=120&pfid=985&osID=12&languageCode=1033&isWHQL=0&sort1=1&numberOfResults=3` | Usługa, z której czytają strony sterowników NVIDIA (RSS sterowników nie ma). `psid`/`pfid` wybierają kartę (`120`/`929` = RTX 3080); każdy obecny GeForce dostaje ten sam sterownik, więc wystarczy jeden model. Tytuł to sterownik i jego wersja (Linux: pełna, `595.112.13`), wpis ma informacje o wydaniu i link do pobrania. Kategorie: `Game Ready`, `Studio` albo `Linux`, gałąź (`R620`) oraz `WHQL`, `Beta`, `Recommended`, `New Feature Branch`. Data to dzień wydania bez godziny (00:00 UTC), więc `MaxAgeHours` poniżej 48 może pominąć sterownik. Gdy nic nie pasuje, usługa to zgłasza i feed jest pusty, a nie błędny. |
| Sterowniki AMD (Radeon Adrenalin, Radeon Software for Linux, chipset) | Strona sterowników produktu, np. `https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070-xt.html` albo `https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/x870e.html` (także strony `previous-drivers.html`) | AMD nie ma API ani RSS sterowników, więc XFeeder czyta pakiety wypisane na stronie: jeden wpis na pakiet i wersję, z systemami, przy których jest wypisany, jako kategoriami (`Windows 11`, `Windows 10`, `Ubuntu`, dystrybucja Linuksa) oraz `WHQL`, `Recommended` albo `Optional` z numeru wydania. Wydanie dla Linuksa wypisane osobno dla każdej dystrybucji to jeden wpis. Tytuł ma wersję, link prowadzi do informacji o wydaniu (do samej strony, gdy pakiet ich nie ma), wpis ma numer wydania, rozmiar i notkę AMD. Narzędzie "Auto-Detect and Install" nie ma numeru wydania i jest pomijane. Data to dzień wydania bez godziny (00:00 UTC). AMD czasem podaje stronę bez listy sterowników; takie sprawdzenie nie ma danych, a następne ją odczyta. |
| Wydania edytora Unity | `https://services.api.unity.com/unity/editor/release/v1/releases?limit=5&order=RELEASE_DATE_DESC&stream=LTS` (`stream`: `LTS`, `SUPPORTED`, `BETA`, `ALPHA`, `TECH`) | API wydań Unity (strona archiwum wymaga JavaScriptu). Jeden wpis na wersję (`Unity 6000.7.1f1`) z linkiem do strony wydania, ze strumieniem jako kategorią i `Recommended`, gdy Unity tak je oznacza; wpis ma link do informacji o wydaniu. Jedno wydanie to około 130 KB (lista plików do pobrania), więc `limit` lepiej trzymać mały. |
| Changelog osu! | `https://osu.ppy.sh/home/changelog?stream=lazer` (`stream`: `lazer`, `stable40`, `beta40`, `cuttingedge`, `web`; bez niego wszystkie) | Changelog nie ma feedu. Strona niesie swoje wydania jako JSON i to XFeeder czyta (z `Accept: application/json` w `RequestHeaders` odpowiedzią jest sam ten JSON, czytany tak samo). Jeden wpis na wydanie (`Lazer 2026.1213.0`) z linkiem do strony wydania, ze zmianami według kategorii (ważne pogrubione, najwyżej 40) i kategoriami `Lazer` (strumień) oraz `Major`, gdy jakaś zmiana jest ważna. Wiadomości mają własny Atom: `https://osu.ppy.sh/home/news?format=atom`. |
| Changelogi API AI (OpenAI API, Gemini API, xAI API) | `https://developers.openai.com/api/docs/changelog.md`, `https://aistudio.google.com/docs/changelog.md`, `https://docs.x.ai/developers/release-notes.md` | Te dokumentacje podają changelogi jako Markdown (`.md`) i to XFeeder czyta: feedu nie ma. Jeden wpis na pozycję, 30 najnowszych: OpenAI na pozycję dnia w changelogu (karty bez daty z „What's new” nad nim mówią to samo innymi słowami i są pomijane), z tytułem z pierwszego zdania i kategoriami z rodzaju (`Feature`, `Update`, …), API i modeli; Gemini na punkt sekcji daty, z tytułem z pogrubionego początku i linkiem do kotwicy daty; xAI na tytuł `###`, bez daty (plik jej nie ma, więc wpis dostaje chwilę pierwszego zobaczenia). Pozycje nie mają identyfikatorów, więc identyfikator powstaje z daty i pierwszych słów (OpenAI), id sekcji i tytułu (Gemini) albo tytułu (xAI): przeredagowanie tych słów wyśle pozycję ponownie. |
| Informacje o wydaniach OpenAI (ChatGPT, modele) | `https://help.openai.com/en/articles/6825453-chatgpt-release-notes`, `https://help.openai.com/en/articles/9624314-model-release-notes` | Każde to jeden długi artykuł centrum pomocy, bez feedu. Każda notka (`<h2>` pod `<h1>` z dniem) to wpis z datą tego dnia, tytułem z nagłówka (dzień bez nagłówka: z pierwszego zdania) i linkiem do artykułu; czytanych jest 30 najnowszych. Identyfikator powstaje z dnia i tytułu, więc notka po zmianie nazwy zostanie wysłana ponownie. Informacje o wydaniach Claude przeniosły się z centrum pomocy na `https://claude.com/changelog`, który ma RSS: `https://claude.com/changelog/rss.xml`. |
| Mapa strony (sitemap), np. wiadomości xAI | `https://x.ai/sitemap.xml` (dowolna mapa `<urlset>`; nie indeks map) | Dla strony bez feedu, która ma mapę strony: jeden wpis na stronę z linkiem do niej, datą z `lastmod` i tytułem z mapy Google News albo takim, jak strona sama się nazywa, co kosztuje jedno zapytanie na nowy wpis (`TidyPosts: false` = nazwa strony z adresu, `grok-4-7` → `Grok 4 7`); 50 najnowszych według daty. Z `FullText` i `OgImage` post ma też tekst i obrazek strony. Filtr na `link` wybiera dział: `"Filters": { "Include": ["/\\/news\\/./"], "Fields": ["link"] }` zostawia wiadomości xAI. Strona ze zmienionym `lastmod` to ten sam wpis (jej link jest identyfikatorem). |
| Listy Xbox Game Pass (PC) | `https://catalog.gamepass.com/sigls/v2?id=<lista>&language=en-us&market=PL` z identyfikatorem listy: `3fdd7f57-7092-4b65-bd40-5a9dac1b2b84` (Recently added), `4165f752-d702-49c8-886b-fb57936f6bae` (Coming to Game Pass), `cc7fc951-d00f-410e-9e02-5e4628e04163` (Leaving soon), `1d33fbb9-b895-4732-a8ca-a55c8b99fa2c` (EA Play Games); `market` to region sklepu | Lista ma tylko identyfikatory produktów, więc XFeeder sprawdza ich nazwy, obrazki, o czym jest gra i kto ją zrobił w katalogu Microsoftu, w języku z adresu (`language=pl-pl`; bez `language` w języku postów, `Settings.Language`), raz na produkt (zapisane w `gamepass.json` obok cache; produkt bez nazwy w katalogu jest pomijany i sprawdzany ponownie po dobie). Jeden wpis na produkt z linkiem do strony sklepu xbox.com, z listą i `Game Pass` jako kategoriami oraz `Add-on` dla DLC (listy zawierają też dodatki). Data to chwila, w której XFeeder pierwszy raz zobaczył produkt na tej liście (listy nie mają dat), a tożsamość to lista i produkt: gra dodana, a potem usuwana to dwa posty. Identyfikatory list to te, których używają strony Microsoftu, a nie opisane API: gdy zmieni się tytuł listy, log to zgłosi. Listy zmieniają się kilka razy w tygodniu, więc `"TimeChecker": 360` wystarczy. |
| Strona serwisu | `https://example.com/` albo `https://example.com/blog`: XFeeder czyta feed, który wskazuje strona (`<link rel="alternate">`). Strona kategorii, tagu, autora albo działu forum wskazuje najpierw feed całego serwisu; tam czytany jest feed samego działu. Strona z wydarzeniami prowadzi do swojego [kalendarza](calendars.pl.md), a nie do bloga serwisu, chyba że wcześniej prowadziła do feedu. Gdy strona żadnego nie wskazuje i nie ma na niej wpisów, szuka go: linków, które wyglądają na adres feedu, bloga serwisu, typowych adresów (`/feed/`, `/rss.xml`, …), najwyżej 14 zapytań, a gdy nic nie ma, najwyżej raz w tygodniu. Feed jest zapamiętany i czytany bez strony, o którą XFeeder pyta znowu raz na dobę (`Settings.FindFeeds`). `xfeeder preview <adres>` mówi, który to feed; jego adres w konfiguracji daje pewność i oszczędza szukanie. Z 252 stron głównych 237 prowadzi do feedu. |
| Aktualności, blog, opisy zmian bez feedu | Sama strona: `https://www.anthropic.com/news`, `https://arcraiders.com/news`, `https://supercell.com/en/news/` | Gdy strona nie podaje feedu i żaden się nie znalazł, XFeeder czyta listę linków, z której taka strona się składa, znalezioną po jej budowie: tytuł, dzień, obrazek i pierwsze zdania każdego, bez selektorów. `#links` za adresem czyta je także wtedy, gdy strona podaje feed (dział serwisu, którego feed ma wszystko). To, co raz było na stronie, jest starsze niż tydzień albo pojawia się na końcu długiej strony, nie jest nowością. Sprawdzone strony i co zrobić z taką, którą rysuje skrypt: [pages.pl.md](pages.pl.md). |
| Cena produktu, lista ogłoszeń, mieszkań, towarów albo wydarzeń | Sama strona: `https://www.skapiec.pl/site/cat/1/comp/932562482`, `https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc#max=1500` | Dla strony bez feedu, która mówi wyszukiwarkom, co pokazuje (schema.org). Produkt: post, gdy cena się zmieni, gdy rzecz się wyprzeda albo znów jest, z poprzednią ceną i najniższą od pierwszego sprawdzenia. Lista: post o każdej nowej rzeczy, z ceną, miejscem i zdjęciem. Po `#`, oddzielone przecinkami: `max=1500` i `min=200` (tylko w takiej cenie), `prices` (jeszcze raz, gdy zmieni się cena rzeczy z listy), `list` (lista ze strony o jednej rzeczy); z którymś z tych słów czytana jest tak także strona, która podaje feed. Wypróbowane adresy sklepów i serwisów oraz kategorie do filtrowania: [prices.pl.md](prices.pl.md). |
| Strona pakietu, gry albo tagu | `https://pypi.org/project/ruff/`, `https://crates.io/crates/tokio`, `https://store.steampowered.com/app/730/`: feed wynika z samego adresu, więc XFeeder czyta feed, a o stronę w ogóle nie pyta. Pakiety (PyPI, crates.io, RubyGems, NuGet, Packagist), Steam (strona gry w sklepie albo jej wiadomości, grupa Społeczności), GitHub (`/releases`, `/tags`, `/commits/<gałąź>`), GitLab na dowolnej stronie (`/-/releases`, `/-/tags`, `/-/commits/<gałąź>`, `/-/issues`; gitlab.com, GNOME, KDE, Debian), Stack Overflow i inne serwisy Stack Exchange (tag, pytanie), tag na dev.to, lista na arXiv, grupa na Pepper.pl i jego siostrzanych serwisach, projekt na Kickstarterze, wiadomości Filmwebu, Royal Road, Webtoons, Letterboxd i MyAnimeList. Strona podcastu w Apple Podcasts i muzyka na SoundCloud ma adres feedu w swoich danych. `Settings.FindFeeds: false` = jak dotąd. |
| Nowe wersje z rejestrów bez feedu | Ich strony: `https://flathub.org/apps/com.discordapp.Discord`, `https://aur.archlinux.org/packages/yay`, `https://archlinux.org/packages/extra/x86_64/mesa/`, `https://www.npmjs.com/package/vite` (to, co daje `npm install`, bez `beta` i `canary`), `https://addons.mozilla.org/firefox/addon/ublock-origin/`, `https://apps.apple.com/pl/app/discord/id985746746`, `https://open-vsx.org/extension/rust-lang/rust-analyzer`, `https://modrinth.com/mod/sodium`, `https://endoflife.date/linux` (najnowsza wersja każdej wciąż wspieranej linii, dla około 400 produktów), a także `https://huggingface.co/Qwen`: nowe modele danego konta. Za każdym razem to jedno małe zapytanie do API samego rejestru; jego adres też działa i tam kilka pakietów mieści się w jednym: `https://aur.archlinux.org/rpc/v5/info?arg[]=yay&arg[]=paru`, `https://itunes.apple.com/lookup?id=1,2&country=pl`, `https://huggingface.co/api/datasets?author=…`. Post to nazwa i wersja („mesa 1:26.3.3-1”) oraz co nowego, jeśli rejestr to podaje. Kategorie do filtrowania: `Rebuild` (Arch i AUR: ta sama wersja zbudowana jeszcze raz), `Pre-release`, loader i wersja gry dla modów (`fabric`, `26.4`), `LTS`, a dla modeli zrobionych z innego `quantized` albo `finetune`. |
| Aplikacje na Androida: nowe wersje, także bety i alphy | Strona aplikacji w Google Play: `https://play.google.com/store/apps/details?id=com.discord`. Alpha, beta i stabilna Discorda: `https://tracker.vendetta.rocks/tracker/index`. Chrome, kilka minut po wydaniu wersji: `https://chromiumdash.appspot.com/releases?platform=Android`. Strona programu w Uptodown: `https://instagram.en.uptodown.com/android`. Aplikacja w sklepie Samsunga: `https://galaxystore.samsung.com/detail/com.samsung.android.goodlock`. To, co ludzie wrzucają na APKMirror: `https://www.apkmirror.com/feed/`. | Google Play podaje wersję, którą dostają wszyscy, dzień i co nowego (w języku postów; `&hl=en` dla innego), a przy aplikacjach z inną wersją dla każdego urządzenia (Chrome, Telegram) tylko dzień; sprawdzenie to około 200 KB. Wersje dla testerów pokazuje wyłącznie kontu zapisanemu do testów, więc betę da się tam śledzić wtedy, gdy jest osobną aplikacją: `com.chrome.beta`, `org.mozilla.firefox_beta`, `org.mozilla.fenix` (Nightly), `com.microsoft.emmx.canary`, `com.brave.browser_beta`, `com.opera.browser.beta`. Tracker Discorda prowadzą jego fani: pyta Google Play kontami ze wszystkich trzech kanałów; siedem wersji miał od 5 do 63 godzin przed APKMirror. Lista Chrome'a jest własną listą projektu, dla `Android`, `Windows`, `Mac`, `Linux`, `iOS` i `Webview`, z linkiem do zmian; `&channel=Beta` daje jeden kanał (Canary wychodzi dwa razy dziennie). Uptodown ma naraz jedną wersję aplikacji, dla niektórych (Instagram) alphę. Galaxy Store ma własne aplikacje Samsunga, wiele tylko tam, i podaje dzień wersji. Feed APKMirror to wybór dziesięciu wpisów: Discorda, WhatsAppa i Instagrama w nim nie było, a sprawdzanie co dziesięć minut gubiło 1 na 300. Kategorie do filtrowania: `Pre-release`, `Alpha`, `Beta`, kanał i system Chrome'a. |
| Aktualizacje przedmiotu z Warsztatu Steam (mod, mapa) | Jego strona: `https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077`. XFeeder czyta informacje o zmianach, które nie mają feedu: jeden post na aktualizację z tym, co napisał autor, z nazwą gry i kategorią `Workshop`. Aktualizacja często nie ma opisu; wtedy post mówi tylko, że jest. |

X (Twitter), Instagram, Facebook, Threads, TikTok, LinkedIn i Spotify nie mają feedów,
a Reddit wyłączył swoje w listopadzie 2026. Mówi o tym `--check-config`, dashboard i test feedu.
Część z nich czyta własny [RSSHub](https://docs.rsshub.app/) (`rsshub://`, `Settings.RssHub`).

Przykład pełnego kanału:

```json
"channelsNamed": {
  "cs2": {
    "Webhook": "${DISCORD_WEBHOOK_GAMES}",
    "Thread": "1424422020971499670",
    "RSS": [
      "https://store.steampowered.com/feeds/news/app/730",
      "https://steamdb.info/api/PatchnotesRSS/?appid=730"
    ],
    "TimeChecker": 15,
    "RequestSend": 3,
    "FirstRunSend": 1,
    "Filters": { "Exclude": ["sale", "/\\bdiscount\\b/"] }
  }
}
```

### 2.3 `Filters`: filtrowanie wpisów

| Parametr        | Typ              | Domyślnie | Co robi |
|-----------------|------------------|-----------|---------|
| `Include`       | lista wzorców    | –         | Wpis przechodzi, gdy pasuje do **co najmniej jednego** wzorca. Pusta lista = wszystko przechodzi. |
| `Exclude`       | lista wzorców    | –         | Wpis pasujący do któregokolwiek wzorca jest pomijany. |
| `Fields`        | lista pól        | `title`, `contentSnippet`, `categories` | Gdzie szukać. Dostępne: `title`, `contentSnippet`, `content`, `categories`, `author`, `link`, `guid`. |
| `CaseSensitive` | `true` / `false` | `false`   | Czy rozróżniać wielkość liter. |
| `MaxAgeHours`   | liczba           | –         | Pomija wpisy starsze niż tyle godzin. Wpisy bez daty nie są odrzucane. To, co czeka na zbiorczą wiadomość (`DigestAt`, `QuietHours.Collect`), ma wiek z chwili, gdy przyszło. |
| `MaxPrice`      | liczba           | –         | Pomija wpisy, które podają wyższą cenę, w swojej walucie: okazję, promocję, ogłoszenie, mieszkanie. To, co ceny nie podaje, przechodzi. |
| `MinDiscount`   | liczba, 1–100    | –         | Pomija wpisy, które podają mniejszą zniżkę, w procentach; za darmo to 100. To, co zniżki nie podaje, przechodzi. |
| `SkipExpired`   | `true` / `false` | `false`   | Pomija ofertę, która skończyła się przed swoim postem: rozdawnictwo albo promocję po terminie, okazję, której strona (`FullText`) mówi, że wygasła. Bez tego taki post ma dopisek „Zakończone”. |
| `ShowMatch`     | `true` / `false` | `false`   | Post zaczyna się od słów z tekstu wokół tego, co znalazło `Include`, wyróżnionego pogrubieniem: „🔎 Działa z laptopami, **Steam Deckiem**, ROG Ally”. Nie, gdy jest to w tytule. Dla kanału, który szuka słowa w wielu feedach (`xfeeder://channels`). |
| `Feeds`         | obiekt           | –         | Dodatkowe filtry dla niektórych feedów kanału: fragment ich adresu i to, co ma ta tabela. Wpis musi przejść te filtry i te wokół nich. |

Wzorzec to zwykły fragment tekstu albo wyrażenie regularne zapisane jako `/…/`.
W JSON-ie ukośnik wsteczny trzeba podwoić: `"/\\bv\\d+\\.\\d+/"` oznacza regex `\bv\d+\.\d+`.
Każda wartość pola jest sprawdzana osobno (tytuł, tekst, każda kategoria), więc `^` i `$`
dotyczą jednej wartości: `"/^Build$/"` pasuje do kategorii `Build`, ale nie `Branch build`.

Obiekt ma wzorzec albo listę wzorców dla każdego pola, które wymienia, i pasuje, gdy pasują
**wszystkie** jego pola: `{ "title": ["steam deck", "rog ally"], "author": "/^Valve$/" }` to tytuł
z jedną z dwóch nazw i autor Valve.

Przykłady:

```json
"Filters": { "Include": ["patch notes", "update"] }
```
Tylko wpisy, w których tytule, opisie albo kategoriach jest „patch notes” lub „update”.

```json
"Filters": { "Exclude": ["sponsorowany", "/promocj[aei]/"], "MaxAgeHours": 48 }
```
Bez wpisów sponsorowanych i promocji, tylko z ostatnich 2 dni.

```json
"Filters": { "Include": ["/\\bv\\d+\\.\\d+/"], "Fields": ["title"], "CaseSensitive": true }
```
Tylko wpisy z numerem wersji (np. `v1.2`) w tytule.

```json
"Filters": { "Exclude": [{ "categories": "okazje", "title": "/iphone|ipad/" }, "sponsorowany"] }
```
Bez sprzętu Apple wśród okazji, ale wiadomości o nim zostają; nic sponsorowanego.

```json
"Filters": { "MaxPrice": 50, "MinDiscount": 60 }
```
Tylko to, co kosztuje do 50 i jest przecenione o co najmniej 60%, o ile wpis to podaje. Pepper,
mydealz, hotukdeals i Dealabs mają w feedach samą cenę, a dopiero na stronie okazji to, o ile jest
taniej i czy wygasła: przy `FullText` ta strona jest czytana przed postem, a okazja, która wtedy
nie pasuje, nie idzie. Okazja, która stanieje, póki jest na liście feedu, idzie wtedy.

```json
"Filters": {
  "Exclude": ["sponsorowany"],
  "Feeds": { "pepper.pl": { "MaxPrice": 100 }, "reddit.com": { "Include": ["release"] } }
}
```
Nic sponsorowanego w całym kanale; z Peppera tylko to, co kosztuje do 100, z Reddita tylko to, co ma
„release”, z pozostałych feedów wszystko. `Fields` i `CaseSensitive` obowiązują też w tych filtrach,
chyba że mają własne.

`xfeeder preview --channel Okazje` czyta teraz feedy kanału `Okazje` i mówi o każdym wpisie, czy
przechodzi, a jeśli nie, to dlaczego: `no Include fits`, `left out by Exclude "sponsorowany"`,
`older than 48 h`. Nic nie jest wysyłane. Strona feedu w panelu mówi to samo o zapisanych wpisach.
Z `--saved` bierze to, co worker ma zapisane z tych feedów, zamiast je pytać, także dla kanału, który
śledzi wszystkie inne, i wypisuje najnowsze wpisy, które przechodzą, ze znalezionymi słowami: tak
można wypróbować powiadomienie, zanim zacznie działać.

### 2.4 `Ping`: wzmianki

Wspomina role, osoby, `@everyone` albo `@here` w linii nad postem na Discordzie, żeby ludzie
dostali powiadomienie. Posty na Telegramie bez zmian.

```json
"Ping": "123456789012345678"
```

Krótka forma pinguje przy każdym poście kanału: ID roli albo lista wzmianek zapisanych tak,
jak pisze je Discord, w dowolnym połączeniu:

```json
"Ping": ["<@&123456789012345678>", "<@234567890123456789>", "@everyone", "@here"]
```

Samo ID to rola. Pełna forma
ogranicza, które posty pingują:

```json
"Ping": {
  "Roles": ["123456789012345678"],
  "Users": [],
  "Everyone": false,
  "Feeds": ["/releases"],
  "Include": ["/^v?\\d+\\.\\d+/"],
  "Text": "🔔 Nowe wydanie"
}
```

| Ustawienie | Co robi |
|---|---|
| `Roles`, `Users` | ID z Discorda (prawy przycisk → *Kopiuj ID* przy włączonym trybie dewelopera). Działa też `<@&ID>` / `<@ID>`. |
| `Everyone` | `true` pinguje `@everyone`. Webhook potrzebuje uprawnienia *Wspominanie @everyone*. |
| `Here` | `true` pinguje `@here` (tylko osoby online). To samo uprawnienie co przy `Everyone`. |
| `Feeds` | Tylko wpisy z feedów, których adres zawiera jeden z tych tekstów. Pusto = wszystkie feedy. |
| `Include`, `Exclude` | Tylko wpisy pasujące do wzorca i żadne pasujące do drugiego, jak w [`Filters`](#23-filters-filtrowanie-wpisów) (działają też `Fields`, `CaseSensitive`). |
| `MinDiscount`, `MaxPrice` | Tylko wpis, który podaje zniżkę co najmniej tylu procent albo cenę najwyżej taką (co jest za darmo, ma 100 % zniżki). Inaczej niż w `Filters` wpis bez podanej zniżki lub ceny nie pinguje. |
| `Text` | Tekst przed wzmiankami. |

Lista takich obiektów pinguje w jednym kanale różne osoby o różne rzeczy, każda reguła działa osobno.
Wpis, który pasuje do dwóch, wspomina obie strony, a samo ID na liście jest dla każdego posta:

```json
"Ping": [
  { "Roles": ["123456789012345678"], "Include": ["epic"], "Text": "🎁" },
  { "Roles": ["234567890123456789"], "MinDiscount": 90, "Text": "🔥" },
  { "Users": ["345678901234567890"], "Feeds": ["gog.com"], "MaxPrice": 20 }
]
```

Reguła z błędem (wzorzec nie do odczytania, 120 %) jest pomijana, a program mówi o niej przy starcie
i w `--check-config`: bez tego, na co czeka, pingowałaby przy każdym poście.

Rola dostaje ping tylko wtedy, gdy jest *wzmiankowalna* (Ustawienia serwera → Role) albo
webhook może wspominać wszystkich. Zbiorcza wiadomość (`DigestAt`, `DigestFrom`,
`QuietHours.Digest`) wspomina według każdej reguły raz, gdy zrobiłby to któryś z jej wpisów, choćby
zajęła kilka wiadomości. Powiadamiają wyłącznie wzmianki ustawione tutaj:
`@everyone`, `<@&…>` czy `<@…>` wpisane w treści feedu są pokazywane jako tekst i nigdy
nie pingują. Edycje (`xfeeder rerender`, `SteamMerge`) nie pingują ponownie. `--dry-run`
pokazuje `(ping …)` przy wpisach, które by pingowały.

Buildy Steama (`steampics://`) mają rodzaj zmiany jako pierwszą kategorię: `Build` (nowy
build publiczny), `Branch build`, `Branch added`, `Branch removed`, `Changelist`. Ping tylko
przy nowym buildzie publicznym Counter-Strike 2:

```json
"Ping": {
  "Roles": ["123456789012345678"],
  "Feeds": ["steampics://730"],
  "Include": ["/^Build$/"],
  "Fields": ["categories"],
  "CaseSensitive": true
}
```

`Feeds` porównuje tekst, więc `steampics://730` pasowałoby też do `steampics://7300`; takie
feedy umieść w innym kanale albo rozróżnij je przez `Include`.

### 2.5 Slack, Mattermost i webhook JSON

Kanał może wysyłać wpisy z feedów także tam (obok Discorda i Telegrama albo zamiast nich).
Każdy z tych celów ma własną historię: dodany do istniejącego kanału oznacza to, co już jest,
jako widziane (jak przy pierwszym sprawdzeniu, liczy się `FirstRunSend`) i wysyła tylko nowe
wpisy. Klucz historii kanału się nie zmienia. Wiadomości czytane z kanału Discorda (sekcja 6)
tam nie idą.

| Ustawienie | Wartość | Co robi |
|---|---|---|
| `Slack` | `"https://hooks.slack.com/services/…"` albo `{ "Webhook", "Username", "IconUrl" }` | Jeden załącznik na wpis: tytuł z linkiem do artykułu, streszczenie, co jest w ofercie i do kiedy, obrazek, autor, feed i czas. |
| `Mattermost` | `"https://chat.example.com/hooks/…"` albo `{ "Webhook", "Username", "IconUrl" }` | Ta sama wiadomość; Mattermost czyta format załączników Slacka. |
| `JsonWebhook` | `"https://…"` albo `{ "Webhook", "Body", "Headers" }` | Wpis jako JSON, dla n8n, Home Assistanta albo własnego skryptu. Każda odpowiedź 2xx to dostarczenie. Z `Body` idzie zamiast tego ten JSON, dla usług, które chcą własnego kształtu (niżej). |

```json
"games": {
  "RSS": ["https://example.com/feed"],
  "Slack": "${SLACK_WEBHOOK}",
  "Mattermost": { "Webhook": "${MATTERMOST_WEBHOOK}", "Username": "XFeeder" },
  "JsonWebhook": "${N8N_WEBHOOK}"
}
```

Co wysyła `JsonWebhook`:

```json
{ "title": "…", "link": "https://…", "date": "2026-12-18T10:00:00.000Z", "author": "…",
  "subject": "…", "summary": "…", "image": "https://…", "categories": ["…"],
  "feed": "https://example.com/feed", "channel": "games",
  "offer": { "status": "Free now", "until": "2026-12-26T16:00:00.000Z", "price": "63 zł" } }
```

(`offer` tylko przy darmowej grze, promocji, premierze, wydarzeniu i tym podobnych.)

**Własny `Body`** dociera do usług, które przyjmują JSON we własnym kształcie: powiadomienie na
telefonie, czat w pracy. W jego tekstach mogą stać `{title}`, `{text}` (streszczenie), `{offer}`
(„🎁 Za darmo · do 2026-12-26 17:00 · zamiast 63 zł”, według zegara maszyny), `{link}`,
`{author}`, `{site}`, `{subject}`, `{date}`, `{image}`, `{categories}`, `{feed}` i `{channel}`. To,
czego wpis nie ma, wypada razem ze swoim kluczem; samo `"{categories}"` to lista. `Headers` idą
razem z nim, na przykład token, w całości z `.env` (`NTFY_AUTH=Bearer tk_…`).

```json
"games": {
  "RSS": ["https://example.com/feed"],
  "JsonWebhook": {
    "Webhook": "https://ntfy.sh/",
    "Body": { "topic": "moje-gry-8f3k", "title": "{title}", "message": "{offer}\n{text}", "click": "{link}", "attach": "{image}" }
  }
}
```

| Usługa | `Webhook` | `Body` |
|---|---|---|
| [ntfy](https://docs.ntfy.sh/publish/), powiadomienia na telefonie albo komputerze | `https://ntfy.sh/` albo własny serwer, bez tematu; `"Headers": { "Authorization": "${NTFY_AUTH}" }`, gdy go wymaga | powyżej; `"priority": 1` do `5` |
| [Gotify](https://gotify.net/docs/pushmsg), to samo na własnym serwerze | `https://gotify.example/message` z `"Headers": { "X-Gotify-Key": "${GOTIFY_TOKEN}" }` | `{ "title": "{title}", "message": "{text}", "priority": 5, "extras": { "client::notification": { "click": { "url": "{link}" }, "bigImageUrl": "{image}" } } }` |
| Microsoft Teams, przepływ, który wstawia to, co dostanie webhook | adres przepływu | `{ "type": "message", "attachments": [{ "contentType": "application/vnd.microsoft.card.adaptive", "content": { "type": "AdaptiveCard", "version": "1.4", "body": [{ "type": "TextBlock", "weight": "Bolder", "wrap": true, "text": "[{title}]({link})" }, { "type": "TextBlock", "wrap": true, "text": "{text}" }] } }] }` |
| Google Chat, Rocket.Chat i inne, które przyjmują `text` | adres webhooka | `{ "text": "{title}\n{text}\n{link}" }` |

(ntfy, Gotify i Teams tak, jak ma je ich dokumentacja w grudniu 2026; sprawdzone z serwerem, który
pokazuje, co przychodzi, nie z samymi usługami.)

- Adresy webhooków trzymaj w `.env`: adres jest hasłem. Logi i diagnostyka ukrywają tajną
  część (ścieżkę Slacka, `/hooks/<id>` Mattermosta, `/webhook/…` n8n i Home Assistanta), a
  dashboard pokazuje tylko host.
- Ani Slack, ani Mattermost nie mają `allowed_mentions` z Discorda, więc tekst z feedu nie może
  nikogo oznaczyć: po `@` na początku słowa (`@all`, `@channel`, `@here`, `@nazwa`) i wewnątrz
  `<!channel>` oraz `<@U…>` Slacka idzie spacja o zerowej szerokości. Tekst wygląda tak samo.
  Tak samo w `Body` od `JsonWebhook` i w `<users/all>` z Google Chatu.
  Do Slacka tekst idzie też z `&`, `<` i `>` jako encjami, jak Slack wymaga; do Mattermosta tak,
  jak jest.
- `Username` i `IconUrl` zmieniają nazwę i obrazek nadawcy. Webhooki aplikacji Slacka je
  pomijają; Mattermost używa ich tylko przy włączonych ustawieniach „Enable integrations to
  override usernames / profile picture icons”.
- Webhook, którego już nie ma (HTTP 403/404/410, `no_service`, `channel_not_found`,
  `channel_is_archived`, `action_prohibited` Slacka, nieważny albo wyłączony hook
  Mattermosta), jest pomijany do końca sprawdzenia, a jego wpisy idą przy następnym. Przy HTTP
  429 XFeeder czeka tyle, ile mówi `Retry-After`, do 30 s i dwa razy; gdy cel każe czekać
  dłużej, wpisy zostają na późniejsze sprawdzenie.
- Wzmianki `Ping` są tylko dla Discorda.

### 2.6 `Replace`: co strona dopisuje do każdego posta

Ocena, „czytaj dalej”, nazwa strony za każdym tytułem: to, czego nie chcesz czytać w każdym poście,
znika albo dostaje inne słowa.

```json
"Replace": [
  "czytaj całość w gsmManiaK.pl",
  { "Find": "/^Thumb Score: .*$/", "In": "text" },
  { "Find": "/^(.+) \\| Przykładowe Wiadomości$/", "With": "$1", "In": "title" },
  { "Find": "Giveaway", "With": "Darmowa gra" }
]
```

| Parametr | Typ | Domyślnie | Co robi |
|----------|-----|-----------|---------|
| `Find` | tekst albo `/…/` | wymagany | Czego szukać: tekst litera w literę albo wyrażenie regularne. `^` i `$` to początek i koniec linii, a `(?i)` na początku pomija wielkość liter. Sam tekst na liście to `Find` do usunięcia. |
| `With` | tekst | `""` | Co wstawić w to miejsce; przy wyrażeniu `$1` to jego pierwsza grupa. Puste: znika, a z nim linia, w której nie ma nic więcej. |
| `In` | `"title"` / `"text"` | oba | Tylko w tytule albo tylko w tekście. |

- Reguły działają po kolei, na posty, zbiorcze wiadomości i szablony we wszystkich celach, a `Ping`
  kieruje się słowami posta. `Filters`, historia i porównanie z innymi feedami kanału widzą to, co
  napisała strona, więc nowa reguła niczego nie wyśle drugi raz.
- W tekście link to `[nazwa](adres)`, a pogrubienie `**…**`; wyrażenie musi to uwzględnić.
- Tytuł, z którego nic by nie zostało, zostaje jaki był.
- `xfeeder preview --channel Okazje` pokazuje tytuły po zastosowaniu reguł, a pod każdym wpisem to,
  co znalazły.

## 3. `ChannelDefaults`: wspólne ustawienia kanałów

Ustawienia wpisane w `ChannelDefaults` (dawniej `DefaultChannel`) dostaje każdy kanał.
To, co jest wpisane w samym kanale, ma pierwszeństwo. Obiekty `Telegram` i `Discord` są
łączone pole po polu.

```json
"ChannelDefaults": {
  "Webhook": "${DISCORD_WEBHOOK}",
  "TimeChecker": 30,
  "RequestSend": 5,
  "Filters": { "Exclude": ["sponsored"] }
},
"channels": [
  { "RSS": ["https://a.example/feed"] },
  { "RSS": ["https://b.example/feed"], "TimeChecker": 10 }
]
```

Oba kanały piszą na ten sam webhook. Pierwszy jest sprawdzany co 30 minut, drugi co 10.

## 4. `Settings`: ustawienia ogólne

| Parametr                | Typ              | Domyślnie | Co robi |
|-------------------------|------------------|-----------|---------|
| `Logs`                  | `true` / `false` | `false`   | Wypisuje do logu (stdout / `journalctl`) także zwykłe informacje, np. każde wysłanie. Ostrzeżenia i błędy są wypisywane zawsze. |
| `DebugExpert`           | `true` / `false` | `false`   | Szczegółowe zdarzenia techniczne (`[Expert] {...}`) w logu. Do szukania błędów, bardzo dużo tekstu. |
| `MaxConcurrentChannels` | liczba 1–8       | `1`       | Ile kanałów może być sprawdzanych jednocześnie. Kanał, który trwa długo, nie jest liczony (`OvertakeSlow`); przy `2` jeden taki od początku nie blokuje reszty (np. strona przez przeglądarkę). |
| `MaxConcurrentFeeds` | liczba 1–16 | `4` | Ile feedów jednego kanału jest czytanych naraz. Nowe wpisy nadal wychodzą feed po feedzie, w kolejności z listy; tylko feed, który trwa dłużej niż 3 sekundy, jest wyprzedzany przez następne, więc serwer, który nie odpowiada, nie wstrzymuje już całego kanału. Feedy jednej strony (`blog.example.com` i `example.com`) są czytane jeden po drugim, więc dla strony nic się nie zmienia, a kanał uruchamia najwyżej jedną przeglądarkę naraz. Kosztuje około 6 MB pamięci podczas sprawdzania kanału z dużymi feedami, a między sprawdzeniami nic. `1` = jeden po drugim, jak dotąd. |
| `AdaptivePolling` | `false` / `true` / obiekt | `false` | Osobny interwał dla każdego feedu, liczony z dat jego wpisów. Po świeżym wpisie (młodszym niż `BurstHours`, domyślnie 6) feed jest sprawdzany co `MinMinutes` (5); poza tym co średni odstęp między ostatnimi wpisami / `Divisor` (8). Zawsze między `MinMinutes` a `TimeChecker` kanału, więc **żaden feed nie jest sprawdzany rzadziej niż bez tej opcji** (gra aktualizowana raz na pół roku zostaje przy `TimeChecker`). Przykład: `{ "MinMinutes": 5, "BurstHours": 6, "Divisor": 8 }`. Kanał (lub `ChannelDefaults`) może mieć własny obiekt albo `"AdaptivePolling": false`. `false` = stary harmonogram. Jaki interwał dostanie feed, pokazuje `xfeeder preview <URL>`. |
| `RoundTimes` | `true` / `false` | `true` | Wiele stron planuje artykuły na 6:00 albo 14:30: z 7695 wpisów 438 feedów 24% miało czas pełnej godziny albo jej połowy. Gdy ma go połowa najnowszych wpisów feedu, jego sprawdzenia przypadają zaraz po tych godzinach (45–65 sekund później), a ich liczba się nie zmienia: co 30 minut o 14:00:50 i 14:30:50, a nie o 14:20 i 14:50. Z `AdaptivePolling` dla każdego feedu osobno, bez niego dla kanału, który ma taki feed. `false` = jak dotąd. |
| `OvertakeSlow` | `true` / `false` | `true` | To, co czeka na powolną stronę, nie zatrzymuje reszty. Kanał, którego sprawdzenie trwa ponad dziesięć sekund, nie jest już liczony do `MaxConcurrentChannels`: w tym czasie sprawdzane są następne, a wolnych może być naraz najwyżej trzy (`Solver` nadal dostaje naraz najwyżej tyle stron, ile mówi `MaxConcurrentChannels`). A strona (`host:port`), która dwa razy z rzędu zawiodła we wszystkich trzech próbach (HTTP 500–504, brak odpowiedzi, brak połączenia), dostaje po jednej próbie na każdy kolejny adres, dopóki znów nie odpowie. Przy 20 feedach strony, która przyjmuje zapytania i nigdy nie odpowiada, wszystkie inne kanały czekały, aż zawiedzie każdy z nich, po 46 sekund. W samym kanale feed, który czeka na kolej swojej strony, nie zajmuje żadnego z miejsc `MaxConcurrentFeeds`: za pięcioma takimi feedami reszta była czytana po 93 sekundach, a teraz od razu. `false` = jak wcześniej. |
| `ShareFeeds` | `true` / `false` | `true` | O feed, który jest w kilku kanałach, XFeeder pyta raz: to, co sprawdzenie jednego kanału przeczytało w ostatnich dwóch minutach (najwyżej ćwierć `TimeChecker`), wystarcza też pozostałym, a kanał, który trafi na trwające pytanie innego, czeka na tamtą odpowiedź. Kanałowi, który tylko zbiera (`DigestAt`, `QuietHours.Collect`), wystarcza odczyt nie starszy niż połowa jego `TimeChecker`. Gdy jeden kanał znajdzie coś nowego, inne z tym feedem przy `AdaptivePolling` zaglądają od razu. „Sprawdź teraz” w panelu zawsze pyta. `false` = każdy kanał pyta sam, jak dotąd. |
| `SteamMerge` | `false` / `true` / obiekt | `false` | Jeden post na aktualizację gry. Co przyjdzie pierwsze (build z SteamDB albo ogłoszenie na Steamie), idzie od razu. Gdy drugie przyjdzie w ciągu `WindowHours` (12) dla tej samej gry w tym samym kanale, pierwszy post jest **edytowany**: tytuł, notatki i obrazek ogłoszenia plus linia z buildem i przycisk SteamDB. Każdy build bez ogłoszenia zostaje osobnym postem; ogłoszenie dołącza do najnowszego builda, który jeszcze go nie ma. Dołączają tylko ogłoszenia wyglądające na aktualizację (update, patch, hotfix, wersja… albo tytuł podany przez SteamDB), więc eventy i promocje idą osobno. Gdy edycja się nie uda, wpis idzie normalnie; gdy Discord nie powie, czy ją zrobił, ta sama edycja jest ponawiana przy następnym sprawdzeniu. Przykład: `{ "WindowHours": 12 }`. `false` = każdy wpis osobno, jak dotąd. Wymaga `sent.json`, więc działa dla postów wysłanych od wersji z `xfeeder rerender`. |
| `PostText` | `true` / `false` / obiekt | `{ "Length": 1500 }` | Tekst postów Discorda z RSS, Atom i wydarzeń Steama: do `Length` znaków (300–3500) wpisu, ucięty na końcu linii (liczy się to, co widać, bez adresów linków; razem z nimi tekst ma najwyżej 3500), z pogrubionymi nagłówkami, linkami z własnym tekstem jako `[tekst](adres)` i linią z samym adresem sklepu Steam lub YouTube jako krótkim linkiem z nazwą. `false` (albo `"Enabled": false`) = dotychczasowy tekst: pierwsze ok. 500 znaków, najwyżej 800, bez formatowania. Nie dotyczy Telegrama ani historii wysyłek. Discord przyjmuje najwyżej 10 KB na wiadomość, razem z adresami obrazków, więc tekst po chińsku, japońsku albo koreańsku kończy się po około 3000 znaków. |
| `SkipUnchangedBody` | `true` / `false` | `true` | Feed, który odpowiada 200 z tymi samymi wpisami, z których sparsowano zapisane (przy tej samej konfiguracji), używa zapisanych jak po 304, zamiast parsować ponownie; `ETag`/`Last-Modified` z odpowiedzi i tak są zapisywane. Różnić się może to, z czego nie powstaje żaden wpis: kiedy feed wygenerowano, własny tytuł i daty kanału RSS, liczby komentarzy, wyświetleń i głosów (WordPress, YouTube, Steam), host obrazków Steama. Strona WWW musi być taka sama co do bajtu. Feed, który nie ma nic do wysłania, nie jest wtedy też porównywany z historią, dopóki nie zmienią się jego wpisy, konfiguracja albo historia. Klucz treści jest zapisany z wpisami (`bodyKey` w pliku stanu feedów), więc restart też z nich korzysta; tylko dla tego samego builda XFeedera i konfiguracji, więc po aktualizacji albo zmianie konfiguracji każdy feed jest parsowany raz. Nie dotyczy API darmowych gier, których wpisy zależą też od czasu; przy włączonym `Diagnostics` każdy wpis jest porównywany przy każdym sprawdzeniu. `false` = zawsze parsuj i porównuj. |
| `MovedEntries` | `true` / `false` | `true` | Wpis poznaje się po adresie, więc strona, która zmieniła adresy w feedzie (https, nowa domena, inne linki stałe, jeden poprawiony), miała cały feed wysłany jeszcze raz. Teraz wpis pod adresem, którego feed wcześniej nie wymieniał, liczy się jako ten, który z niego zniknął, gdy oba mają ten sam tytuł, datę i tekst (bez tekstu: ten sam koniec adresu) albo gdy ich adresy różnią się tylko `http`/`https`, `www.`, ukośnikiem na końcu, kodowaniem, kolejnością parametrów lub śledzeniem, a tytuł lub data są te same, albo gdy te same są naraz guid, tytuł i data. W liście, która straciła wszystkie daty albo ma je pierwszy raz (strona zapisuje je inaczej), wystarczy ten sam tytuł i tekst. Nowy adres trafia do historii, nic nie jest wysyłane, a log mówi, ilu wpisów to dotyczy. Porównywana jest ostatnia lista z feedu (`cache.feeds.json`); w liście krótszej niż trzy wpisy liczy się tylko guid. `false` = jak wcześniej: takie wpisy są wysyłane. |
| `SkipOldEntries` | `true` / `false` | `true` | Gdy feed się wydłuży (strona podnosi limit z 10 do 100, importuje archiwum, planeta dodaje blog), wpisy zza jego dawnego końca wyglądają na nowe i wszystkie były wysyłane. Gdy naraz dochodzą co najmniej trzy wpisy starsze niż wszystko z ostatniej listy feedu, a lista jest dłuższa o co najmniej trzy, są zapisywane jako widziane; log mówi, ile ich było. Tak samo stara wersja całego feedu, którą czasem oddaje pamięć podręczna przed stroną, i wpis starszy niż tydzień, który wchodzi na miejsce usuniętego; jedno i drugie tylko w feedach, które mają najnowsze wpisy na początku. Nowsze wpisy idą jak zawsze, tak samo jeden lub dwa ze starą datą, które wydłużają listę. Nie dotyczy playlist YouTube układanych przez kogoś (`PL…`) ani darmowych gier ze sklepów. `false` = wysyłaj je, jak wcześniej. |
| `OncePerChannel` | `true` / `false` | `true` | Wpis, który mają dwa feedy jednego kanału, jest wysyłany raz: feed strony i feed jej działu, okazja w „gorących” i w swojej grupie, commit na dwóch gałęziach, planeta i blog, który ona zbiera. To ten sam wpis, gdy zgadza się adres i tytuł (feed może dopisać do niego własną nazwę); darmowa gra jest ta sama, gdy zgadza się sklep i nazwa gry (Epic, Steam i GOG obok GamerPowera, przez 30 dni); wpis ukryty przez filtr w jednym feedzie może wciąż przyjść z drugiego. Pamiętane jest 2000 najnowszych postów od startu, z nich 100 także po restarcie (`cache.json`), a dla Discorda 2000 (`sent.json`). Zbiorcza wiadomość (`Digest`) też wymienia go raz. Dwa kanały wysyłają go każdy u siebie. `false` = raz na feed, jak dotąd. |
| `GiveawayStarts` | `true` / `false` | `true` | Darmowa gra (Epic) albo darmowy weekend (Steam), o których post był, zanim się zaczęły, jako `Upcoming`, przychodzą jeszcze raz, gdy się zaczną: z „🎁 Za darmo · do …” i przyciskiem do odebrania. Z dwóch źródeł kanału (Epic i GamerPower) wysyła to, które ma ją pierwsze. Gra, która była już za darmo przed aktualizacją XFeedera, nie przychodzi spóźniona. `false` = jeden post, zanim się zacznie, jak dotąd. |
| `OnTime` | `true` / `false` | `true` | Gdy źródło mówi, kiedy coś się zacznie, XFeeder zagląda do niego w tej sekundzie, a nie przy następnym sprawdzeniu kanału: gra, którą Epic rozda jako następną, darmowy weekend, wyprzedaż albo festiwal na Steamie, premiera gry z listy życzeń albo ze studia, które śledzisz. Post przychodzi sekundę po rozpoczęciu; w grudniu 2026 dwie gry Epica przyszły pięć i pół oraz prawie siedem minut po nim. O grę-niespodziankę, która nie ma jeszcze nazwy, XFeeder pyta co minutę, aż ją dostanie, najwyżej przez pół godziny, a o grę, która nie wyszła o czasie, co pięć minut. `false` = przy następnym sprawdzeniu, jak dotąd. |
| `GiveawayEnds` | godziny, do `168` | brak | Przypomnienie: tyle godzin przed końcem darmowa gra jest wysyłana jeszcze raz, jako „⏰ Ostatnie godziny · do …”, dla tych, którzy zapomnieli. `3`: trzy godziny przed. Raz dla każdej gry, także gdy mają ją dwa źródła kanału, i nie dla gry, która została znaleziona w ostatnich godzinach. Post ma obok swoich kategorii `Last hours`, dla `Filters` i `Ping`. Dotyczy tego, co można zatrzymać, z Epic, GOG, Steama i GamerPower, gdy koniec jest znany. |
| `RepostGuard` | `false` / `true` / obiekt | `false` | Druga ochrona przed znanym feedem, któremu naraz zmieniają się linki albo identyfikatory, na to, czego `MovedEntries` nie rozpozna: 25.11.2026 linki wydań Mesy przeniesiono na inny host i 494 stare wydania wysłano ponownie. Gdy naraz czeka co najmniej `MinEntries` wpisów i co najmniej `Share` % tego, co feed wymienia, czekające wpisy starsze niż `MaxAgeHours` są zapisywane jako widziane zamiast wysłane, z ostrzeżeniem w logu. `true` = `{ "MinEntries": 10, "Share": 80, "MaxAgeHours": 48 }`; `"Enabled": false` wyłącza obiekt. Wpisy bez daty są zawsze wysyłane (mają czas sprawdzenia). Po przestoju dłuższym niż `MaxAgeHours` starsze wpisy ruchliwego feedu też zostaną pominięte. |
| `DiscordPacing` | `true` / `false` | `true` | Tempo postów przez webhook wyznaczają nagłówki limitów Discorda: dopóki kubełek webhooka ma wolne zapytania, kolejny post idzie od razu; gdy jest pusty, XFeeder czeka `X-RateLimit-Reset-After`; liczą się też posty innych kanałów na ten sam webhook, które są jeszcze w drodze; odpowiedź bez tych nagłówków zachowuje dawną przerwę 500 ms. Discord przyjmuje też tylko około 30 postów na minutę na jeden kanał, ze wszystkich webhooków razem, i mówi o tym dopiero, gdy jakiś odrzuci: od tej chwili posty na ten webhook czekają na swoją kolej, po serii 30 jeden na 2 s, i żaden nie przepada z tego powodu. `false` = stała przerwa 500 ms po każdym poście na Discordzie, jak dotąd. Telegram w obu przypadkach zachowuje przerwę 500 ms. |
| `RetryUnconfirmed` | `true` / `false` | `false` | Co z postem, który wysłano, ale na który nikt nie odpowiedział (brak odpowiedzi przez minutę, zerwane połączenie, 504 od bramy): nie da się stwierdzić, czy dotarł. Domyślnie liczy się jako wysłany, więc nigdy nie przyjdzie dwa razy; log błędów go wymienia, a *Zapomnij* w historii wysyłek w dashboardzie wysyła go ponownie. Ten cel nie dostaje już nic więcej w tym sprawdzeniu, więc gdy nie odpowiada, przepaść może najwyżej jeden wpis na sprawdzenie, a reszta czeka. `true` = wyślij ponownie przy następnym sprawdzeniu, jak do 3.1: nic nie przepada, ale post może być podwójny. Post, który na pewno nie dotarł (brak połączenia, status błędu), jest zawsze wysyłany ponownie. |
| `SendJournal` | `true` / `false` | `true` | Zanim post wyjdzie, wpis i jego cel są zapisywane w `cache.sending.json`, małym pliku obok `cache.json`. Gdy XFeeder skończy w połowie wysyłania (zabity proces, brak prądu, pełny dysk), następny start znajdzie go tam i potraktuje jak post, którego nikt nie potwierdził (`RetryUnconfirmed`): domyślnie liczy się jako wysłany, a log błędów go wymienia. Gdy pliku nie da się zapisać, nic nie jest wysyłane, dopóki się nie da. `false` = bez zapisu, jak do 3.1: taki wpis jest wysyłany ponownie, a przy pełnym dysku raz przy każdym starcie. Kosztuje około 0,2 ms procesora na post. |
| `SkipCrashingFeeds` | `true` / `false` | `true` | Błąd w samym XFeederze, który wywołał jakiś feed („panic” w logu), kończy program. Uruchomiony ponownie przez systemd albo Dockera, przeczytałby ten sam feed i znowu się skończył, a żaden inny feed nie byłby wysyłany. Dlatego adres feedu trafia do `cache.stopped.json`, log go wymienia, a następny start omija ten feed przez 6 godzin, potem 12, potem dobę; jego strona w dashboardzie pokazuje „Wstrzymany; znów pytany za …” i tam można skończyć przerwę. Taki feed warto zgłosić. Czytane przy starcie. `false` = jak dotąd. |
| `SkipUnchangedTelemetry` | `true` / `false` | `true` | Worker zapisuje do swoich dwóch plików dla dashboardu tak mało, jak się da. `config.json.activity-runtime.json`, ostatnie 2000 zdarzeń (300 KB), jest zapisywany raz na minutę (albo po 500 nowych zdarzeniach); to, co doszło później, jest w małym `config.json.network-runtime.json`, zapisywanym co 2 s, gdy coś się zmieniło, i co 4 s, gdy nie. Dashboard czyta oba i jest tak samo aktualny jak dotąd. `false` = oba w całości co 2 s, jak dotąd. |
| `CompactHistory` | `true` / `false` | `true` | Historia dostaw (`cache.json`: id już wysłanych wpisów, do 2000 na feed i cel) jest trzymana w pamięci jako jeden zwarty tekst na feed zamiast drzewa wartości JSON, mniej więcej połowa pamięci (12 MB mniej dla 206 000 id); id feedu są rozpakowywane tylko na czas przetwarzania tego feedu. `cache.json` jest zapisywany dokładnie jak dotąd. Odczytywane przy starcie. `false` = zachowaj drzewo, jak dotąd. |
| `PackedLoad` | `true` / `false` | `true` | Przy `CompactHistory` historia jest pakowana już podczas czytania `cache.json`, a nie po nim: identyfikatory nigdy nie istnieją jako drzewo wartości JSON, więc start potrzebuje mniej pamięci (102 feedy po 2000 identyfikatorów: szczyt 57,2 -> 39,5 MB w statycznym buildzie). Te same dane w pamięci, `cache.json` bez zmian. Czytane przy starcie. `false` = najpierw przeczytaj plik, potem pakuj, jak dotąd. |
| `CompactFeeds` | `true` / `false` | `true` | Zapisane wpisy feedów (`cache.feeds.json`) prawie nigdy nie są czytane: to lista z feedu, który się nie zmienił. Działający worker trzyma je spakowane (deflate), mniej więcej jedna trzecia rozmiaru, i rozpakowuje wpisy feedu dopiero, gdy są potrzebne (0,14 ms). 500 feedów z 25 MB wpisów: 57 -> 34 MB pamięci. Plik pozostaje zwykłym JSON-em. `--once` trzyma je jako tekst w obu przypadkach. Czytane przy starcie. `false` = trzymaj tekst, jak dotąd. |
| `FeedsSaveMinutes` | `1` do `60` | wg rozmiaru | Jak często najwyżej stan feedów (`cache.feeds.json`) trafia na dysk. Plik jest zapisywany w całości, więc domyślnie duży czeka dłużej: minutę na każdy megabajt, najwyżej 15 dla nowych wpisów i 3, gdy feed zawodzi albo wraca; po „Sprawdź teraz” i „Pobieraj znowu” w dashboardzie od razu. Awaria w międzyczasie kosztuje pobieranie, nigdy posta (`cache.json` jest zapisywany po każdym poście); zwykłe zatrzymanie zapisuje go zawsze. `1` = co minutę, jak dotąd. |
| `QuickRecovery` | `true` / `false` | `true` | Feed, który nie działa kilka godzin i wraca, jest zauważany szybciej. Błędy wstrzymują feed (od 3. z rzędu przerwa podwaja się, do 6 h); z tym ustawieniem przerwa trwa też najwyżej jedną czwartą tego, jak długo feed nie działa, i co najmniej 30 min. Feed, który wrócił, kończy przerwy innych feedów swojego hosta, które przestały działać razem z nim. Zrobione dla YouTube'a, którego feedy nocami godzinami odpowiadają 404 albo 500. `false` = sama podwajana przerwa, jak do 3.1. |
| `DisableAfterFailures` | liczba ≥ 1 | brak | Po tylu nieudanych sprawdzeniach z rzędu feed jest wyłączany: nie jest pobierany, dopóki na jego stronie w dashboardzie nie klikniesz **Pobieraj znowu** (log i dashboard mówią kiedy). Błędy już wstrzymują feed (`QuickRecovery`); to go zatrzymuje. Feedy YouTube'a nocami nie działają po kilka godzin, więc przy nich daj 20 albo więcej. Brak albo `0` = nigdy nie wyłączaj, jak dotąd; wcześniej wyłączony feed jest wtedy znowu pobierany, a jego następny sukces zdejmuje znacznik. |
| `PostVideos` | `true` / `false` | `true` | Film wpisu odtwarza się w jego poście na Discordzie, w miejscu swojej klatki: film z Bluesky albo Mastodona, `<video>` we wpisie bez własnego obrazka (albo gdy tym obrazkiem jest klatka filmu), załącznik typu `video/…` do 250 MB. Discord wczytuje MP4, WebM i MOV spod adresu (sprawdzone do 249 MB), a HLS nie. Artykuł z obrazkiem go zachowuje, a jego filmy są linkami w tekście (`TidyPosts`). Gdy strona nie da Discordowi filmu, kilka sekund po poście jego miejsce zajmuje klatka (`DropBrokenImages`). Telegram, Slack i Mattermost dostają klatkę, jak dotąd. Plik dźwiękowy wpisu (odcinek podcastu, artykuł czytany na głos) dostaje własny przycisk „Listen (52 min)”, a na Telegramie link; z `AudioPlayer` kanału odtwarza się w poście. `false` = wszędzie klatka. |
| `HideAdultPictures` | `true` / `false` | `true` | Obrazki i filmy, które feed oznacza jako nie dla każdego (`<media:rating>adult</…>`: Mastodon, gdy autor oznaczy post jako wrażliwy, prace dla dorosłych na DeviantArt, PeerTube), wychodzą rozmyte i pokazują się po naciśnięciu: to spoilery Discorda i Telegrama. Slack i Mattermost ich nie mają, więc tam post idzie bez obrazka, a `JsonWebhook` dostaje `"adult": true`. Taki wpis ma kategorię `Sensitive`, tak jak oznaczone posty z Bluesky (ich obrazki są pomijane), więc `"Exclude": ["Sensitive"]` z `"Fields": ["categories"]` w `Filters` pomija go w całości. `false` = pokazywane jak każde inne. |
| `DropBrokenImages` | `true` / `false` | `true` | Obrazki posta Discord wczytuje sam i niektóre strony mu odmawiają (blender.org, amd.com). XFeeder kilka sekund po poście albo jego edycji pyta Discorda, które obrazki ma, i wyjmuje z posta te, których nie wczytał; post ma wtedy znacznik edycji. Log wymienia każdą taką stronę raz. `false` = taki obrazek zostaje jako pusta ramka, jak dotąd. |
| `ImageProxy` | prefiks URL | brak | Obrazek posta jest wczytywany przez ten przekaźnik, dla stron, których obrazków Discord albo Telegram nie wczytuje (blokada hotlinków). Z `{url}` w prefiksie adres obrazka trafia tam, zakodowany (`https://images.weserv.nl/?url={url}`); bez niego jest dopisywany bez zmian (`https://relay.example.com/`, tak jak przyjmuje go rsstt-img-relay). Zmienia się tylko adres w poście: przekaźnik odpytuje Discord albo Telegram, nie XFeeder. Kanał może mieć własne `ImageProxy` albo `false`. Brak = obrazki bez zmian. |
| `ImageProxyHosts` | lista hostów | wszystkie | Przez `ImageProxy` idą tylko obrazki z tych hostów (i ich subdomen), np. `["cdn.example.com"]`. Kanał może mieć własną listę. |
| `RssHub` | URL | brak | Twoja instancja [RSSHub](https://docs.rsshub.app/), np. `https://rsshub.example.com`: feedy zapisane jako `rsshub://<ścieżka>` (`rsshub://github/issue/DIYgod/RSSHub`, tak jak kopiują je RSSHub Radar i Follow) są pobierane z `<RssHub>/<ścieżka>`. Feed zachowuje adres `rsshub://` dla swojej historii, więc nowa instancja niczego nie wyśle ponownie. Bez wartości domyślnej: publiczne rsshub.app odpowiada botom wyzwaniem Cloudflare. Bez tego ustawienia feed `rsshub://` kończy się błędem z opisem. Instancja wymagająca klucza dostępu nie jest obsługiwana. |
| `ParagraphGaps` | `true` / `false` | `true` | Pusta linia między akapitami artykułu w poście na Discordzie i w `LongPosts` Telegrama. Akapit to linia, która ma co najmniej 100 znaków; punkty listy, nagłówek i jego tekst, krótkie linie (na przykład zmiany w łatce), cytaty i kod zostają razem. `false` = akapit tuż pod akapitem, jak dotąd. |
| `TidyPosts` | `true` / `false` | `true` | Teksty postów bez tego, co tylko prowadzi po artykule albo z powrotem do niego: ostatnie wiersze w rodzaju „Artykuł X pochodzi z serwisu Y” w każdym języku, „[Read full story](…)” i „[Comments](…)”; pierwsze wiersze z własnym adresem wpisu, samą jego datą, autorem albo czasem czytania; linki, w których nie ma czego czytać (obrazek prowadzący do swojej dużej wersji, przycisk udostępniania); `¶` przy nagłówku, numery przypisów i „Your browser does not support the video tag”; menu, przyciski i litery z rysunków (`<nav>`, `<button>`, `<svg>`); wiersze, które są tylko przyciskami i narzędziami strony („[Subscribe now](…)”, „[Share](…)”, „[History](…) ⋅ [Edit](…)”, ten sam tekst w innych językach) albo drogą do innego artykułu („Czytaj także: [Inny tekst](…)”); podpisy pod obrazkami (nie pod cytatami i tabelami i nie wtedy, gdy są większością wpisu); ostatni wiersz z tagami; pierwsze albo ostatnie zdanie, które serwis ma w co najmniej jednej trzeciej postów („Witamy w naszym newsletterze …”, „Ten tekst pojawił się na …”, linki do jego kont). Osadzony odtwarzacz YouTube albo Vimeo oraz własne filmy i dźwięki wpisu (`<video>`, `<audio>`) stają się wierszem z linkiem, „[…]” na końcu to „…”, link przez stronę Steama „opuszczasz serwis” prowadzi wprost, adres traci to, co tylko liczy wejścia (`fbclid`, `utm_source` newslettera; nie oznaczenia, na których zarabia autor), i wygląd przycisku Steama (`style=button`), a dłuższy niż 50 znaków w środku wiersza pokazuje witrynę i ostatnią część, a to, co hnrss.org mówi o wpisie, mieści się w jednym wierszu, `▲ 205 · [💬 125](…)`, który zostaje nad tekstem artykułu. Sześć lub więcej pozycji listy po kilka słów mieści się w jednym wierszu („Deadpool · Venom · Morbius”), tabela z najwyżej ośmioma krótkimi kolumnami ma po wierszu na rząd, a wiersze opisu commita albo maila łamane co 72 znaki są znów akapitami. Link dłuższy niż 45 znaków w środku zdania obejmuje tylko jego pierwsze słowa (Discord na komputerze nie dzieli linku, więc zaczynał się od nowej linii), a liczba nie łamie się po tysiącach. Wiersze pisane z „- ” są listą jak wszystkie inne, wiersz w nawiasach nad tekstem („[ MAPS ]”) jest nagłówkiem, zdania sklejone przez serwis zaczynają znów nowy wiersz, potęgi i indeksy są małymi znakami (10⁶, CO₂), a emotki serwisów Peppera to emoji („(y)” to 👍). Nazwy i polecenia, które artykuł zapisuje jako kod (`<code>`), są kodem także w poście. Skrócony tekst nie kończy się wierszem, który tylko zapowiada dalszy ciąg („This update includes:”), ani w połowie znacznika HTML i nie pokazuje `[` linku, którego adres odcięto. Wpis, który jest samym obrazkiem, dostaje tekst, który autor dał obrazkowi (xkcd). Post o filmie z YouTube mówi, czyj to film i kiedy wyszedł, a tytuł pokazuje tak, jak jest napisany. Data bez godziny (kanał zna tylko dzień) jest pokazana bez godziny. Wiersz, który mówi coś więcej, prowadzi gdzie indziej albo jest jedyny, zostaje. `false` = teksty jak dotąd. |
| `PostSubject` | `true` / `false` | `true` | Post mówi, czego dotyczy, gdy nie mówi tego tytuł: gra w poście ze Steama (`👾 ARC Raiders` zamiast `🌐 store.steampowered.com`), repozytorium commita albo wydania (`📦 yhymid/XFeeder`, obok autora; commit z gałęzią, z której feedu przyszedł: `📦 yhymid/XFeeder · Beta`), rejestr nowej wersji (`📦 Flathub`). Feedy Steama mają tylko numer gry; o nazwę XFeeder pyta raz, przed pierwszym postem o tej grze (`store.steampowered.com`, 3 KB, najwyżej 5 s), a w trybie próbnym (`--dry-run`) wcale. Także w zbiorczych wiadomościach, na Telegramie, Slacku i Mattermoście, dla `JsonWebhook` (`subject`) i w szablonach (`{subject}`). `false` = jak dotąd. |
| `Language` | `"en"` / `"pl"` | `"en"` | Język słów samego XFeedera w postach. `"pl"`: Otwórz, Odbierz, Posłuchaj, Za darmo, do, Już dostępne, 12 nowych postów, tytuły list Steama; bez tego Open, Claim, Listen, Free now, until, Out now, 12 new posts. To, co przychodzi z feedu, zostaje w swoim języku. Steam i Game Pass są pytane o nazwy i teksty też po polsku („Wiedźmin 4”), chyba że adres podaje inny język (`l=english`, `language=en-us`), a strona gry w `RSS` prowadzi do jej newsów po polsku. Kategorie zostają po angielsku (po nich idą `Filters` i `Ping`), tak jak posty o buildach i changelistach, które mają słowa SteamDB. Czas Discord pokazuje w języku każdego czytelnika. |
| `SteamLanguage` | nazwa języka na Steamie: `"polish"`, `"german"`, `"french"`, `"spanish"`, `"brazilian"`, … | brak | Wszystko ze Steama w tym języku, o ile adres nie podaje innego (`l=…`): nazwy i opisy gier jak przy `Language`, a do tego newsy gier i grup pod adresami ich feedów. Studia tłumaczą swoje newsy same: z 203 gier 49 miało po polsku część z dziesięciu najnowszych, a 25 co najmniej połowę, w tym wszystkie Counter-Strike 2, Dota 2, Deadlock, Team Fortress 2 i GTA V i prawie wszystkie Cyberpunk 2077; reszta zostaje po angielsku. Wpisy są te same, z tymi samymi linkami i datami, więc po włączeniu ani wyłączeniu nic nie idzie drugi raz. `Filters` na tytułach widzą wtedy tytuł przetłumaczony („Aktualizacja”, nie „Update”). Nie dotyczy newsów Steama o wszystkich grach (`/feeds/news/`), bo te w każdym języku są inne. |
| `UpdateBranch` | `"Main"` / `"Beta"` | `"Main"` | Skąd strona **Aktualizacja** w dashboardzie i `xfeeder update` biorą nowe wersje: gotowe wydania albo najnowszy kod, kompilowany na serwerze ([deployment.pl.md](deployment.pl.md#aktualizacja)). Bez przycisku albo polecenia nic się nie aktualizuje. |
| `ForumPosts` | `true` / `false` | `true` | Webhook z kanału-forum albo kanału multimediów otwiera każdym postem wątek, a bez nazwy Discord go nie przyjmuje (`220001`). XFeeder wysyła go wtedy jeszcze raz z tytułem wpisu jako nazwą, najwyżej 100 znaków, a następne posty tego webhooka od razu; po restarcie pyta raz jeszcze. Tagi to `ForumTags` kanału. Późniejsze edycje (`SteamMerge`, `DropBrokenImages`, `xfeeder rerender`) znajdują post w jego wątku. Gdy kanał ma `Thread`, wszystko idzie tam, jak dotąd. `false` = takie posty są odrzucane, jak dotąd. |
| `HonestUserAgent` | `true` / `false` | `true` | XFeeder pyta pod nazwą przeglądarki (`Chrome/120`). Stronę, która odmawia (HTTP 403, 405, 406, 418, 520), pyta jeszcze raz pod własną nazwą, `XFeeder/3.1.0 (+https://github.com/yhymid/XFeeder)`, i gdy ta odpowie, używa tam już tej nazwy (do restartu). Stronę, która odmawia obu, pyta dwa razy znowu po dobie. `User-Agent` z `RequestHeaders` zostaje. `false` = odmowa to odmowa, jak dotąd. Własna nazwa wszędzie: `"RequestHeaders": { "https://": { "User-Agent": "XFeeder/3.1 (+https://github.com/yhymid/XFeeder)" } }` (z 290 stron odmawia jej tylko amd.com). |
| `RequestHeaders` | obiekt: początek URL → `{ "User-Agent": "…", "Accept": "…", "Accept-Language": "…" }` | brak | Nagłówki dla URL-i zaczynających się od podanego początku, gdy strona odpowiada inaczej niż na domyślne nagłówki XFeedera (User-Agent przeglądarki i Accept z RSS na pierwszym miejscu): changelog osu! daje JSON tylko dla `Accept: application/json`, niektóre strony odrzucają User-Agent przeglądarki bez przeglądarki za nim. Przykład: `"RequestHeaders": { "https://osu.ppy.sh/home/changelog": { "Accept": "application/json" } }`. Wygrywa najdłuższy pasujący początek (profile się nie łączą). Tylko te trzy nagłówki: ciasteczka i dane logowania są pomijane z ostrzeżeniem w konfiguracji, tak samo puste wartości i wartości z łamaniem wiersza. Dotyczy zwykłego pobierania (nie API GitHuba, awaryjnej przeglądarki ani sesji po wyzwaniu). Bez tego ustawienia nic się nie zmienia. |
| `HtmlLists` | obiekt: początek URL → `{ "itemSelector": "…", "titleSelector": "…", "linkSelector": "…", "dateSelector": "…", "imageSelector": "…", "contentSelector": "…", "maxItems": 100 }` | brak | Strona bez feedu czytana jako lista kart przez selektory CSS, dla URL-i zaczynających się od podanego początku (wygrywa najdłuższy pasujący). Każdy element znaleziony przez `itemSelector` (wymagany) to jeden wpis: tytuł to tekst pierwszego trafienia `titleSelector` (domyślnie `h1, h2, h3, h4, .title`; karta bez tytułu jest pomijana), link to `href` pierwszego trafienia `linkSelector` (domyślnie `a[href]`) albo samej karty, gdy karta jest linkiem, data to atrybut `datetime` albo tekst pierwszego trafienia `dateSelector`, a gdy to nie data, jego atrybut `data-date` (domyślnie `time`; także pisana słowami, `16 grudnia 2026`, `Dec 16, 2026 2:30 pm`, `16.12.2026 14:30`, po polsku, angielsku, niemiecku, francusku, hiszpańsku, włosku i portugalsku; bez strefy to UTC; data nieczytelna lub brak, także `05/06/2026`, czyli maj albo czerwiec: czas sprawdzenia), obrazek to pierwsze trafienie `imageSelector` (domyślnie `img`: `src`, `data-src` albo pierwszy adres z `srcset`), a treść posta to HTML pierwszego trafienia `contentSelector` (bez niego brak treści). Najwyżej `maxItems` (1–100, domyślnie 100) wpisów ze strony. Link jest tożsamością wpisu, więc karta, która zmieni tekst albo miejsce, nie zostanie wysłana ponownie. Przykład: `"HtmlLists": { "https://example.com/news": { "itemSelector": "article.news-card", "titleSelector": "h3", "dateSelector": "time" } }`. Tylko odpowiedzi HTML ze zwykłego pobierania; strona, na której selektory nic nie znajdą, idzie dalej do pozostałych parserów (z ostrzeżeniem w logu). Złe selektory i nieznane klucze dają ostrzeżenia w konfiguracji. Strony pobrane przez Scrapling używają `htmlParseOptions` (sekcja 9.5). Bez tego ustawienia nic się nie zmienia. |
| `JsonLists` | obiekt: początek URL → `{ "items": "…", "title": "…", "link": "…", "text": "…", "date": "…", "image": "…", "author": "…", "id": "…", "categories": "…", "starts": "…", "until": "…", "watch": "…", "maxItems": 2000 }` | brak | Odpowiedź JSON dowolnego API czytana jak feed, dla URL-i zaczynających się od podanego początku (wygrywa najdłuższy pasujący). Zwykłe nazwy (`title`, `url`, `published_at`, …) XFeeder czyta sam; to ustawienie mówi, gdzie co jest, gdy API nazywa to inaczej albo trzyma głębiej. Wartość to ścieżka: nazwy i numery z kropkami (`mission.description`, `images.0.url`, `-1` to ostatni na liście), nazwa na liście oznacza każdy jej element (`tags.name`), `\|` pierwszą, która coś ma (`url\|story_url`), a `/` na początku to, co stoi obok listy (`/currency`). Z `{…}` w środku jest to tekst ze ścieżkami: `"title": "{title}, {price.final}"`. Lista wartości jest czytana do pierwszej, która coś mówi. `items` to ścieżka listy (bez niej lista jest całą odpowiedzią albo cała odpowiedź jest jednym wpisem); gdy wpisy są w obiekcie, `{@key}` to nazwa każdego. Wymagany jest tylko `title`. W `text`, który może mieć HTML, linia (do `<br>`), w której nic się nie znalazło, jest pomijana; adres bez którejś części nie powstaje. `id` mówi, co czyni wpis nowym (inaczej robi to link). `watch` to coś, co się w nim zmienia, cena, stan, data: gdy jest inne niż przy ostatnim sprawdzeniu, wpis przychodzi znowu i mówi, ile było („**Było:** 100 zł”). `starts` i `until` widać jako „🗓️ Kiedy”, w czasie czytającego. Pusta lista jest odpowiedzią; brak listy daje ostrzeżenie. Część API XFeeder zna i wystarcza ich adres. Te i gotowe przykłady: [json-lists.pl.md](json-lists.pl.md) |
| `FindFeeds` | `true` / `false` | `true` | Strona internetowa w `RSS` prowadzi do swojego feedu. Feed jest zapamiętany (w pliku stanu feedów) i czytany sam, z własnym `ETag`/`Last-Modified`; o stronę XFeeder pyta znowu raz na dobę albo gdy feedu już nie ma. Na stronie, która nie wskazuje feedu i nie ma wpisów, XFeeder go szuka (zobacz *Strona serwisu* w tabeli źródeł); log mówi, co znalazł, a dashboard pokazuje to na stronie feedu. Bez szukania: strony z własnym parserem, z `HtmlLists` albo `HtmlFallback`. `false` = strona jest pobierana przy każdym sprawdzeniu i czytany jest tylko feed wskazany w jej `<head>`, jak dotąd (strony `@nazwa` YouTube: raz na start). Drugie sprawdzenie 100 stron głównych: dotąd 200 odpowiedzi i 53,9 MB, teraz 100 odpowiedzi (z tego 72 to 304) i 3,9 MB. |
| `PageLists` | `true` / `false` | `true` | Strona, która nie podaje feedu (i wcześniej do żadnego nie prowadziła), ale mówi wyszukiwarkom, co pokazuje, jest czytana właśnie z tego: cena produktu, lista ogłoszeń, mieszkań, towarów, wydarzeń ([prices.pl.md](prices.pl.md)). Przed szukaniem `FindFeeds`, a na stronie głównej serwisu i blogu dopiero po nim. Dwa ogłoszenia z tym samym tytułem to dwa ogłoszenia (`MovedEntries` ich nie rusza), a to, które pojawia się na końcu długiej listy, liczy się jako widziane: przesunęło się z następnej strony. Strona, która nic nie mówi i nie ma feedu, jest czytana po linkach ([pages.pl.md](pages.pl.md)). `false` = takie strony nic nie dają, jak dotąd. |
| `HtmlFallback` | `true` / lista tekstów | wył. | Strona WWW bez feedu (i bez wskazanego feedu) staje się jednym wpisem: tytuł, opis i obrazek. `true` = każda taka strona, lista = tylko adresy zawierające jeden z tekstów. Domyślnie wyłączone, więc ściana logowania, zaparkowana domena ani strona błędu z kodem 200 nie trafią do posta. |
| `SteamPics` | obiekt | brak | Ustawienia źródeł `steampics://`, patrz [niżej](#settingssteampics). |
| `FirstRunSend`          | liczba ≥ 0       | `0`       | Domyślna wartość `FirstRunSend` dla kanałów (patrz [2.2](#22-parametry-kanału)). `0` = przy nowym feedzie nic nie wysyłaj, tylko zapamiętaj obecne wpisy. |
| `Diagnostics`           | `true` lub obiekt | wyłączone | Rejestrator diagnostyki, patrz niżej. **Wymaga restartu.** |

### `Settings.Diagnostics`

Zapisuje każde zdarzenie i każdą linię logu (bez tokenów i adresów webhooków) do
`diagnostics/events-RRRR-MM-DD.txt`, a co kilkanaście minut tworzy raport
`diagnostics/summary-RRRR-MM-DD.md`. Raport pokazuje opóźnienie od publikacji do Discorda,
najwolniejsze feedy i wskazówki, co przyspieszyć.

| Parametr         | Domyślnie       | Co robi |
|------------------|-----------------|---------|
| `Enabled`        | `true`          | Włącza rejestrator (gdy sekcja istnieje). |
| `Dir`            | `diagnostics`   | Folder na pliki (względny = obok `config.json`). |
| `SummaryMinutes` | `15`            | Co ile minut odświeżać raport (1–1440). |
| `RetentionDays`  | `14`            | Ile dni trzymać pliki (1–365). Starsze są usuwane. |
| `MaxFileMB`      | `256`           | Maksymalny rozmiar pliku zdarzeń na dzień. Po przekroczeniu zdarzenia są już tylko liczone w raporcie. `0` = bez limitu (pliki starsze niż `RetentionDays` i tak są usuwane). |

```json
"Settings": {
  "Logs": false,
  "MaxConcurrentChannels": 2,
  "FirstRunSend": 1,
  "Diagnostics": { "Enabled": true, "RetentionDays": 30, "MaxFileMB": 512, "SummaryMinutes": 15 }
}
```

Krócej: `"Diagnostics": true` (same wartości domyślne). Na produkcji przy 10 kanałach
zajmuje około 3 MB dziennie.

### `Settings.SteamPics`

Ustawienia źródeł `steampics://`: buildy, gałęzie i zmiany gier na Steamie. XFeeder pyta samego
Steama, zalogowany anonimowo, tak jak robi to SteamDB: po HTTPS (przez `Proxy`, jeśli jest), bez
innego programu i bez konta. Wszystkie gry z configu to jedno pytanie i około sekundy.

| Parametr         | Domyślnie       | Co robi |
|------------------|-----------------|---------|
| `Direct` | patrz obok | `true`: pytany jest sam Steam. `false`: tylko [SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD), jak w starszych wersjach. Bez ustawienia: SteamCMD tam, gdzie jest zainstalowany (albo wskazuje go `Command`), sam Steam tam, gdzie go nie ma albo gdy SteamCMD zawiedzie. Oba pokazują to samo, więc zmiana niczego nie wysyła. |
| `Live` | `false` | `true`: XFeeder zostaje połączony i co ~10 s pyta Steama, co się zmieniło. Nowy build jest wysyłany kilka sekund po tym, jak ma go Steam, a Steam jest pytany tylko o gry, które się zmieniły. Po zerwaniu połączenie wraca i idzie dalej od miejsca, w którym było: Steam pamięta zmiany z trzech do czterech godzin, po dłuższej przerwie pytanie idzie o każdą grę. Włączanie i wyłączanie działa bez restartu. Przy SteamCMD zmiana od razu uruchamia przebieg. |
| `LiveMinSeconds` | `0`, przy SteamCMD `120` | Najkrótszy odstęp między dwoma sprawdzeniami trybu na żywo; zmiany pomiędzy nimi przychodzą z następnym. |
| `MinIntervalMinutes` | `10` | Bez trybu na żywo: jak często najwyżej pytany jest Steam. |
| `IgnoreBranches` | `^dprp?$` | Gałęzie, które nie są wysyłane (regex). Domyślnie wewnętrzne gałęzie Valve; `""` = żadne. |
| `Changelists` | `false` | `true` wysyła też każdy numer zmiany bez nowego buildu i gałęzi, z nazwami tego, co się zmieniło (kategoria `Changelist`). |
| `Details` | `false` | `true` pisze w poście słowami, co jeszcze się zmieniło, tak jak strona History w SteamDB: `Reviews: 86% → 85%`, `Systems: Windows → Windows, macOS`, `Steam Deck: Playable → Verified`, `Languages added: Polish`, `Pictures: header, logo`. W poście o nowym buildzie, a z `Changelists` we własnym poście, zamiast nazw Steama (`review_percentage`). |
| `Tokens` | brak | Tokeny dostępu gier, które Steam ukrywa, `{ "1422450": "…" }`; zobacz niżej. |
| `RawLog` | `true` | Każda zmiana gry, łącznie z szumem, trafia do `steam_pics.changes.jsonl` obok `cache.json`; zanim przekroczy 20 MB, jest odkładany jako `….jsonl.1`. |
| `Command` | `/usr/games/steamcmd`, jeśli istnieje, inaczej `steamcmd` | SteamCMD. |
| `TimeoutSeconds` | `180` | Ile może trwać przebieg SteamCMD; pierwszy w ciągu dnia aktualizuje sam SteamCMD. |
| `Login`, `Password` | brak | Tylko przy SteamCMD: konto Steam zamiast anonimowego, patrz niżej. |

Stan jest w `steam_pics.json`. Gra, której od 30 dni nie ma żaden kanał, jest z niego usuwana.

**Gry, które Steam ukrywa.** O niektórych grach anonimowo pytający nie dowie się ani o buildach,
ani o gałęziach (Deadlock, Risk of Rain 2); log je wymienia. Są dwa sposoby.

*Z tokenem dostępu gry* tam, gdzie działa XFeeder, nie trzeba żadnego konta. To liczba, którą Steam
daje właścicielom gry, wszystkim tę samą, i nic nie mówi o tym, kto pyta; SteamDB dostaje ją od
ludzi, którzy uruchamiają jego [token dumper](https://github.com/SteamDatabase/SteamTokenDumper).
Twój klient Steam ma ją zapisaną. Uruchom to tam, gdzie jest zainstalowany Steam (także na Decku),
i wklej wypisaną linię do `Settings`:

```bash
xfeeder steam-tokens 1422450 632360
# "SteamPics": { "Direct": true, "Tokens": { "1422450": "…", "632360": "…" } }
```

Bez numerów szuka gier `steampics://` z `config.json`; `--steam KATALOG` wskazuje folder Steama,
gdy sam się nie znajdzie. Polecenie tylko czyta pliki klienta i nikogo o nic nie pyta. Steam co
jakiś czas daje grze nowy token: wtedy ostrzeżenie w logu mówi, że stary już nie działa, a
polecenie wypisuje nowy.

*Z konta, które ma grę,* może pytać SteamCMD (`"Direct": false` albo bez `Direct`): `"Login":
"${STEAMCMD_LOGIN}"` i `"Password": "${STEAMCMD_PASSWORD}"`, oba w `.env`. Przebiegi używają
zapamiętanej sesji SteamCMD; hasło jest używane tylko, gdy jej nie ma (pierwszy przebieg,
wygaśnięcie), z tymczasowego pliku 0600, nigdy w linii poleceń ani w logach. Steam może wtedy
poprosić o zatwierdzenie logowania w aplikacji Steam Mobile: log o tym mówi. Sam SteamCMD czeka
tylko około minuty (`ERROR (Timeout)` po ~68 s, sprawdzone 26.11.2026), więc zatwierdź od razu. Gdy
logowanie się nie uda (złe hasło, brak zatwierdzenia na czas, kod mailem), w logu jest ostrzeżenie,
a przez 6 godzin używany jest tryb anonimowy, także po restarcie, żeby Steam nie był pytany w
kółko; błąd sieci ani limit zapytań nigdy nie wysyła hasła. Dashboard nigdy nie pokazuje ani nie
zmienia `STEAMCMD_PASSWORD`. Bez `Password` zaloguj się raz ręcznie (`steamcmd +login NAZWA`).
Bezpieczniej użyć osobnego konta Steam dla bota niż własnego.

Gra odczytana pierwszy raz innym sposobem jest porównywana od tej chwili, więc zmiana sposobu
niczego nie wysyła.

## 5. `Telegram`

Sekcja `Telegram` w głównym configu to ustawienia wspólne. Kanał może je uzupełnić albo
nadpisać swoim obiektem `Telegram`.

> **Uwaga:** jeśli główna sekcja ma `BotToken` i `ChatID`, **każdy kanał** wysyła też na
> Telegram. Żeby jakiś kanał tego nie robił, daj mu `"Telegram": { "Enabled": false }`.

| Parametr                | Typ              | Domyślnie | Co robi |
|-------------------------|------------------|-----------|---------|
| `Enabled`               | `true` / `false` | `true`    | Włącza Telegram. |
| `ApiUrl`                | URL              | `https://api.telegram.org` | Inny adres Bot API: [własny serwer](https://github.com/tdlib/telegram-bot-api) albo pośrednik tam, gdzie `api.telegram.org` jest zablokowany. Z każdym zapytaniem dostaje token bota, więc tylko taki, któremu ufasz. |
| `BotToken`              | tekst            | –         | Token bota z @BotFather. **Wymagany.** |
| `ChatID`                | tekst / liczba   | –         | ID czatu (`-100…` dla grup i kanałów) albo `@nazwa_kanału`. **Wymagany.** |
| `MessageThreadID`       | liczba / `null`  | –         | ID tematu (wątku) w grupie z tematami. |
| `DisableWebPagePreview` | `true` / `false` | `false`   | Wyłącza podgląd linku pod wiadomością. |
| `SendPhoto`             | `true` / `false` | `true`    | Wpis z obrazkiem idzie jako zdjęcie z podpisem (do 1024 znaków). Gdy Telegram odrzuci obrazek, idzie zwykła wiadomość. |
| `TimeoutMs`             | liczba (ms)      | `60000`   | Jak długo jedno zapytanie do Telegrama czeka na odpowiedź. Telegram pobiera obrazek, zanim odpowie; wcześniejsza rezygnacja może zostawić post, którego nikt nie potwierdził (`Settings.RetryUnconfirmed`). |
| `LongPosts`             | `true` / `false` | `false`   | Telegram dostaje tekst posta, który pokazuje Discord (`contentText`, do około 4000 znaków, ze źródeł `Settings.PostText` i z `FullText`), z linkami, pogrubieniem, kodem i cytatami, zamiast krótkiego zwykłego tekstu (najwyżej 2600 znaków), w tylu wiadomościach, ile trzeba, mniej więcej jedna na sekundę. `Template.Telegram` kanału ma pierwszeństwo. Tylko wtedy, gdy ten tekst jest dłuższy od tego, co pokazuje zwykła wiadomość (tytuł i skrót): krótszy post zostaje jedną zwykłą wiadomością, ze zdjęciem. Pierwsza wiadomość pokazuje podgląd artykułu (`link`), nie pierwszego linku w tekście (`DisableWebPagePreview` wyłącza podglądy). Wpis liczy się jako wysłany po pierwszej wiadomości; dalsza część, która się nie wyśle, trafia do logu i nie idzie drugi raz. Długi post idzie jako tekst, bez `SendPhoto`. |
| `MediaGroups`           | `true` / `false` | `false`   | Wpis z kilkoma obrazkami (tymi, które pokazuje galeria na Discordzie: pozostałe obrazki posta z Bluesky, obrazki dołączone do wiadomości z Discorda; najwyżej 10) idzie jako jeden album, a tekst jest podpisem pierwszego obrazka. Tylko wtedy, gdy tekst mieści się w podpisie (1024 znaki), inaczej idzie zwykła wiadomość; wymaga `SendPhoto`. Gdy Telegram odrzuci obrazek z albumu, zamiast albumu idzie zwykła wiadomość z jednym zdjęciem. |

Pusty `BotToken` lub `ChatID` w kanale (`""`) oznacza „użyj wartości z głównej sekcji”.

```json
"Telegram": {
  "BotToken": "${TELEGRAM_BOT_TOKEN}",
  "ChatID": "${TELEGRAM_CHAT_ID}"
},
"channels2": {
  "dev": {
    "Webhook": "${DISCORD_WEBHOOK_DEV}",
    "Telegram": { "ChatID": "${TELEGRAM_CHAT_ID_DEV}", "MessageThreadID": 12 },
    "RSS": ["https://github.com/user/repo/commits/main.atom"]
  },
  "tylkoDiscord": {
    "Webhook": "${DISCORD_WEBHOOK_MAIN}",
    "Telegram": { "Enabled": false },
    "RSS": ["https://example.com/feed"]
  }
}
```

## 6. `Auth` i kanał Discorda jako źródło

Kanał może czytać wiadomości z kanału Discorda (zamiast feedu) i przekazywać je na webhook
albo Telegram. Do odczytu potrzebny jest **token konta użytkownika** Discorda.

> Używanie tokenu konta użytkownika przez program jest niezgodne z regulaminem Discorda
> i grozi blokadą konta. Używasz na własne ryzyko.

`Auth` to wspólne dane logowania dla wszystkich kanałów-źródeł:

| Parametr             | Co robi |
|----------------------|---------|
| `Token`              | Token konta użytkownika. Wymagany (tu albo w `Discord.Token` kanału). |
| `x-super-properties` | Nagłówek przeglądarki Discorda (opcjonalnie, wygląda bardziej jak zwykły klient). |
| `cookie`             | Ciasteczka przeglądarki (opcjonalnie). |
| `GitHubToken`        | Token do API GitHuba, patrz [6.1](#61-github-api-jako-źródło-authgithubtoken). |

Obiekt `Discord` w kanale:

| Parametr                        | Domyślnie | Co robi |
|---------------------------------|-----------|---------|
| `ChannelIDs` (lista) lub `ChannelID` | –    | Kanały Discorda do czytania. **Wymagane.** To nie jest ID serwera. |
| `GuildID`                       | –         | ID serwera (dla linków do wiadomości). |
| `Limit`                         | `50`      | Ile ostatnich wiadomości pobierać z każdego kanału. |
| `Timeout`                       | `15000`   | Limit czasu zapytania (ms). |
| `Webhook`, `Thread`             | z kanału  | Inny cel tylko dla wiadomości z Discorda. |
| `Token`, `cookie`, `x-super-properties` | z `Auth` | Nadpisanie danych logowania dla tego kanału. |

```json
"Auth": { "Token": "${DISCORD_AUTH_TOKEN}" },
"channels3": {
  "ogloszenia": {
    "Webhook": "${DISCORD_WEBHOOK_MAIN}",
    "Discord": { "GuildID": "1008460463148900373", "ChannelIDs": ["1405113384818708500"], "Limit": 20 }
  }
}
```

### 6.1 GitHub API jako źródło (`Auth.GitHubToken`)

Feedy Atom na github.com dają commity jednej gałęzi (i są aktualne), ale feed aktywności
konta (`github.com/LOGIN.atom`) bierze dane z „events” GitHuba, które potrafią być
**kilka dni do tyłu**. API GitHuba daje bez opóźnienia to, czego feedy nie mają. Adres API
wpisujesz jak zwykły feed:

| Adres | Co wysyła |
|-------|-----------|
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/commits?sha=GAŁĄŹ` | commity (też z prywatnych repo) |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/issues?state=all&sort=created` | issue i pull requesty |
| `https://api.github.com/user/issues?filter=all&state=all&sort=created` | issue i PR ze wszystkich Twoich repo (wymaga tokena) |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/pulls?state=all&sort=created&direction=desc` | tylko pull requesty |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/releases` | wydania (bez szkiców) |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/branches` | nowe gałęzie |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/tags` | nowe tagi |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/comments` | komentarze pod commitami, najnowsze (dwa zapytania na sprawdzenie). [Trackery SteamDB](https://github.com/SteamTracking) mają taki komentarz pod każdym nowym buildem CS2, Doty 2 i Deadlocka, napisany przez AI: wszystko, co zmieniło się w plikach gry, zwykłymi słowami (po angielsku). Pierwsze zdanie jest tytułem posta. `https://api.github.com/repos/SteamTracking/GameTracking-CS2/comments`, `…/GameTracking-Dota2/…`, `…/GameTracking-Deadlock/…` |
| `https://api.github.com/repos/WŁAŚCICIEL/REPO/events?per_page=100` | co się działo w repozytorium, w jednym feedzie: komentarze pod commitami, nowe issue, wydania, tagi, gałęzie, strony wiki; bez pushy, gwiazdek i forków. GitHub dodaje zdarzenia z opóźnieniem do kilku godzin |

To, co ktoś napisał w Markdownie, wygląda w poście jak na GitHubie: nagłówki, listy, tabele,
obrazki, `#123` jako link.

```json
"Auth": { "GitHubToken": "${GITHUB_TOKEN}" }
```

Token (w `.env`: `GITHUB_TOKEN=...`) jest wysyłany **tylko** do api.github.com. Daje limit
5000 zapytań na godzinę zamiast 60 oraz dostęp do prywatnych repo. XFeeder wyłącznie czyta
(GET), więc wystarczy token fine-grained z uprawnieniami *Read-only* (Contents, Issues,
Pull requests, Metadata). Z tokenem niezmienione odpowiedzi (HTTP 304) nie zużywają limitu,
bez tokena zużywają. Token jest maskowany w logach. Bez tokena publiczne repo też działają,
w granicach 60 zapytań/h: 13 adresów API sprawdzanych co 30 minut zużywa już 26 z nich. Gdy
limit się skończy (albo GitHub poprosi o zwolnienie), XFeeder nie wysyła żadnego zapytania do
API aż do czasu resetu podanego przez GitHuba, dla wszystkich adresów API naraz, a ostrzeżenie
zapisuje raz na godzinę.

Nie dodawaj commitów z API dla gałęzi, która ma już feed Atom z commitami w tym samym
kanale: historia jest zapisywana osobno dla każdego adresu feedu, więc ten sam commit
poszedłby dwa razy.

## 7. `Proxy`

| Parametr  | Domyślnie | Co robi |
|-----------|-----------|---------|
| `Enabled` | `false`   | Kieruje zapytania HTTP XFeedera przez proxy: feedy, posty na Discorda, Telegrama i webhooki. |
| `Url`     | –         | Adres proxy HTTP: `http://host:port` albo `https://host:port`, także z `user:hasło@`. SOCKS nie jest obsługiwany. Usługi na tej samej maszynie (`localhost`, `127.0.0.0/8`, `::1`) są pytane bezpośrednio. |
| `Content` | `false`   | Adresy z treści feedów są pytane bezpośrednio z tej maszyny: strony artykułów (`FullText`, `OgImage`), sprawdzanie obrazków i feed, który wskazuje strona. Dzięki temu pytany jest dokładnie ten adres, który sprawdzono jako publiczny. `true` wysyła przez proxy także je: dla maszyny, która nie ma pokazywać swojego adresu albo której adres strony odrzucają. Proxy samo zamienia nazwy na adresy, więc XFeeder najpierw sprawdza każdą nazwę tutaj, przekierowania też, i pyta tylko o publiczne; maszyna musi mieć działający DNS. Zanim proxy sprawdzi nazwę, może ona wskazywać już gdzie indziej, więc podawaj tu tylko proxy, które nie wpuszcza nikogo do własnej sieci. |

```json
"Proxy": { "Enabled": true, "Url": "http://127.0.0.1:8080", "Content": true }
```

Przeglądarka Scraplinga ma osobne ustawienie: `proxy` w opcjach Scraplinga.

## 8. `network`: limity i czasy

Sekcja jest opcjonalna, a wartości domyślne są dobre dla serwera. Nieznany klucz albo wartość
spoza zakresu to **błąd** configu, który zgłosi `--check-config`.

| Parametr | Domyślnie | Zakres | Co robi |
|----------|-----------|--------|---------|
| `bandwidthProfile` | `unlimited` | `potato`, `low`, `medium`, `high`, `very-high`, `unlimited`, `custom` | Limit pobierania: potato 10 kbit/s, low 2 Mbit/s, medium 10, high 50, very-high 100 Mbit/s. |
| `downloadLimitMbps` | – | > 0 | Limit pobierania w Mbit/s. Tylko z `custom`. |
| `uploadLimitMbps` | – | > 0 | Limit wysyłania w Mbit/s. Tylko z `custom`. |
| `networkFriendlyMode` | `false` | – | Oszczędny tryb: domyślnie najwyżej 2 zapytania HTTP i 1 przeglądarka naraz. |
| `maxConcurrentRequests` | bez limitu | 1–10000 | Ile zapytań HTTP naraz. |
| `maxConcurrentScraplingRequests` | bez limitu | 1–10000 | Ile pobrań przeglądarką naraz. |
| `scraplingResourceSaving` | `true` | – | Przeglądarka nie ładuje obrazków ani czcionek (nie dotyczy rozwiązywania Cloudflare). |
| `setupTimeoutMs` | `15000` | 0–… | Limit czasu nawiązania połączenia. |
| `idleTimeoutMs` | `15000` | 0–… | Ile może trwać cisza w trakcie pobierania. |
| `requestDeadlineMs` | 120000 | 1–… | Twardy limit czasu całego zapytania, razem z ponowieniami. |
| `shutdownGraceMs` | `5000` | 0–60000 | Ile czasu przy zamykaniu dać trwającym zadaniom. |
| `outboundPolicy` | `unrestricted` | `unrestricted`, `public-only` | `public-only` blokuje adresy prywatne i lokalne (np. `127.0.0.1`, `192.168.…`) oraz wyłącza Scrapling; przekierowania działają tylko na adresy publiczne (najwyżej 10). Niezależnie od tego ustawienia adresy pochodzące z treści feedów (feed wskazany przez stronę, strony artykułów, sprawdzanie obrazków) zawsze są tylko publiczne i bez przeglądarki. |
| `maxResponseBytes` | 16777216 (16 MiB) | 1–268435456 | Maksymalny rozmiar odpowiedzi po rozpakowaniu. |
| `maxFeedEntries` | `10000` | 0–10000000 | Ile wpisów feedu jest czytanych; z dłuższego pierwsze i ostatnie 5000. Odpowiedź, która ma ponad sto razy tyle elementów lub wartości, nie jest czytana wcale. Dzięki temu zepsuta albo złośliwa strona nie zapcha pamięci. `0`: bez limitu. |

```json
"network": { "networkFriendlyMode": true, "requestDeadlineMs": 60000 }
```

## 9. `Scrapling`: przeglądarka dla stron, które blokują boty

Niektóre strony (np. za Cloudflare) odrzucają zwykłe zapytania. Scrapling pobiera je
prawdziwą przeglądarką (Chromium). **Wymaga** Pythona i Scraplinga zainstalowanych w
`scrapling/.venv` (instrukcja w [`scrapling/README.pl.md`](../scrapling/README.pl.md)). Przeglądarka
jest dużo wolniejsza (10–30 s na stronę zamiast ułamka sekundy) i zużywa kilkaset MB RAM,
więc warto jej używać tylko tam, gdzie to konieczne.

### 9.1 Kiedy XFeeder używa przeglądarki

| Ustawienie | Efekt |
|------------|-------|
| `Enabled: false` | Nigdy. |
| `PerUrlConfig["adres"].enabled: true` | Zawsze dla tego adresu. |
| `PerUrlConfig["adres"].fallback: true` | Dla tego adresu najpierw zwykłe zapytanie; przeglądarka tylko, gdy strona zablokuje. **Polecane.** |
| `AutoFallback: true` | Jak `fallback`, ale dla **wszystkich** feedów. |
| `ForceGlobal: true` | Zawsze dla wszystkich feedów (bardzo wolne). |
| `PerUrlConfig["adres"].enabled: false` | Nigdy dla tego adresu, mimo ustawień globalnych. |

„Strona zablokowała” oznacza kod z `FallbackStatusCodes` (domyślnie 403, 429, 503) albo
wykrytą stronę anty-bot (patrz `AntiBot`).

Przykład z produkcji: boop.pl zawsze blokuje, a gry-wideo.pl działa bez przeglądarki
(0,3 s zamiast 10,5 s), ale ma przeglądarkę w zapasie:

```json
"Scrapling": {
  "Enabled": true,
  "AutoFallback": false,
  "PerUrlConfig": {
    "https://boop.pl/rss": { "enabled": true, "mode": "stealthy-fetch" },
    "https://gry-wideo.pl/rss": { "fallback": true, "mode": "stealthy-fetch", "wait": 8000, "networkIdle": true }
  }
}
```

### 9.2 Parametry główne

| Parametr | Domyślnie | Co robi |
|----------|-----------|---------|
| `Enabled` | `true` | Włącza Scrapling (działa tylko, gdy jest zainstalowany w `scrapling/.venv`). |
| `AutoFallback` | `true` | Przeglądarka dla każdego zablokowanego feedu. |
| `ForceGlobal` | `false` | Przeglądarka dla każdego feedu. |
| `FallbackStatusCodes` | `[403, 429, 503]` | Kody HTTP oznaczające blokadę. |
| `ReuseClearance` | `false` | **Tymczasowe, do wyłączenia.** Po przejściu Cloudflare przez przeglądarkę zapisuje ciasteczka strony (`cf_clearance`) i User-Agenta przeglądarki w `clearance.json` (obok `config.json`, uprawnienia 0600, nie trafia do gita). Kolejne sprawdzenia tej strony idą najpierw zwykłym HTTP z tym ciasteczkiem (boop.pl: 8–11 ms zamiast 26 s). Gdy strona je odrzuci, wpis jest kasowany i działa przeglądarka jak dotąd. `false` lub brak = stary system; plik `clearance.json` można wtedy usunąć. |
| `AntiBot` | – | Rozpoznawanie stron anty-bot, patrz 9.4. |
| `DefaultOptions` | – | Opcje pobierania dla wszystkich adresów, patrz 9.3. |
| `PerUrlConfig` | – | Ustawienia dla konkretnych adresów (adres musi być **identyczny** jak w kanale). Te same opcje co w `DefaultOptions` oraz `enabled`, `fallback`, `antiBot`, `htmlParseOptions`. |

### 9.3 Opcje pobierania (`DefaultOptions` i `PerUrlConfig`)

Tryby (`mode`):

| Tryb | Co robi | Szybkość |
|------|---------|----------|
| `get` | Zapytanie HTTP udające przeglądarkę, bez uruchamiania przeglądarki. | szybki |
| `fetch` | Przeglądarka. | wolny |
| `stealthy-fetch` | Przeglądarka z ukrywaniem automatyzacji; domyślnie rozwiązuje Cloudflare. | najwolniejszy, najskuteczniejszy |

Jeśli tryb zawiedzie, próbowane są kolejne z `AntiBot.ModeOrder` (najwyżej `MaxAttempts`).

Najważniejsze opcje przeglądarki (`fetch`, `stealthy-fetch`):

| Opcja | Domyślnie | Co robi |
|-------|-----------|---------|
| `solveCloudflare` | `true` w `stealthy-fetch` | Rozwiązuje wyzwanie Cloudflare (Turnstile). Wydłuża limit czasu do co najmniej 60 s. |
| `timeoutMs` | `30000` | Limit czasu ładowania strony. |
| `wait` | `0` | Ile ms poczekać po załadowaniu (np. `8000`, gdy treść pojawia się z opóźnieniem). |
| `networkIdle` | `false` | Czekaj, aż strona przestanie pobierać dane. |
| `waitSelector` | – | Czekaj na element CSS, np. `".content-ready"`. |
| `headless` | `true` | Przeglądarka bez okna. |
| `disableResources` | zależnie od `scraplingResourceSaving` | Nie ładuj obrazków, czcionek i podobnych zasobów (szybciej, ale może zepsuć Cloudflare). |
| `blockAds` | `false` | Blokuj reklamy. |
| `blockWebrtc`, `hideCanvas`, `allowWebgl` | – | Dodatkowe ukrywanie odcisku przeglądarki. |
| `realChrome` | `false` | Użyj zainstalowanego Chrome zamiast Chromium. |
| `locale` | – | Język przeglądarki, np. `"pl-PL"`. |
| `proxy` | – | Proxy dla przeglądarki. |
| `extraHeaders` | – | Dodatkowe nagłówki, np. `{"Accept-Language": "pl"}`. |
| `cookies` | – | Ciasteczka startowe. |
| `dnsOverHttps` | `false` | DNS przez HTTPS. |
| `maxPages` | – | Ile kart może mieć sesja przeglądarki. |

Opcje trybu `get`: `headers`, `timeoutSeconds` (domyślnie 30), `followRedirects` (`true`),
`verify` (`true`), `impersonate` (np. `"chrome"`), `stealthyHeaders` (`true`), `proxy`.

### 9.4 `AntiBot`: rozpoznawanie stron blokujących

Można je ustawić globalnie (`Scrapling.AntiBot`) albo dla adresu (`PerUrlConfig[…].antiBot`).

| Parametr | Domyślnie | Co robi |
|----------|-----------|---------|
| `Enabled` | `true` | Wykrywanie stron anty-bot. |
| `StatusCodes` | `[403, 429, 503]` | Kody uznawane za blokadę. |
| `HeaderKeys` | – | Nagłówki zdradzające ochronę (np. `cf-mitigated`). |
| `BodySignatures` / `TitleSignatures` | – | Teksty w treści / tytule strony wyzwania (np. „just a moment”). |
| `TreatCloudflareAsSignal` | `true` | Odpowiedź z serwera Cloudflare liczy się jako sygnał blokady. |
| `MinBodyBytes` | `0` | Podejrzanie mała odpowiedź (przy innych sygnałach) = blokada. |
| `MinConfidence` | `40` | Próg pewności (0–100), od którego strona jest uznana za blokadę. |
| `PreferStealthOnSignals` | `true` | Przy wykrytej blokadzie zacznij od `stealthy-fetch`. |
| `ModeOrder` | `["get", "fetch", "stealthy-fetch"]` | Kolejność trybów przy kolejnych próbach. |
| `MaxAttempts` | `3` | Ile trybów najwyżej spróbować. |
| `LogDecisions` | `false` | Wypisuj w logu, dlaczego strona została uznana za zablokowaną. |

### 9.5 `htmlParseOptions`: strona bez feedu

Gdy przeglądarka zwróci zwykłą stronę HTML, wpisy są z niej wycinane selektorami CSS:

| Opcja | Domyślnie |
|-------|-----------|
| `itemSelector` | `article, .post, .entry, li` |
| `titleSelector` | `h1, h2, h3, .title, .entry-title` |
| `linkSelector` | `a[href]` |
| `dateSelector` | `time[datetime], time, .date, .published` |
| `authorSelector` | `.author, [rel='author']` |

```json
"PerUrlConfig": {
  "https://example.com/news": {
    "enabled": true,
    "mode": "fetch",
    "htmlParseOptions": { "itemSelector": ".news-item", "titleSelector": "h3", "linkSelector": "a.more" }
  }
}
```

## 10. `Solver`: FlareSolverr / Byparr

Alternatywa dla Scraplinga: zewnętrzna usługa z API FlareSolverr (FlareSolverr, Byparr,
TRAWL), uruchomiona osobno (zwykle w Dockerze).

| Parametr | Domyślnie | Co robi |
|----------|-----------|---------|
| `Enabled` | `true` (gdy sekcja istnieje) | Włącza solver. |
| `Url` | – | Adres usługi, np. `http://127.0.0.1:8191`. **Wymagany.** |
| `Feeds` | – | Feedy pobierane zawsze przez solver. |
| `Auto` | `false` | Inne feedy idą przez solver, gdy zwykłe zapytanie zostanie zablokowane. |
| `OnStatus` | `[403, 503]` | Kody HTTP uruchamiające `Auto`. |
| `MaxTimeoutMs` | `60000` | Ile solver może pracować nad jedną stroną. |

```json
"Solver": { "Url": "http://127.0.0.1:8191", "Feeds": ["https://boop.pl/rss"], "Auto": false }
```

## 11. Polecenia i zmienne środowiskowe

```
xfeeder [run] [--dry-run] [--once] [--check-config] [--debug-expert]
              [--config ŚCIEŻKA] [--cache ŚCIEŻKA]
xfeeder dashboard [--data-dir FOLDER]
xfeeder health [--config ŚCIEŻKA]
xfeeder preview <URL>... [--profile NAZWA] [--items N] [--pages] [--bench N] [--json]
xfeeder preview --channel NAZWA [URL]... [--saved] [--items N]
xfeeder rerender [--channel NAZWA] [--hours N] [--limit N] [--apply]
xfeeder steam-tokens [APPID]... [--steam KATALOG]
xfeeder --version | --help
```

| Opcja | Co robi |
|-------|---------|
| `--check-config` | Wczytuje i sprawdza config, wypisuje liczbę kanałów i wszystkie problemy, które pokazałby panel (sekcje, które się nie wykonają, ustawienia, które nic nie robią), kończy. |
| `--dry-run` | Pobiera wszystko i pokazuje, co by wysłał; nic nie wysyła i nie zapisuje. |
| `--once` | Jeden obieg wszystkich kanałów, po `Settings.MaxConcurrentChannels` naraz, i koniec. **Wysyła naprawdę**, chyba że razem z `--dry-run`. |
| `--debug-expert` | Szczegółowe zdarzenia techniczne w logu (sekrety są ukryte). |
| `--config`, `--cache` | Inne położenie `config.json` i `cache.json` (domyślnie bieżący folder). |
| `preview <URL>` | Pokazuje, co XFeeder odczyta z feedu (tytuł, autor, data, obrazek, link, tekst) i ile trwa pobranie, parsowanie i sprawdzenie obrazka. Nic nie wysyła i nie zapisuje; używa Scraplinga, solvera i proxy z `config.json`. Mówi też, kiedy `FullText` albo `OgImage` dałyby pełniejsze posty z tego feedu; `--pages` pokazuje wpisy z oboma. `--bench 10` mierzy 10 razy (min/mediana/p95/max), `--profile news` sprawdza wszystkie feedy profilu, `--json` daje wynik dla skryptów. |
| `preview --channel NAZWA` | Które wpisy z feedów kanału przepuszczają jego [`Filters`](#23-filters-filtrowanie-wpisów), co zatrzymuje pozostałe i co usuwa jego [`Replace`](#26-replace-co-strona-dopisuje-do-każdego-posta). Z adresami: z tych zamiast feedów kanału; z `--saved`: z wpisów, które zapisał worker, bez pytania kogokolwiek. Z `--json --payload`: posty, które kanał z nich robi, tak jak dostaje je Discord. |
| `rerender` | Przebudowuje wysłane już posty Discorda w aktualnym wyglądzie, edytując wiadomości przez ich webhook (nic nowego nie wysyła). Korzysta z `sent.json` (obok `cache.json`, zapisywany od tej wersji: ID wiadomości i treść wpisu, bez adresów webhooków), więc starsze posty zostają bez zmian, tak samo posty z wiadomości Discorda (adresy ich obrazków wygasają). Bez `--apply` tylko wypisuje, co by zmienił. `--channel channels11#11` ogranicza do kanału, `--hours 24` do ostatnich godzin, `--limit` (50) do najnowszych postów. |
| `steam-tokens` | Wypisuje tokeny dostępu gier, które Steam ukrywa, z plików klienta Steam na tej maszynie, do [`Settings.SteamPics.Tokens`](#settingssteampics). |
| `health` | Mówi w jednym wierszu, czy worker tego `config.json` działa: `ok: …` i kod wyjścia 0 albo co jest nie tak i 1 (nie ma workera, milczy od minuty, nie może zapisać stanu, sprawdzanie, w którym nic się nie dzieje). Dla Dockera (obrazy pytają co minutę), monitora albo skryptu. |
| `dashboard --data-dir` | Uruchamia panel WWW dla folderu z `config.json`. Domyślnie `http://127.0.0.1:3000`. Po angielsku albo po polsku: przełącznik EN · PL w prawym górnym rogu (zapamiętywany w ciasteczku). Steruje tylko workerem, którego sam uruchomił; worker z systemd obsługuje `systemctl`. Wszystkie strony: [przewodnik po dashboardzie](dashboard.pl.md). |

```sh
XFEEDER_DASHBOARD_PASSWORD='silne-hasło' ./xfeeder dashboard --data-dir /opt/xfeeder
```

Zmienne można ustawić w systemie albo w `.env`.

| Zmienna | Co robi |
|---------|---------|
| `XFEEDER_DRY_RUN=1` | Pobiera wszystko, ale nic nie wysyła i nie zapisuje (test). |
| `XFEEDER_RUN_ONCE=1` | Jeden obieg wszystkich kanałów i koniec. |
| `XFEEDER_DEBUG_EXPERT=1` | Jak `Settings.DebugExpert`. |
| `XFEEDER_THREADS=1` | Jeden wątek do pracy zamiast dwóch (najwięcej 16): przy 278 feedach o 3 MB mniej pamięci, tyle samo CPU. Gdy czytana jest duża strona, inne czekają na nią, a start z wieloma feedami trwa dłużej. |
| `XFEEDER_DIAGNOSTICS=1` | Włącza diagnostykę (jak `Settings.Diagnostics: true`). |
| `XFEEDER_DASHBOARD_PASSWORD` | Hasło do dashboardu. **Wymagane**, gdy dashboard słucha poza `127.0.0.1`. |
| `XFEEDER_DASHBOARD_HOST` / `_PORT` | Adres i port dashboardu (domyślnie `127.0.0.1:3000`). |
| `XFEEDER_DASHBOARD_PUBLIC_ORIGIN` | Publiczny adres dashboardu za reverse proxy, np. `https://feeds.example.com`. |
| `XFEEDER_DASHBOARD_BASE_PATH` | Ścieżka tego adresu, pod którą jest dashboard, np. `/xfeeder/dashboard`. Zobacz [dashboard.pl.md](dashboard.pl.md#pod-ścieżką-strony). |
| `XFEEDER_DASHBOARD_WORKER_CONTROL` | `off` = bez Start/Stop/Restart w dashboardzie (worker działa jako osobna usługa lub kontener). Zobacz [dashboard.pl.md](dashboard.pl.md). |
| `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` | Jak długo trwa zalogowanie (domyślnie 12 h). |
| `XFEEDER_DASHBOARD_LAYOUT` | `classic` = dashboard tylko ze stronami z sekcji Developer, taki jak przed wersją 3.2. |
| `XFEEDER_SERVICE_UNIT` | Usługa systemd, której dziennik pokazuje strona Logi w dashboardzie (domyślnie `xfeeder`). |
| `MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_` | Zmienne samego glibc, dla programu skompilowanego na tym systemie (nie dla wydań i obrazów). Bez nich XFeeder ustawia 1, 131072 i 131072, żeby pamięć wracała do systemu. |
| `XFEEDER_UPDATES` | `off` = XFeeder nie [aktualizuje się](deployment.pl.md#aktualizacja) sam, a działa program zainstalowany. `docker` (ustawione w obrazach) = to samo, a dashboard mówi, skąd wziąć nowy obraz. |
| `XFEEDER_UPDATE_REPO` | Dla forków: czyje wydania i kod biorą aktualizacje, `właściciel/nazwa` na GitHubie. Tylko ze środowiska procesu, nigdy z `.env`, które może zmienić dashboard. |

## 12. Sprawdzanie configu i częste problemy

Przed uruchomieniem:

```sh
./xfeeder --check-config            # błędy i ostrzeżenia, liczba kanałów
./xfeeder --dry-run --once          # pełny obieg bez wysyłania
```

| Komunikat / objaw | Przyczyna i rozwiązanie |
|-------------------|-------------------------|
| `missing delivery target` | Kanał nie ma `Webhook` ani pełnego Telegrama. Sprawdź też, czy zmienna `${…}` istnieje w `.env`. |
| `missing feed sources or Discord source` | Kanał nie ma `RSS`/`Feeds`/… ani `Discord`. |
| `Telegram is enabled but BotToken or ChatID is missing` | Uzupełnij oba pola albo ustaw `Telegram.Enabled: false`. |
| `cache key collision` | Dwa kanały w grupie-liście są identyczne. Nadaj jednemu `ID` albo użyj grupy z nazwami. |
| `… is there twice; only the last one counts` | Dwa kanały (albo ustawienia) mają w jednym miejscu tę samą nazwę, zwykle po skopiowaniu. JSON zachowuje ostatni; pierwszy nie jest wykonywany. Zmień nazwę jednemu. |
| `… is read nowhere: did you mean …?` | Literówka albo inna wielkość liter w nazwie ustawienia (`"webhook"`, `"TimeCheker"`). Nazwy, które niczego nie przypominają, są pomijane: mogą to być Twoje notatki. |
| `… is read nowhere: it belongs in …` | Ustawienie kanału w `Settings` albo obok grup, albo odwrotnie. |
| `write false without quotes` | `"false"` w cudzysłowach to tekst i większość przełączników bierze go za włączony. |
| `${…} is not set in .env or the environment` | Wartość zostaje pusta: literówka w jednym z dwóch miejsc albo brak linii w `.env`. |
| `is not an address` / `not the whole address of a Discord webhook` | Brakuje `https://` albo adres nie został skopiowany do końca. |
| `Invalid JSON in …` | Nie da się odczytać `config.json`; komunikat mówi, gdzie i co zrobić. Działający worker zostaje przy ostatnim dobrym configu i mówi o tym raz. |
| `Unsupported configuration section` | Nieznana sekcja (np. literówka w nazwie albo stary `Matrix`). Nic z niej nie zostanie wykonane. |
| Nowy kanał nic nie wysłał | Tak ma być: pierwsze sprawdzenie tylko zapamiętuje wpisy. Ustaw `FirstRunSend`, jeśli chcesz od razu kilka ostatnich. |
| Feed zwraca 403 | Strona blokuje boty: dodaj ją do `Scrapling.PerUrlConfig` z `"fallback": true`. |
| Wpisy przychodzą z dużym opóźnieniem | To głównie `TimeChecker`: wpis czeka średnio pół interwału. Raport diagnostyki pokazuje, które feedy można sprawdzać częściej; `Settings.AdaptivePolling` robi to automatycznie. |

Diagnostyka (`Settings.Diagnostics`) i jej raport w `diagnostics/summary-*.md` są najlepszym
miejscem, żeby sprawdzić, który feed jest wolny albo zawodzi.
