# Wdrożenie

[English](deployment.md) · **Polski**

Zamiast tego z Dockerem: [docker.pl.md](docker.pl.md).

Buduj na docelowej maszynie (albo na takiej z tą samą lub starszą glibc). Plik zbudowany
na dystrybucji rolling-release może nie wystartować na starszym Ubuntu/Debianie przez
wersje symboli glibc.

## Budowanie ze źródeł

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. "$HOME/.cargo/env"
git clone https://github.com/yhymid/XFeeder.git
cd XFeeder
cargo build --release --locked
install -m 0755 target/release/xfeeder /usr/local/bin/xfeeder   # albo zostaw na miejscu
```

## Folder z danymi

Trzymaj `config.json`, `.env` i `cache.json` razem, czytelne tylko dla użytkownika
usługi (`chmod 600`). Wszystko inne XFeeder tworzy tam sam:

| Plik | Kto zapisuje | Co zawiera |
|---|---|---|
| `config.json` | Ty, dashboard | Kanały i ustawienia ([przewodnik konfiguracji](configuration.pl.md)). |
| `.env` | Ty, dashboard | Adresy webhooków, tokeny i inne sekrety. |
| `cache.json` | worker | Historia wysyłek: które wpisy każdy cel już dostał. **Rób kopię.** Bez niej każdy feed zaczyna od nowa: jego obecne wpisy są oznaczane jako widziane (poza najnowszymi `FirstRunSend`). |
| `cache.feeds.json` | worker | Stan feedów: walidatory (ETag, Last-Modified), ostatnia kopia, kondycja. Można usunąć. |
| `cache.sending.json` | worker | Post, który właśnie wychodzi (`Settings.SendJournal`); znika, gdy XFeeder kończy normalnie. Zostawiony przez awarię sprawia, że następny start nie wyśle tego wpisu ponownie. |
| `cache.stopped.json` | worker | Tylko po błędzie w samym XFeederze: feed, przy którym się zatrzymał, omijany przez kilka godzin (`Settings.SkipCrashingFeeds`). Można bezpiecznie usunąć. |
| `sent.json` | worker | ID wiadomości i wpisy 2000 najnowszych postów na Discordzie, do edycji (`rerender`, `SteamMerge`). Bez adresów webhooków. |
| `clearance.json` | worker | Zapisane ciasteczka Cloudflare (`Scrapling.ReuseClearance`). Usuń, żeby zapomnieć wszystkie. |
| `config.json.*-runtime.json` | worker | Telemetria dla dashboardu: ostatnie zdarzenia, zapisywane raz na minutę, i mały plik z nowymi zdarzeniami i metrykami, co 2 s, gdy się zmieniają, i co 4 s, gdy nie (`Settings.SkipUnchangedTelemetry`). |
| `requests/` | dashboard | Prośby czekające na workera (Sprawdź teraz, Zapomnij, nowa strona); opróżniany co 30 s. |
| `updates/` | dashboard, `xfeeder update` | Programy z [aktualizacji](#aktualizacja), poprzedni na drogę powrotną, a dla Bety kompilator i to, co skompilował. Usunięcie tego folderu wraca przy następnym starcie do zainstalowanego programu. |
| `diagnostics/` | worker | Pliki zdarzeń i raporty (`Settings.Diagnostics`). |
| `scrapling/` | worker, Ty | Skrypt przeglądarki i jego `.venv` ([Scrapling](../scrapling/README.pl.md)). |
| `config.json.bak`, `.env.bak` | dashboard | Poprzednia wersja po zapisie z dashboardu. |
| `*.corrupt-*` | worker | Kopia pliku stanu, którego nie dało się odczytać. Zob. niżej. |

Gdy `cache.json` nie da się odczytać, worker kopiuje go do `cache.json.corrupt-<sha256>` i
nie startuje, żeby nic nie poszło dwa razy. Przywróć dobrą kopię i uruchom go ponownie.
Uszkodzony `cache.feeds.json` jest kopiowany tak samo, ale worker startuje bez niego: każdy
feed jest raz pobierany w całości, nic nie jest wysyłane ponownie.

## systemd

Szablony: [`deploy/systemd/xfeeder.service.example`](../deploy/systemd/xfeeder.service.example)
i [`xfeeder-dashboard.service.example`](../deploy/systemd/xfeeder-dashboard.service.example).

```sh
sudo cp deploy/systemd/xfeeder.service.example /etc/systemd/system/xfeeder.service
sudoedit /etc/systemd/system/xfeeder.service   # ścieżki, User=
sudo systemctl daemon-reload
sudo systemctl enable --now xfeeder
journalctl -u xfeeder -f
```

Uruchamiaj dokładnie **jednego** workera na jeden `cache.json`.

Z `Type=notify` i `WatchdogSec=5min` worker mówi systemd, że wystartował, a potem, że działa dalej.
`systemctl status xfeeder` pokazuje wiersz z liczbą właśnie sprawdzanych kanałów oraz z feedami
i postami od startu. Gdy worker przestaje robić postępy (wisi, planista stoi w miejscu albo kanały są
sprawdzane i przez pół godziny nic się nie dzieje), przestaje to mówić i systemd uruchamia go od nowa;
to, co było wtedy wysyłane, nie pójdzie drugi raz. Plik z `Type=simple` działa jak dotąd. XFeeder 3.1
i starsze nie znają ani jednego, ani drugiego: przed powrotem do takiej wersji zmień plik na
`Type=simple` bez `WatchdogSec`, bo inaczej systemd zatrzyma workera jako nieuruchomionego.

### Ciaśniejsze ogrodzenie

[`hardening.conf.example`](../deploy/systemd/hardening.conf.example) odbiera obu usługom to, czego nie
potrzebują: zapis gdziekolwiek poza `/var/lib/xfeeder` i własnym `/tmp`, katalogi domowe, urządzenia, cudze
procesy, ustawienia jądra. Jest opcjonalny; w pliku stoi, jak go włożyć i jak zabrać.
`systemd-analyze security xfeeder` ocenia z nim usługę na 1,5 zamiast 8,8 (im mniej, tym lepiej), a dashboard
na 1,5 zamiast 9,0.

W tych przypadkach część linii trzeba usunąć, plik je oznacza:

- dane albo program leżą w katalogu domowym: `ProtectHome=read-only` i `ReadWritePaths=`;
- działa Scrapling: wypadają `MemoryDenyWriteExecute`, `RestrictNamespaces` i `SystemCallFilter`, bo inaczej
  jego przeglądarka nie wystartuje;
- działa SteamCMD: wypada `SystemCallArchitectures`, bo to program 32-bitowy. (Niewypróbowane.)

[Aktualizacje](#aktualizacja) działają w środku, te z Bety też.

### Dashboard

```sh
sudo cp deploy/systemd/xfeeder-dashboard.service.example /etc/systemd/system/xfeeder-dashboard.service
sudoedit /etc/systemd/system/xfeeder-dashboard.service   # te same ścieżki i User= co worker
sudo usermod -aG systemd-journal xfeeder                 # opcjonalnie: strona Logi czyta dziennik
sudo systemctl daemon-reload
sudo systemctl enable --now xfeeder-dashboard
```

Usługa dashboardu jest przypięta do workera (`PartOf=` i `WantedBy=xfeeder.service`):
po włączeniu startuje przy starcie systemu razem z `xfeeder` oraz zatrzymuje się i
restartuje razem z nim. Czyta `config.json` i `.env` z katalogu danych, więc uruchamiaj
ją jako ten sam użytkownik co worker. Widzi workera uruchomionego przez systemd i zamiast
przycisków start/stop pokazuje polecenie `systemctl`.

Usługa nasłuchuje na `127.0.0.1:3000` serwera. Bez `XFEEDER_DASHBOARD_PASSWORD` odmawia
adresu innego niż lokalny, więc jest dostępna tylko przez SSH. Ze swojego komputera:

```sh
SSH_KEY=~/.ssh/moj_klucz scripts/dashboard-tunnel.sh user@serwer        # port lokalny 3000
SSH_KEY=~/.ssh/moj_klucz scripts/dashboard-tunnel.sh user@serwer 8080   # inny port lokalny
# Dashboard: http://127.0.0.1:3000/  (Ctrl+C zamyka)
```

Tunel działa na pierwszym planie; po zamknięciu nic nie zostaje uruchomione. Wszystko,
co potrafi dashboard, opisuje [przewodnik po dashboardzie](dashboard.pl.md).

## Sprawdzenie przed startem

```sh
xfeeder --check-config --config /ścieżka/config.json
xfeeder --dry-run --once --config /ścieżka/config.json --cache /ścieżka/cache.json
```

Próba wypisuje każdy wpis, który zostałby wysłany; przy istniejącym cache powinna
pokazać tylko naprawdę nowe wpisy.

## Aktualizacja

### Z dashboardu

**Ustawienia → Aktualizacja** mówi, co jest nowe, i ma do tego jeden przycisk. Na tej samej stronie
wybiera się, skąd brać nowe wersje (`Settings.UpdateBranch`):

| Gałąź | Co pobiera | Czas | Czego potrzebuje |
|---|---|---|---|
| **Main** | program z najnowszego [wydania](https://github.com/yhymid/XFeeder/releases), sprawdzony z sumą kontrolną GitHuba | sekundy | Linux na x86-64 |
| **Beta** | kod najnowszej zmiany, która przeszła testy, kompilowany na twoim serwerze | dwie do trzech minut na dwóch rdzeniach, następnym razem jedna do dwóch | kompilator C (`sudo apt install build-essential`), 1,4 GB wolnej pamięci razem ze swapem i 2 GB dysku |

Kompilator Rusta jest dla Bety pobierany, gdy go nie ma (potrzebny 1.88 albo nowszy), do `updates/`,
tylko dla XFeedera. Kompilacja ma najniższy priorytet, a gdy zabraknie pamięci, system kończy
kompilator, nie workera. (Z plikiem usługi dashboardu z 3.2 albo starszej dashboard skończyłby się
razem z nim i wystartował od nowa; zapobiega temu `OOMPolicy=continue` w tym pliku.) Powrót do Main
usuwa to wszystko z dysku.

Co się dzieje po naciśnięciu przycisku:

1. Nowy program trafia do `updates/` obok `config.json`. Musi się tu uruchomić i przyjąć twój
   `config.json`; jeśli nie, nic się nie zmienia, a strona mówi dlaczego.
2. Worker kończy posty, które są w drodze, zapisuje stan i idzie dalej jako nowy program. Dashboard
   robi to samo: nikt nie musi logować się od nowa i żadne zapytanie nie przepada. Oba zostają tym
   samym procesem, więc systemd nie widzi restartu i nie trzeba `sudo`.
3. Nowy program, który trzy razy wyłączy się w ciągu dwóch minut od startu, jest odrzucany. Wraca to,
   co działało wcześniej, i strona o tym mówi.
4. Po dwóch minutach nowy program zajmuje miejsce zainstalowanego (`/usr/local/bin/xfeeder`), jeśli
   XFeeder może tam pisać. Jeśli nie, jak w większości usług, zostaje w `updates/`, a zainstalowany
   program oddaje mu miejsce przy każdym starcie.

**Wróć do …** na tej stronie cofa ostatnią aktualizację. Program zainstalowany ręcznie, jak niżej, ma
pierwszeństwo przed tym, co jest w `updates/`.

To samo bez dashboardu, jako użytkownik usługi (`sudo -u xfeeder`):

```sh
xfeeder update --check --data-dir /var/lib/xfeeder   # co jest nowe?
xfeeder update --data-dir /var/lib/xfeeder           # jak w ustawieniach; albo: update main, update beta
xfeeder update back --data-dir /var/lib/xfeeder      # to, co działało wcześniej
```

`XFEEDER_UPDATES=off` w środowisku albo w `.env` wyłącza to wszystko. W Dockerze nowa wersja to nowy
obraz ([docker.pl.md](docker.pl.md#nowa-wersja)). XFeeder 3.2 i starsze jeszcze tego nie umieją: raz
trzeba je zaktualizować ręcznie.

### Ręcznie

```sh
cp cache.json cache.json.before-update           # w folderze z danymi
git pull && cargo build --release --locked
sudo install -m 0755 target/release/xfeeder /usr/local/bin/xfeeder
sudo systemctl restart xfeeder                   # restartuje też dashboard
journalctl -u xfeeder -n 50
```
