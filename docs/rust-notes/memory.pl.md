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
- 293 feedy w działającym workerze: 35 MB, z tego 10 MB to zapisane wpisy.

## Zasady na skróty

1. Zanim cokolwiek zmienisz, popatrz na `VmRSS` i `VmHWM` przez godzinę prawdziwej pracy.
2. *Gdzie* pamięć ucieka, pokażą DHAT (miejsca alokacji) i massif (co żyje w szczycie).
3. Mniej alokacji pomaga każdemu alokatorowi; inny alokator pomaga tylko tym, które zostały.
4. Rust 1.100 ustabilizował własne alokatory dla `Box` i `Vec`: arena na każdy parsowany feed będzie
   możliwa, gdy pozwoli na to najniższa wersja.
