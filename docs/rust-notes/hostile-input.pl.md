# Dane wrogie i zepsute

[English](hostile-input.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Wszystko, co czyta worker feedów, napisał ktoś inny, i dużo z tego ma błędy składni.

## Co może zatrzymać program

- **Głębokość.** Parsery rekurencyjne, a nawet samo zwalnianie głębokiego drzewa, używają stosu; jego
  koniec to nie panika, tylko koniec procesu. Ogranicz głębokość już w trakcie parsowania
  ([wątek](https://users.rust-lang.org/t/142030)): nikt nie potrzebuje dziesięciu milionów poziomów.
- **Limit da się obejść.** serde_json przed 1.0.157 z cechą `raw_value` parsował tekst zagnieżdżony w
  tekstach warstwa po warstwie, mimo własnego limitu
  ([RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)). Jeden feed mógł
  zatrzymać workera. Od tamtej pory cechy, których nikt nie używa, są wyłączone.
- **Rozmiar.** Skompresowane odpowiedzi rosną; licz bajty po rozpakowaniu.
- **Panika** w workerze z `panic = "abort"` to jego koniec. Żadnego `unwrap` na czymś z zewnątrz,
  żadnego indeksu z liczby z danych, żadnego cięcia po wyliczonej pozycji.
- **Praca kwadratowa.** Przeszukiwanie reszty dokumentu dla każdego otwartego znacznika albo
  kompilowanie wzorca dla każdego wpisu jest w porządku przy 20 wpisach, a przy 5000 trwa minuty.

## Zepsuty XML, który ludzie naprawdę publikują

- Jeden goły `&`, niezamknięty znacznik, znak sterujący: zwykły parser XML odrzuca cały dokument.
  XFeeder czyta go wtedy **wpis po wpisie tym samym parserem**, więc dobre wpisy wychodzą dokładnie
  tak jak z dobrego dokumentu.
- Dlaczego to ważne: drugi, luźniejszy parser czyta linki trochę inaczej (zostawia `&amp;`, nie usuwa
  parametrów śledzących). Wpisy dostają inną tożsamość i cały feed idzie jeszcze raz. Tak było ze
  SteamDB i Final Fantasy XIV.
- Sprawdzisz to, raniąc prawdziwe feedy: 6 rodzajów uszkodzeń w 43 feedach, 3195 wpisów, a każda
  tożsamość ma zostać ([Testy i pomiary](testing.pl.md)).

## Strony, które nie są feedem

- Strona z testem na człowieka, ściana logowania i zaparkowana domena przychodzą ze statusem 200.
  Rozpoznaj je po zawartości, zanim cokolwiek weźmie je za artykuł, i nigdy po jednym słowie:
  artykuły o Cloudflare wymieniają Cloudflare.

## Zaufanie

- Tekst z feedu nie może nikogo oznaczać (`allowed_mentions`), nie może przedwcześnie zamykać linku
  ani bloku kodu, a adres w nim nie jest powodem do łączenia się z siecią prywatną.
