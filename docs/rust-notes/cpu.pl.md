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

## Teksty postów (25 grudnia 2026)

Przeczytanie 526 zapisanych feedów i zrobienie postów z ich 13 322 wpisów kosztowało rano 43,3 mld
instrukcji, a w południe 22,1, przy tych samych postach:

- **Czytaj tylko to, co widać** (40,9 → 27,1). Post pokazuje 4000 znaków, a feed miewa cały artykuł.
  HTML jest czytany do miejsca, w którym tekst przed nim jest taki sam z resztą i bez niej: do końca
  akapitu poza linkami, tabelami i cytatami ([`beginning.rs`](../../src/beginning.rs)). 32 z 71 MB na
  posty, 10 z 68 na skróty.
- **`<h2>(.*?)</h2>` czyta to, co znajdzie, dwa razy** i zaczyna od nowa przy każdym znaczniku bez
  końca. Pętla od `<` do `<`, która patrzy na nazwę, robi to samo raz (27,1 → 22,1, razem z
  dziewięcioma innymi wzorcami, których znaków większość wierszy nie ma).
- **Reguły się sumują.** Dwanaście nowych, z których każda ogląda każdy tekst, kosztowało w jedno
  popołudnie 12,9 %. Gdy najpierw pytają, czy tekst w ogóle ma ich znak: 3,4 %. Pętla po 64 bajtach
  staje się kodem SIMD tylko bez wcześniejszych wyjść: `|` i `&` zamiast `||` i `&&`, jeden `if` na
  końcu.
- **`str::find` ze znakiem** ogląda po 16 bajtów naraz, a pierwsze i ostatnie pojedynczo. Między
  dwoma znacznikami jest ich około 50, więc większość pracy to brzegi. Crate `memchr`, który i tak
  przychodzi z `regex`, bierze po 32: 1,3 % całej pracy mniej w siedmiu miejscach.
- **Kopia tekstu po to, by porównać małe litery** (`text.to_lowercase()` całego posta, żeby znaleźć
  `[/list]`), to był 1 % pracy: najpierw znajdź miejsca, potem porównaj te kilka liter przez
  `eq_ignore_ascii_case`.
- **Obok siebie.** Stary kod zostaje w testach jako miara dla nowego: 59 milionów wywołań na losowych
  tekstach, złożonych ze znaków, których kod szuka, znalazło to, czego nie miało 13 322 prawdziwych
  wpisów.

## Sprawdzone i niewzięte

- FxHash zamiast SipHash do rozpoznawania odpowiedzi: 5 % sprawdzenia bez nowości. 293 feedy pytane co
  pół godziny kosztują dziś około 12 sekund CPU na dobę, więc oszczędność to pół sekundy.
- `zlib-rs` zamiast `miniz_oxide` do gzipa: rozpakowywanie to 13 % sprawdzenia bez nowości, więc
  byłoby do wygrania od 5 do 7 %, za cenę dekodera z dużą ilością kodu `unsafe`, który czyta dane z
  zewnątrz.
- **Budowanie z profilem** (PGO, 1 stycznia 2027). Na
  [forum internals](https://internals.rust-lang.org/t/profile-guided-optimization-how-well-does-it-work-for-you/11108)
  nikt nie zyskał więcej niż 4 %, większość nic ponad optymalizację przy linkowaniu. Tutaj wyszło
  więcej:

| Program | 530 feedów, 5 razy | Worker, 668 feedów i stron, 5 minut | Jego pamięć |
| --- | --- | --- | --- |
| wydanie (musl, LTO) | 2,51 s | 11,4 s | 56 MB |
| to samo, prowadzone profilem | 2,28 s (-9 %) | 10,2 s (-11 %) | 54 MB |
| alokator z glibc, LTO | 1,61 s (-36 %) | 8,0 s (-30 %) | 64 MB |
| alokator z glibc, bez LTO | 1,66 s (-34 %) | | |

  Wydanie potrzebowałoby `llvm-tools`, drugiej kompilacji, a między nimi przebiegu na kilkuset
  zapisanych feedach, i bez profilu nikt nie zbuduje go ponownie bit w bit. Za jedną sekundę CPU na
  dobę to za dużo. Gdyby ten czas kiedyś miał znaczenie, warto zacząć od tego: trzeba
  `-Cprofile-generate`, workera, który sam się kończy (profil powstaje na końcu),
  `llvm-profdata merge` i `-Cprofile-use`, a w źródłach niczego.
- **Kosztuje alokator, a nie kompilator.** Optymalizacja przy linkowaniu daje 3 %, profil 9 %, inny
  alokator jedną trzecią ([Pamięć](memory.pl.md) mówi, czego za to chce).
