<div align="center">

# XFeeder

[English](README.md) · **Polski**

**Newsy, aktualizacje gier, commity i filmy na Discordzie i Telegramie w chwili, gdy się pojawią.**

</div>

XFeeder to jeden program działający na Twoim serwerze. Każdy kanał w `config.json` ma listę
feedów (RSS, Atom, JSON Feed, YouTube, GitHub, Steam) i miejsce, gdzie trafiają posty
(webhook Discorda, czat na Telegramie). XFeeder sprawdza każdy feed co ustalony czas,
zostawia to, co przechodzi przez filtry kanału, wysyła wpisy, których jeszcze nie wysłał,
i zapamiętuje je na dysku, więc po restarcie nic nie przychodzi drugi raz. Zmiany w `config.json` i
`.env` działają bez restartu; panel WWW pokazuje i zmienia te same ustawienia.

<div align="center">

![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange?logo=rust)
![Version](https://img.shields.io/badge/version-3.2-blue)
![License](https://img.shields.io/badge/license-MIT-green)

</div>

<table>
  <tr>
    <td align="center"><img src="docs/showcase/blogs-v2.jpg" width="260" height="411" alt="Wpisy z blogów na Discordzie"><br><sub>Blogi</sub></td>
    <td align="center"><img src="docs/showcase/github-commits-v2.jpg" width="260" height="411" alt="Commity z GitHuba na Discordzie"><br><sub>Commity z GitHuba</sub></td>
    <td align="center"><img src="docs/showcase/valve-tracker-v2.jpg" width="260" height="411" alt="Aktualizacje Valve / Counter-Strike 2 na Discordzie"><br><sub>Valve tracker</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/showcase/facepunch-tracker-v2.jpg" width="260" height="411" alt="Aktualizacje Facepunch s&amp;box na Discordzie"><br><sub>Facepunch tracker</sub></td>
    <td align="center"><img src="docs/showcase/steam-v2.jpg" width="260" height="411" alt="Ogłoszenia ze Steama na Discordzie"><br><sub>Newsy ze Steama</sub></td>
    <td align="center"><img src="docs/showcase/youtube-v2.jpg" width="260" height="411" alt="Nowe filmy z YouTube na Discordzie"><br><sub>YouTube</sub></td>
  </tr>
</table>

## Dlaczego XFeeder

- **Jeden mały plik.** Napisany w Rust: bez Node.js, nic nie trzeba instalować obok. Obrazy Dockera są opcjonalne ([docs/docker.pl.md](docs/docker.pl.md)).
- **Lekki.** Około 35 MB pamięci i 1,5 % CPU przy 10 kanałach i 32 feedach.
- **Nie wysyła dwa razy.** Co zostało wysłane, jest zapamiętane osobno dla każdego celu, także po
  awarii i restarcie; post, którego nikt nie potwierdził, liczy się jako wysłany, chyba że wolisz
  dostać go jeszcze raz (`RetryUnconfirmed`). Nowy feed nie zasypuje kanału starymi wpisami.
- **Przechodzi przez Cloudflare.** Strony blokujące boty są pobierane prawdziwą przeglądarką
  (Scrapling) albo przez FlareSolverr, i tylko wtedy, gdy faktycznie blokują.
- **Dobrze wygląda na Discordzie.** Karty z obrazkiem, autorem i datą (Components V2),
  na kanale, w wątku albo każda jako osobny post na forum; na Telegramie też ze zdjęciami.
- **Ty decydujesz, co idzie i kiedy.** Filtry na kanał (słowa albo regex, maksymalny wiek
  wpisu, najwyższa cena) i odstępy sprawdzania; powiadomienie, gdy którykolwiek z twoich feedów
  wymieni dane słowo; osobny post na każdy wpis od razu, w nocy bez dźwięku albo jedna wiadomość
  dziennie ze wszystkim, co nowe.
- **Bez restartów.** Zmiany w `config.json` i `.env` działają same.
- **Pokazuje, co jest wolne.** Diagnostyka 24/7 mierzy czas od publikacji do Discorda
  i podpowiada, co zmienić.
- **Panel WWW** na telefon i komputer: łączysz Discorda, wklejasz adres strony i gotowe. Czarny,
  lekki, bez JavaScriptu; logi, wykresy, diagnostyka i wszystkie ustawienia są za jednym
  przełącznikiem.
- **Aktualizuje się sam**, gdy naciśniesz przycisk: do najnowszego wydania albo do najnowszego kodu,
  kompilowanego na twoim serwerze. Wersja, która tam nie działa, sama się cofa
  ([docs/deployment.pl.md](docs/deployment.pl.md#aktualizacja)).

<p align="center">
  <img src="docs/showcase/dashboard-computer.png" width="600" height="375" alt="Panel na komputerze: kanały obok otwartego kanału">
  <img src="docs/showcase/dashboard-phone.png" width="173" height="375" alt="Panel na telefonie: wszystko działa, a niżej ostatnie posty">
</p>

**Źródła:** zwykle wystarczy adres strony, a XFeeder sam znajdzie jej feed: serwis, jego kategoria
albo tag, kanał YouTube lub Telegrama, gra na Steamie. Czyta RSS, Atom, JSON Feed, YouTube, GitHub
(commity, issue, pull requesty, wydania, gałęzie), Steam (newsy, buildy, przeceny, przedmioty
z Warsztatu), newsy i patch notes około pięćdziesięciu gier, sterowniki, darmowe gry (Epic, Steam,
GOG, Game Pass), wyprzedaże Steama, kto nadaje na Twitchu, nowe wersje z Arch Linuksa, AUR, Flathuba,
npm, PyPI, crates.io, Google Play i innych, nowe modele na Hugging Face, awarie gier i usług,
ostrzeżenia pogodowe, ceny i ogłoszenia oraz kanały Discorda. Pełna lista jest w
[docs/configuration.pl.md](docs/configuration.pl.md#jakie-adresy-działają-jako-feed).
**Cele:** webhooki Discorda (kanały, wątki i fora), Telegram (czaty, kanały, tematy), Slack,
Mattermost, powiadomienia na telefonie (ntfy, Gotify) i każdy adres, który przyjmuje JSON.

## Szybka instalacja

Najprościej: pobierz `XFeeder.zip` z [Releases](https://github.com/yhymid/XFeeder/releases/latest),
rozpakuj i postępuj według `Instruction.pl.md` w środku (gotowy plik dla Linuksa x86_64). Ze źródeł:

```sh
cargo build --release
cp target/release/xfeeder .
cp config.json.example config.json
cp .env.example .env                  # tu wpisujesz adresy webhooków i tokeny
./xfeeder --check-config              # sprawdzenie configu
./xfeeder --dry-run --once            # próba: pobiera wszystko, nic nie wysyła
./xfeeder                             # uruchomienie
```

Albo bez edytowania plików: `./xfeeder dashboard`, a potem otwórz `http://127.0.0.1:3000/`. Zapyta o
webhook i pierwszą stronę i włączy workera.

Najmniejszy działający `config.json`:

```json
{
  "channels": {
    "news": {
      "Webhook": "${DISCORD_WEBHOOK}",
      "RSS": ["https://example.com/feed.xml"]
    }
  }
}
```

Aktualizacja z 2.x: zostaw `config.json`, `.env` i `cache.json` i uruchom `xfeeder` w tym
samym folderze; nic nie zostanie wysłane ponownie. Z 3.2 i starszych: raz wrzuć nowy program na
miejsce starego; potem robi to **Ustawienia → Aktualizacja** w dashboardzie.

## Instalacja w Dockerze

```sh
git clone https://github.com/yhymid/XFeeder && cd XFeeder
mkdir -p data
cp config.json.example data/config.json   # potem go edytuj
cp .env.example data/.env                 # webhooki, tokeny
sudo chown -R 65532:65532 data            # obrazy działają jako UID 65532
echo 'XFEEDER_IMAGE=ghcr.io/yhymid/xfeeder:latest' > .env
docker compose pull && docker compose up -d
```

Żeby zbudować go samemu, pomiń `.env` i zamiast `pull` daj `docker compose build`.

Trzy obrazy: `slim` (~17 MB), `scrapling` (z przeglądarką dla stron za Cloudflare) i `full`
(ze SteamCMD, dla `steampics://` z kontem Steam). Szczegóły: [docs/docker.pl.md](docs/docker.pl.md).

## Omijanie Cloudflare

Każdy feed jest najpierw pobierany zwykłym zapytaniem. Dopiero gdy strona odpowie blokadą albo
stroną z wyzwaniem („Just a moment…”), XFeeder otwiera prawdziwą przeglądarkę przez
[Scrapling](scrapling/README.pl.md) albo pyta FlareSolverr, a zdobyte ciasteczko może
wykorzystać w zwykłych zapytaniach. Zmierzone na produkcji: boop.pl przez przeglądarkę to
około 26 s, z ciasteczkiem 8–11 ms. Przechodzi automatyczne sprawdzenie Cloudflare, nie
CAPTCHA, którą musi rozwiązać człowiek. Jak to działa: [docs/architecture.pl.md](docs/architecture.pl.md#jak-pobierane-są-strony-za-cloudflare);
krok po kroku: [przewodnik konfiguracji, poziom 3](docs/configuration.pl.md#poziom-3-trudny-strony-które-blokują-boty-cloudflare).

## Bez duplikatów

Każdy wpis dostaje identyfikator: klucz od źródła, a jeśli go nie ma, link bez parametrów
śledzących, guid albo skrót treści. Identyfikatory potwierdzonych wysyłek są zapisywane osobno
dla kanału i celu zaraz po każdej wysyłce, więc restart, awaria, poprawiony wpis ani link z
`?utm_source=` nie wysyłają niczego ponownie. Nowy feed nie wysyła starych wpisów albo tylko
najnowsze `FirstRunSend`. Przykłady i ograniczenia:
[docs/architecture.pl.md](docs/architecture.pl.md#jak-działa-nigdy-nie-wysyła-dwa-razy).

## Dokumentacja

| | |
|---|---|
| [Konfiguracja](docs/configuration.pl.md) | Ustawienie łatwe → średnie → trudne (Cloudflare) i opis każdej opcji |
| [Listy JSON](docs/json-lists.pl.md) | Dowolne API jako feed, z przykładami do skopiowania: starty rakiet, ceny na GOG, anti-cheaty na Linuksie, kursy walut, powietrze |
| [Strony bez feedu](docs/pages.pl.md) | Aktualności, blogi i opisy zmian serwisów, które nie mają feedu: wystarczy adres strony |
| [Ceny, ogłoszenia, mieszkania, wydarzenia](docs/prices.pl.md) | Strony bez feedu: post, gdy produkt stanieje albo znów jest, i o każdym nowym ogłoszeniu, z adresami do skopiowania |
| [Kalendarze](docs/calendars.pl.md) | Mecze, wyścigi, koncerty, spotkania, dni wolne z dowolnego `.ics`: post, gdy wydarzenie się zaczyna, godzinę wcześniej albo gdy je ogłoszą |
| [Dashboard](docs/dashboard.pl.md) | Każda strona panelu WWW, dostęp przez SSH, bezpieczeństwo; [dlaczego wygląda tak, a nie inaczej](docs/dashboard-design.pl.md) |
| [Docker](docs/docker.pl.md) | Trzy obrazy, folder danych, panel i buildy Steama w Dockerze |
| [Wdrożenie](docs/deployment.pl.md) | Budowanie na serwerze i uruchamianie przez systemd ([pliki unit](deploy/systemd)) |
| [Scrapling](scrapling/README.pl.md) | Instalacja przeglądarki dla stron blokujących boty |
| [Architektura](docs/architecture.pl.md) | Jak zorganizowany jest kod, jak XFeeder unika duplikatów, jak pobiera strony za Cloudflare |
| [Plan rozwoju](docs/roadmap.pl.md) | Co wzięto z podobnych projektów i co może dojść |
| [Badanie wersji 3.1](docs/RESEARCH_3_1_ARCHITECTURE.md) | Architektura, niezawodność wysyłki, SSRF, limity Discorda i Telegrama, Scrapling, sposób mierzenia (po angielsku) |
| [Audyt gałęzi Beta](docs/BETA_SOURCE_AUDIT_2026-12.md) | Statyczna analiza kodu Beta: błędy, luki bezpieczeństwa, niepewności i priorytety napraw |
| [Notatki o Ruście](docs/rust-notes/README.pl.md) | Czego inni nauczyli się o usługach w Ruście i co zmierzono tutaj: pamięć, CPU, async, dostarczanie, HTTP, daty, zależności, testy |
| [Lista zmian](CHANGELOG.md) | Co się zmieniło, z pomiarami (po angielsku) |

## Licencja

[MIT](LICENSE)
