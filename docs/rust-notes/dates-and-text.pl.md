# Daty i tekst

[English](dates-and-text.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Czytnik feedów to głównie program, który czyta cudze daty i tnie cudze teksty.

## Daty

- **Którą paczkę wybrać**, zapytano znowu w grudniu 2026
  ([How're you parsing dates?](https://users.rust-lang.org/t/144085)). `time` od siedmiu lat utrzymuje
  ta sama osoba, [jiff](https://burntsushi.net/jiff/) doszedł w listopadzie do 1.0 i obiecuje
  zgodność, chrono jest w RustSec oznaczone jako nieutrzymywane, choć 0.4.46 wyszło 10 grudnia.
  Czego ludzie oczekują od takiej paczki: wielu użytkowników, kogoś, kto ją naprawia, i człowieka,
  który czyta zmiany.
- XFeeder zostaje na razie przy chrono: potrzebuje UTC, stałego przesunięcia i strefy maszyny, a nie
  rachunków kalendarzowych przez zmianę czasu.
- **Parsuj ściśle, potem rozszerzaj o to, co widziano**, nie o domysły. `05/06/2026` to maj albo
  czerwiec; zły miesiąc może wysłać stary wpis jako nowy, a wpis bez daty traci tylko miejsce w
  kolejności.
- Formaty z feedów, których nie obejmują RFC 822 i RFC 3339: godzina jednocyfrowa, brak strefy,
  `2:30 p.m.`, rok na końcu (`Wed Dec 16 14:30:00 +0000 2026`), `16.12.2026`, nazwy miesięcy w
  języku strony, czas uniksowy w sekundach, mili-, mikro- albo nanosekundach (rozróżniany po
  wielkości).
- Daty, które znaczą „brak”: `0001-01-01`, 1900, 1.1.1970, rok 9999. Dla pobłażliwego parsera datą
  jest też `Dec 2026` albo wersja `26.12.1`.

## Tekst

- **`&text[..n]` panikuje w środku litery.** Najstarsza skarga na napisy w Ruście wróciła
  ([wątek](https://users.rust-lang.org/t/141915)): pozycje w bajtach są dobre dla tego, co zwróciło
  szukanie, a złe dla liczby wziętej z głowy. Używaj `get(..n)`, `char_indices` albo
  `floor_char_boundary` (1.91).
- **Licz w tej jednostce, w której liczy druga strona.** 4000 Discorda to punkty kodowe, jego 10 KB
  to bajty, 4096 Telegrama to jednostki UTF-16 po odjęciu znaczników.
- Błąd z tego projektu: cięcie zaraz za ukośnikiem robiło z niego ucieczkę dla „…”. Kto tnie tekst
  z ucieczkami, musi obejrzeć, co zostało na krawędzi.
- **Tabela w bibliotece może być zła.** `quick_xml::escape::resolve_html5_entity` (0.41.0) daje zły
  znak dla 444 z 2026 nazw: numery znaków z trzema cyframi szesnastkowymi straciły ostatnią. `&pi;`
  staje się `<`, a `&lstrok;` i `&eogon;` znakami sterującymi. Test z `&eacute;` i `&rarr;` tego nie
  widzi; porównanie wszystkich nazw z listą ze standardu (Python ma ją jako
  `html.entities.html5`) zajęło minutę. Tabela html5ever jest dobra.
- To, co HTML pokazuje drobnym drukiem, po zdjęciu znaczników wlewa się w tekst: numer przypisu
  zrobił z „1000” „10002”, nagłówek dostał `¶`, a link wokół obrazka stał się swoim adresem.
- Kodowania: wygrywa znacznik kolejności bajtów, potem poprawne UTF-8, potem to, co mówi nagłówek
  albo dokument. UTF-16 bez znacznika poznaje się po zerowych bajtach, inaczej jest tekstem pełnym
  zer.
- Porównanie nazw ASCII bez względu na wielkość liter nie potrzebuje `to_lowercase`:
  `eq_ignore_ascii_case` niczego nie alokuje.
- `regex`: `\d`, `\w` i `.` są w `&str` unicode'owe. Zwykle chodzi o `[0-9]`, a kompiluje się ono do
  ułamka rozmiaru.
