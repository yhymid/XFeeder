# Async w Ruście z tokio

[English](async.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Co psuje się między dwoma `.await` i jakich zasad trzyma się przez to XFeeder.

## Anulowanie

- **Future, który zostaje porzucony, po prostu staje** na tym `.await`, na którym czekał. Porzucają
  je `timeout`, `select!`, `try_join!` i przerwane zadanie.
  [Cancelling async Rust](https://sunshowers.io/posts/cancelling-async-rust/) Rain rozdziela dwa
  pytania: czy future można *bezpiecznie* anulować (nic w nim nie ginie) i czy *program* jest wtedy
  nadal poprawny.
- **Klasyczna strata:** `timeout(5s, tx.send(msg))`. Gdy kanał jest pełny, wiadomość ginie razem z
  future. Najpierw zarezerwuj miejsce (`tx.reserve()`), potem wyślij.
- Porzucony `write_all` nie mówi, ile zdążył zapisać; `write_all_buf` pamięta pozycję.
- Praca, która musi się skończyć, dostaje własne zadanie: porzucenie `JoinHandle` go nie zatrzymuje.
- Własną funkcję sprawdzisz po jej `.await`: czy jest poprawna, jeśli skończy się na dowolnym z nich
  ([wątek](https://users.rust-lang.org/t/138050))?

## `select!` i futurelock

- `select!` porzuca gałęzie, które przegrały, *ale tylko te, które posiada*. Z `&mut future` w gałęzi
  future żyje dalej i nikt go już nie odpytuje. Jeśli stoi w kolejce do sprawiedliwej blokady
  (`Mutex` z tokio, semafor, pełny kanał), a inna gałąź czeka na tę samą blokadę, wszystko staje.
  Oxide nazywa to [futurelock](https://rfd.shared.oxide.computer/rfd/0609); niesprawiedliwa blokada
  sprawia tylko, że zdarza się to rzadziej.
- Zasada, która z tego wynika: w `select!` z `&mut future` albo póki `FuturesUnordered` trzyma
  niedokończoną pracę, nie rób `.await` na niczym, co może potrzebować tego, co trzymają tamte
  future ([odpowiedź Alice Ryhl](https://users.rust-lang.org/t/137188)).
- `&mut future`, którego nadal chcemy, jest w porządku, gdy zwycięska gałąź dalej go odpytuje.

## Drobniejsze rzeczy

- `Notify::notify_one` zostawia pozwolenie, gdy nikt jeszcze nie czeka; `notify_waiters` nie, ale
  budzi każde `notified()`, które już powstało, odpytane czy nie
  ([wątek](https://users.rust-lang.org/t/137716)).
- `block_in_place` z `block_on` w środku nic nie daje: wewnętrzny future albo oddaje sterowanie,
  albo nie ([wątek](https://users.rust-lang.org/t/139327)). Długie obliczenia idą do
  `spawn_blocking`.
- Częstsze oddawanie sterowania poprawia opóźnienia, łączenie pracy w paczki przepustowość; długi
  poll, na który nikt nie czeka, nie szkodzi. Każde wywołanie `tokio::fs` to wycieczka do puli
  wątków blokujących; maleńkie zadania się nie opłacają
  ([dial9](https://dial9-rs.github.io/blog/principles-for-fast-tokio-applications/)).
- Future jest tak duży, jak wszystko, co żyje przez jego `.await`
  ([Async Rust never left the MVP state](https://tweedegolf.nl/en/blog/237/async-rust-never-left-the-mvp-state)).

## W XFeederze

- Każdy `select!` został 22 grudnia przeczytany pod kątem futurelocka: żaden nie czeka w gałęzi na
  blokadę, do której kolejki mógłby stać inny future tego samego zadania.
- Zatrzymanie ma dwa etapy. `stop` kończy harmonogram, a post w drodze może się dokończyć (w czasie
  na zamknięcie); `cancel` kończy wszystko. Post ucięty w połowie nie byłby ani wysłany, ani
  niewysłany, patrz [Dostarczanie wiadomości](delivery.pl.md).
- Dwa pliki, których awaria nie może uszkodzić, zapisuje `spawn_blocking`, a blokada pilnująca
  kolejności zapisów jest brana przed odczytaniem stanu: w odwrotnej kolejności ten, kto czekał,
  nadpisałby nowszy stan starszym.
- `std::sync::Mutex` do danych, trzymany przez kilka linii i nigdy przez `.await`; `Mutex` z tokio
  tylko tam, gdzie liczy się kolejność całych operacji.
