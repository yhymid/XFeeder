# Pamięć i alokatory

[English](memory.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Dlaczego proces w Ruście zajmuje więcej pamięci niż jego dane i co na to pomaga.

## Do czego doszli inni

- **Sterta i proces mają różne rozmiary.** Rust zwalnia wcześnie, ale do alokatora; oddanie stron
  Linuksowi to decyzja alokatora, a jedna mała żywa alokacja trzyma całą stronę
  ([Understanding memory releasing](https://users.rust-lang.org/t/141414)). Profiler sterty nie
  widzi ani tego, ani pamięci wziętej wprost przez `mmap`; jedno i drugie pokazuje
  `/proc/<pid>/maps` ([pamięć Bevy, której nie widać w profilerach](https://users.rust-lang.org/t/142109)).
- **Większość „wycieków” to coś innego**: bufory, które raz urosły do największego zapytania i nigdy
  się nie kurczą, mapy bez limitu, cykle referencji, `Box::leak`. Prosta linia w górę to wyciek;
  schodki, które się wyrównują, to rekordy zużycia
  ([Where to look for memory leaks](https://users.rust-lang.org/t/138992)).
- **Alokator musl jest mały i oszczędny, a przy wielu wątkach wolny.** W jednym opisanym pomiarze na
  wielu rdzeniach program działał 1,18 s zamiast 0,17 s, z 200 000 przełączeń kontekstu wokół
  jednej blokady
  ([Default musl allocator considered harmful](https://nickb.dev/blog/default-musl-allocator-considered-harmful-to-performance/)).
  Usłudze na tokio przejście z alokatora glibc na jemalloc skróciło medianę czasu
  (de)serializacji o ponad połowę
  ([Allocator contention in a tokio service](https://dial9-rs.github.io/blog/allocator-contention-in-a-tokio-service/)).
- **Puste pola też kosztują.** `String` zajmuje 24 bajty nawet jako `None`; schowanie w `Box`
  struktur, których zwykle nie ma, i inne czytanie JSON-a zmniejszyło jeden program z 895 do 420 MB
  ([Box to save memory](https://dystroy.org/blog/box-to-save-memory/)).
- **Dane czytane rzadko chcą zwartej postaci.** Brave trzyma filtry reklam w jednym FlatBufferze
  zamiast w `Vec`-ach i `HashMap`-ach: 75 % mniej pamięci, około 45 MB
  ([Brave](https://brave.com/privacy-updates/36-adblock-memory-reduction/)).

## W XFeederze

- Zapisane wpisy są trzymane jako tekst JSON, a nie drzewo `Value` (2,4 raza mniej), a historia
  wysyłek jako jeden napis na feed (2,3 raza mniej). Jedno i drugie jest czytane tylko wtedy, gdy
  feed ma coś nowego. Tak samo wysłane posty zapamiętane do późniejszych edycji: 5,1 MB zamiast
  8,9 MB na 2000 sztuk.
- Statyczny program używa alokatora musl z dwoma wątkami roboczymi, więc o blokadę prawie nikt się
  nie bije. jemalloc był zmierzony 18 grudnia: 22 % mniej CPU, ale szczyt 62 MB zamiast 39 MB.
  Odkąd sprawdzenia bez nowości prawie nic nie alokują, zysk jest jeszcze mniejszy.
- **glibc trzyma to, co musl oddaje.** Program, który ktoś skompiluje sam, ma alokator glibc. Ma on
  osobną stertę dla każdego wątku, a jego próg, od którego duże kawałki bierze prosto z systemu,
  rośnie razem z pierwszym takim oddanym kawałkiem (do 32 MB). Treści feedów są więc wycinane ze
  sterty i trzyma je tam wszystko, co powstało po nich. 668 zapisanych feedów i stron, co dziesiąty z
  nowością, 5 minut: 107 MB własnej pamięci i 7,6 s czasu procesora; z jedną stertą 90 MB; z jedną
  stertą i oboma progami ustawionymi na 128 KB (`mallopt`) 62 MB i 7,9 s; wydanie z muslem 54 MB i
  11,1 s. Już samo ustawienie progu, nawet na wartość domyślną, zatrzymuje jego wzrost. (Najpierw
  spójrz na środowisko maszyny, która mierzy: ta miała `MALLOC_MMAP_THRESHOLD_` równe 64 MB.)
- **Wzorce zajmowały więcej niż dane.** `Regex` jest kompilowany raz, a potem każdy wątek, który go
  używa, dostaje własne tablice, i one zostają na zawsze. Po jednym przeczytaniu wszystkich
  zapisanych feedów i stron około 200 wzorców trzymało 14 MB na wątek, a wpisy 278 feedów 3 MB. Co
  było duże:

  | Wzorzec | Skompilowany | Na wątek, przed użyciem |
  | --- | --- | --- |
  | `^(?:\p{L}{3,12}\.?\s+\d{1,2}\|…)$`, dla „21 gru” | 1158 KB | 591 KB |
  | `^#patch-(\d{4}-\d{2}-\d{2})` | 253 KB | 25 KB |
  | to samo z `[0-9]` | 12 KB | 0 KB |
  | `\w+` | 56 KB | 30 KB |
  | `[0-9A-Za-z_]+` | 2 KB | 0 KB |

  W trakcie pracy tablice rosną do 256 KB każda, a unikodowe `\b` obok litery spoza ASCII kieruje
  szukanie do wolniejszego silnika z własnymi tablicami. Teraz to 7 MB na wątek: tagi znajduje
  `memchr` szukający następnego `<`, cyfry są z ASCII, a jeden wzorzec robi to, co robiły cztery.
  278 feedów zajmuje 37 MB zamiast 49.
- **Kto trzyma pamięć**, pokazał alokator owinięty wokół zwykłego (200 linii, wbudowany tylko po to):
  zapisuje stos (frame pointers) jednej alokacji na każde 8 KB i zapomina go przy zwolnieniu.
  Statyczny program pracował z nim godzinę na prawdziwych feedach; valgrind do takiego nie zajrzy.
  Wyszedł też na jaw `sync_channel` na 50 000 miejsc: 5,9 MB od samego startu, niezależnie od tego,
  co w nim czeka.

## Zasady na skróty

1. Zanim cokolwiek zmienisz, popatrz na `VmRSS` i `VmHWM` przez godzinę prawdziwej pracy.
2. *Gdzie* pamięć ucieka, pokażą DHAT (miejsca alokacji) i massif (co żyje w szczycie).
3. Mniej alokacji pomaga każdemu alokatorowi; inny alokator pomaga tylko tym, które zostały.
4. Rust 1.100 ustabilizował własne alokatory dla `Box` i `Vec`: arena na każdy parsowany feed będzie
   możliwa, gdy pozwoli na to najniższa wersja.
