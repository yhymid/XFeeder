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
  żadnego indeksu z liczby z danych, żadnego cięcia po wyliczonej pozycji. A także kilka takich, które
  na panikę nie wyglądają: `+` i `-` przy datach i `Instant` (`checked_add`, `checked_sub_signed`) oraz
  `Duration::from_secs_f64` dla liczb ujemnych, NaN i zbyt dużych
  ([opisane](https://doc.rust-lang.org/std/time/struct.Duration.html#method.from_secs_f64);
  `try_from_secs_f64`). „31 Dec 262142 23:59:59 HST” jest dla chrono datą, a dziesięć godzin później
  już nie.
- **Praca kwadratowa.** Przeszukiwanie reszty dokumentu dla każdego otwartego znacznika albo
  kompilowanie wzorca dla każdego wpisu jest w porządku przy 20 wpisach, a przy 5000 trwa minuty.

## Gdy mimo to się zatrzyma

- systemd uruchamia workera ponownie, ten czyta ten sam feed i znowu się kończy: jeden feed
  zatrzymuje wysyłanie wszystkich innych, a komunikat paniki nie mówi, który.
- `panic = "unwind"` i `catch_unwind` wokół pracy nad feedem zamknęłyby to w miejscu. XFeeder byłby od
  tego o 1,4 MB (10 %) większy, a panika gdzie indziej znaczyłaby co innego: task tokio, który
  spanikował, to dla czekającego tylko `Err(JoinError)`, łatwy do przeoczenia, i kanał milczy już
  zawsze. Lepszy jest koniec, który każdy zauważy.
- Dlatego program nadal się kończy, ale mówi, przy którym feedzie: praca nad nim odbywa się w
  zasięgu `tokio::task_local!`, a hook paniki, który działa na tym samym wątku, zanim cokolwiek
  zostanie rozebrane, może to odczytać. Zapisuje adres do pliku i następny start omija ten feed przez
  kilka godzin (`src/stopper.rs`).
- W hooku `writeln!(io::stderr(), …)`, a nie `eprintln!`, które samo panikuje, gdy stderr jest
  zamknięte, i żadnej blokady, którą może trzymać ten, kto spanikował.
- Koniec stosu albo pamięci nie woła żadnego hooka. Na to pomagają tylko limity.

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
