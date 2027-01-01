# Program, który sam się podmienia

[English](self-update.md) · **Polski** · [Wszystkie notatki](README.pl.md)

XFeeder aktualizuje się sam od stycznia 2027 (`src/update.rs`). Co mówią o tym inni, na co się natknął
po drodze i jak to jest zrobione tutaj.

## Gdzie jest mój własny plik

- `std::env::current_exe()` czyta link `/proc/self/exe`. Gdy plik podmieniono w trakcie działania
  programu, menedżerem pakietów albo przez `install`, link mówi `/opt/xfeeder/xfeeder (deleted)`, a
  ścieżka z tymi słowami donikąd nie prowadzi. Uruchomienie samego `/proc/self/exe` działa: system
  otwiera program, który działa, choćby przeniesiony albo skasowany
  ([wątek](https://users.rust-lang.org/t/poc-for-a-self-reloading-rust-program-that-modifies-itself/138339)).
- Spotkane tutaj: dashboard uruchamia `xfeeder preview` pod przyciskiem „Test”. Po przeniesieniu nowego
  programu na miejsce starego przycisk nic nie robił aż do restartu, a z „installed 3 s ago” zrobiło
  się „installed –”. `update::running()` to program, który działa, `update::installed()` to jego
  ścieżka z chwili startu; nic innego w źródłach o nie nie pyta.

## Podmiana pliku

- Nowy plik powstaje obok starego i dostaje jego nazwę: zmiana nazwy w obrębie jednego systemu plików
  dzieje się naraz, więc nikt nie trafi na pół programu. Pisać do działającego programu system nie
  pozwala (`ETXTBSY`).
- Kto może podmienić program, ten ma proces, więc w wątku powyżej ktoś prosi o instalator osobno od
  aplikacji. Tutaj nowy program trafia do `updates/`, katalogu użytkownika, z którego działa XFeeder;
  jednostki systemd mogą dalej nie mieć prawa zapisu tam, gdzie jest zainstalowany, a program z tego
  katalogu rusza tylko wtedy, gdy nie mógł go tam położyć nikt poza tym użytkownikiem i rootem.
- Plik, który należy do menedżera pakietów, lepiej mu zostawić
  ([podup](https://docs.rs/crate/podup/1.1.0/source/internal/update/install.rs) odmawia i mówi, który
  to menedżer).

## Dalej jako nowy program

- `exec` zachowuje proces: ten sam PID, więc systemd niczego nie zauważa i żadna jednostka się nie
  zmienia. Zostaje też to, co nie jest oznaczone close-on-exec: dashboard przekazuje swój nasłuchujący
  socket numerem w zmiennej, a kto łączy się w międzyczasie, czeka w jego kolejce. Na 63 zapytania w
  trakcie zmiany odpowiedź dostały wszystkie, najpóźniej po 0,05 s.
- Rust otwiera pliki i sockety z close-on-exec; ten, który ma przeżyć, musi stracić to oznaczenie
  (`fcntl(F_SETFD)`), a następny program musi je przywrócić.
- Wątki kończą się razem z `exec`, bez żadnego `Drop`. Dlatego worker najpierw zatrzymuje się tak jak
  na sygnał: kończy wysyłany post i zapisuje stan.
- Zmienne też idą dalej, i to do każdego programu uruchomionego później. To, co było słowem tylko do
  następnego programu (numer socketu, ścieżka zainstalowanego programu), znika ze środowiska zaraz po
  przeczytaniu, zanim pojawi się drugi wątek.

## Gdy nowy nie działa

- „Skompilował się” i „rusza” nie wystarcza. Program ma najpierw sprawdzić prawdziwy `config.json`,
  a za dobry uchodzi po dwóch minutach działania.
- Zrezygnować z niego musi ktoś, kto nie wywraca się razem z nim. Zainstalowany program ma pierwsze
  słowo przy każdym starcie: liczy starty nowego, zanim odda mu proces, więc po trzech odpada także
  ten, który w ogóle nie umie ruszyć.
- Powrót to stary plik, który został, a nie pobieranie go od nowa.
- Kto instaluje inny program ręcznie, wie, co robi: notatka o aktualizacji mówi, dla którego
  zainstalowanego programu powstała, i dla innego jest nieważna.

## Kompilacja na serwerze

- Najwięcej kosztuje optymalizacja ponad granicami crate'ów (LTO), a czytnikowi feedów nie daje prawie
  nic. Na dwóch rdzeniach:

| Profil | Od zera | Następnym razem | Pamięć | 530 feedów (czas CPU) |
| --- | --- | --- | --- | --- |
| jak wydania (LTO, musl) | 224 s | 224 s | 1,8 GB | 2,4 s |
| bez LTO | 195 s | 118 s | 1,7 GB | 1,6 s |
| `opt-level = 1`, 256 jednostek | 117 s | 50 s | 1,3 GB | 2,2 s |

- Te dwa bez LTO są szybsze dzięki alokatorowi z glibc: przy tym samym LTO daje 3 %
  ([Czas procesora](cpu.pl.md)). XFeeder bierze drugi wiersz, a trzeci tam, gdzie wolne jest mniej niż
  2,5 GB.
- Kompilator to duży gość: najniższy priorytet procesora i dysku i najwyższy `oom_score_adj`, żeby w
  razie braku pamięci system zakończył jego, a nigdy workera.
- Program zrobiony na miejscu ma alokator z glibc zamiast musl, ze stertą na każdy wątek. Jedna
  sterta i stała granica dużych kawałków (`mallopt`) zbiły go ze 107 do 62 MB
  ([Pamięć](memory.pl.md)).
