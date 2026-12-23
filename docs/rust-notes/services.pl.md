# Praca jako usługa

[English](services.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Worker, który działa miesiącami, jest uruchamiany, pilnowany i zatrzymywany przez kogoś innego:
systemd, Dockera, człowieka. Co powinni o nim wiedzieć i jak program w Ruście mówi im to bez
biblioteki.

## Co powiedzieć systemd

- Przy `Type=notify` systemd czeka na słowo, że usługa jest gotowa, a `$NOTIFY_SOCKET` mówi, gdzie je
  wysłać: jeden datagram z wierszami w rodzaju `READY=1`. Adres zaczynający się od `@` to gniazdo
  abstrakcyjne (bajt zerowy zamiast `@`); bez tej zmiennej nie ma komu mówić i nic się nie robi
  ([sd_notify(3)](https://www.freedesktop.org/software/systemd/man/259/sd_notify.html)). Na tej
  stronie są też dwie krótkie własne wersje do skopiowania, w C i w Pythonie.
- W Ruście wystarcza biblioteka standardowa: `UnixDatagram::unbound()`, `send_to` dla ścieżki i
  `SocketAddr::from_abstract_name` dla drugiego rodzaju. Kto woli crate, ma
  [sd-notify](https://docs.rs/sd-notify), bez zależności. Jego funkcja, która przy okazji usuwa tę
  zmienną, jest `unsafe`, jak każda zmiana środowiska od edycji 2024: wołaj ją, zanim runtime
  uruchomi swoje wątki.
- Przydają się też: `STATUS=` (wiersz w `systemctl status`), `STOPPING=1`, `EXTEND_TIMEOUT_USEC=`, gdy
  start albo koniec trwa dłużej, niż pozwala jednostka, i `WATCHDOG=trigger`, żeby od razu zgłosić
  błąd.
- Program pomocniczy, który wyśle słowo i zaraz się skończy, może nie zostać wysłuchany: systemd
  sprawdza, kto to wysłał, a wtedy nikogo już nie ma. Niech wysyła sam proces usługi.
- Powrót do wersji, która nie zna tego protokołu, wymaga znów `Type=simple`, inaczej systemd zakończy
  ją po limicie czasu startu. Warto o tym napisać w opisie wydania.

## Bicie serca musi coś znaczyć

- Z `WatchdogSec=` systemd uruchamia od nowa usługę, która w porę nie wysłała `WATCHDOG=1`. Zwykle
  wysyła je zadanie z zegarem, pętla na kilka wierszy
  ([jedno z wielu](https://docs.rs/crate/fsmon/0.4.6/source/src/watchdog.rs)). To pokazuje tylko, że
  runtime dalej obsługuje zegary. Worker, którego jedyne ważne zadanie wiecznie czeka na blokadę
  albo odpowiedź, taką próbę przechodzi.
- Dwa pomysły, które idą dalej: wątek poza tokio, który patrzy, czy zadania się kończą
  ([nano-watchdog](https://docs.rs/crate/nano-watchdog/latest)), i pytanie tokio, który z jego wątków
  ani nie wykonuje zadania, ani nie śpi: ten utknął
  ([tokio#6370](https://github.com/tokio-rs/tokio/pull/6370)).
- W workerze od feedów sprawdza się liczenie tego, po co on jest. Osobny wątek XFeedera wysyła bicie
  serca tylko wtedy, gdy harmonogram chodzi, a przy trwającym sprawdzaniu kanałów w ostatniej pół
  godzinie było jakieś zapytanie, odpowiedź albo post. Spokojne godziny bez pracy to nie usterka,
  więc zegar liczy tylko wtedy, gdy coś jest w toku.
- Połowa `WatchdogSec` między dwoma uderzeniami zostawia miejsce na jedno spóźnione.

## Docker bez powłoki

- `HEALTHCHECK CMD curl …` idzie przez `/bin/sh`, a obraz distroless albo `scratch` nie ma ani jego, ani
  curla ([jak to zrobić](https://guidebook.devops.uis.cam.ac.uk/howtos/containers/write-a-healthcheck-for-a-distroless-image/)).
  Zapis w nawiasach kwadratowych uruchamia program bezpośrednio.
- Jaki program? Można dołożyć mały, od
  [około 75 KB w C](https://hub.docker.com/r/tarampampam/microcheck) po
  [1,2 MB w Ruście z TLS](https://github.com/cryptaliagy/httpget); curl z tym, czego potrzebuje, to
  6 MB. Lepszy jest ten, który już tam jest: podpolecenie samej aplikacji
  ([lista od najlepszego](https://oneuptime.com/blog/post/2026-07-29-chainguard-healthcheck-no-curl-shell/view)).
- Worker nie ma portu, który można zapytać. XFeeder i tak zapisuje swój stan do pliku, dla panelu;
  `xfeeder health` go czyta i mówi w jednym wierszu, co jest nie tak, z kodem wyjścia 0 albo 1.
- Proces o numerze 1 nie ma domyślnej reakcji na SIGTERM: bez własnej obsługi `docker stop` czeka
  dziesięć sekund i go zabija.

## Blokady i zabijanie

- Blokada doradcza (`flock`, od Rusta 1.89 `File::try_lock`) znika razem z procesem, który ją trzyma,
  także po `kill -9`, więc pliku blokady nigdy nie trzeba sprzątać.
- Ale nie w tej samej chwili: zabity proces puszcza swoje pliki, gdy jądro do tego dojdzie. Nowy
  worker uruchomiony zaraz po zabiciu zastał zajętą blokadę w jednym z 30 losowych przebiegów po 60
  kroków. Teraz próbuje przez dwie sekundy, zanim powie, że działa już inny.
- Co ma przetrwać zabicie, zapisuje się przed krokiem, którego dotyczy: notatka „ten post właśnie
  wychodzi” leży w pliku, póki trwa zapytanie. Następny start ją znajduje i wie, że nikt nie powie,
  czy post dotarł ([Dostarczanie wiadomości](delivery.pl.md)).

## W XFeederze

- `src/alive.rs`: protokół i sprawdzenie, 175 wierszy, bez zależności. `Type=simple` działa jak dotąd.
- `xfeeder health` w `HEALTHCHECK` obrazów, raz na minutę.
- Koniec pracy: SIGTERM od razu przerywa czekanie, pozwala dokończyć post, który właśnie idzie, i
  zapisuje stan.
