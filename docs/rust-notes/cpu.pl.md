# Czas procesora

[English](cpu.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Na co schodzi czas workera feedów i jak nie oszukać samego siebie przy mierzeniu.

## Do czego doszli inni

- **Najpierw upewnij się, że jest problem.** Kto szuka czerwonych flag w usłudze na tokio, ten je
  znajdzie; idź wstecz od liczby, która ma znaczenie
  ([Principles for fast tokio applications](https://dial9-rs.github.io/blog/principles-for-fast-tokio-applications/)).
- **„100 razy wolniej bez profilera”** okazało się skryptem, który nie przekazywał `--release`
  ([wątek](https://users.rust-lang.org/t/138694)). Wyniki w pikosekundach znaczą, że kompilator
  usunął pracę: `black_box` należy się *danym wejściowym*
  ([wątek](https://users.rust-lang.org/t/140697)).
- **Domyślna `HashMap` haszuje wolno celowo** (SipHash, przeciw podstawionym kolizjom). Porównaj
  osobno tablicę i funkcję, zanim obwinisz jedną z nich
  ([wątek](https://users.rust-lang.org/t/140941)). Dla krótkich kluczy, których nikt nie może
  dobrać, zwykłą odpowiedzią są `rustc-hash` albo `foldhash`.
- **Alokacje to praca.** W rustc dziesięć alokacji mniej na milion instrukcji dawało około 1 %
  ([The Rust Performance Book](https://nnethercote.github.io/perf-book/heap-allocations.html)).
- Ile kosztuje bezpieczeństwo Rusta, cecha po cesze, zbierają
  [slajdy i materiały yugr](https://github.com/yugr/rust-slides).

## W XFeederze (22 grudnia 2026)

- **Najwięcej dała praca, której nie trzeba robić.** Z 293 feedów zapytanych dwa razy bez nowości
  238 odpowiedziało innymi bajtami. Rozpoznawanie ich ([`essence.rs`](../../src/essence.rs))
  skróciło sprawdzenie wszystkich z 1,9 do 0,4 s. Żaden szybszy parser się do tego nie zbliża.
- Profiluj worker *w trakcie pracy*, nie jego start: w pierwszym przebiegu połowa czasu to
  parsowanie, w następnych było nią trzykrotne oglądanie stron, porównywanie zamkniętej historii i
  zapis plików.
- `callgrind` liczy instrukcje i powtarza wynik co do ułamka procenta na zajętej maszynie;
  milisekundy nie. Przebieg trwa około 50 razy dłużej.
- Parsowanie pierwszych 256 KB strony jako HTML zajmuje od 1 do 8 ms. Poszukanie najpierw w samym
  tekście tych kilku rzeczy, które mają znaczenie: od 0,1 do 0,9 ms.
- **Pisanie może kosztować więcej niż czytanie.** Magazyn feedów był serializowany przez `RawValue`,
  który parsuje podany tekst: 10 MB parsowane od nowa przy każdym zapisie, jedna dziesiąta
  instrukcji działającego workera. Skopiowanie tekstu bierze dziesiątą część tego. Tak samo
  identyfikatory, w których nic nie trzeba zamieniać: najpierw sprawdź cały napis (pętla bez
  wcześniejszego wyjścia jest wektoryzowana), potem go skopiuj.
- **Koszt łączny funkcji rekurencyjnej liczy się po kilka razy.** callgrind pokazywał ten zapis jako
  jedną trzecią całości; suma po zmianie powiedziała: jedna dziesiąta. Ufaj sumie.
- Haszowanie 150 KB: SHA-1 0,9 GB/s programowo i 2,0 GB/s ze wsparciem procesora, SipHash 5 GB/s,
  FxHash 20 GB/s. Do rozpoznania odpowiedzi wystarcza SipHash z biblioteki standardowej.
- Wyrażenia regularne: ograniczone powtórzenie klasy Unicode (`\w{0,300}`) kompiluje się do setek
  kilobajtów; wzorzec zaczynający się zwykłymi literami jest szukany przez SIMD; pytanie o grupy
  oznacza drugie szukanie.

## Sprawdzone i niewzięte

- FxHash zamiast SipHash do rozpoznawania odpowiedzi: 5 % sprawdzenia bez nowości. 293 feedy pytane co
  pół godziny kosztują dziś około 12 sekund CPU na dobę, więc oszczędność to pół sekundy.
- `zlib-rs` zamiast `miniz_oxide` do gzipa: rozpakowywanie to 13 % sprawdzenia bez nowości, więc
  byłoby do wygrania od 5 do 7 %, za cenę dekodera z dużą ilością kodu `unsafe`, który czyta dane z
  zewnątrz.
