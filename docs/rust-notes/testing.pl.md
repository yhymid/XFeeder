# Testy i pomiary

[English](testing.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Jak pokazać, że zmiana w XFeederze nie zmienia niczego, czego nie powinna.

## Dwie wersje obok siebie

- **Najmocniejszym testem jest stary kod.** Zbuduj nowe parsery obok starych, przepuść jedne i drugie
  przez zapisane odpowiedzi 314 prawdziwych feedów i stron i porównaj każde pole 6415 wpisów. Różnice
  to gotowy opis wydania.
- Pary odpowiedzi spod jednego adresu, pobrane w odstępie minut, sprawdzają to, co ma rozpoznać „to
  samo”: 293 pary, z tego jedna z nowością.
- Wyrażenia regularne zastąpione ręcznym kodem porównuje się na dziesiątkach tysięcy tekstów
  zlepionych z kawałków, które mają znaczenie (nawiasy, ukośniki, końce linii, litery dwu- i
  trzybajtowe), a nie z losowych liter.

## Oglądaj, co wychodzi

- 380 testów przechodziło, a jeden wieczór z 230 feedami, których XFeeder nigdy nie widział, pokazał
  dwanaście błędów w postach. Testy pytają o to, o czym ktoś pomyślał; nowe dane nie wiedzą, co to
  było.
- Wypisz po jednym poście z każdego feedu i przeczytaj go jak odbiorca. Potem niech skrypt poszuka
  tego samego wszędzie: ostatniego wiersza, który powtarza się w większości wpisów feedu, gołego
  adresu w tekście, jednego obrazka dla wszystkich wpisów, `&nazwy;`, e-maila w miejscu nazwiska.
- Każde znalezisko stało się regułą z liczbą: ile wpisów z ilu feedów, przed i po.

## Uszkodzenia

- **Rań prawdziwe dokumenty**, zamiast wymyślać zepsute: utnij, powtórz, zamień albo usuń kawałek w
  losowym miejscu, z wypisanym ziarnem. Pytaj o własności, nie o wyniki: żadnej paniki, żadnego
  wpisu z inną tożsamością, żadnego wpisu z dokumentu, który nie jest feedem.
- Znalazło to więcej, niż miało: test własności dla rozpoznanych odpowiedzi wskazał zepsute
  dokumenty, a za nimi stał błąd, przez który całe feedy szły drugi raz.
- **Pytaj, co powiedziałby odbiorca**, a nie tylko, czy program jeszcze działa. Każda wiadomość ze
  zranionego feedu przechodzi przez sprawdzenie reguł Discorda i Telegrama: długości, puste części,
  kolejność znaczników, pełne adresy. Na 1,5 miliona zranionych feedów program nie zatrzymał się na
  żadnym, a mimo to wysyłał sześć rodzajów wiadomości, które zostałyby odrzucone albo miały znacznik
  zamiast bloku kodu. Odrzucony post wraca przy każdym sprawdzeniu, więc każdy taki to post, który
  nigdy nie dociera.
- **Prawdziwe dokumenty, nie wymyślone.** 600 000 tekstów złożonych z tych samych kłopotliwych kawałków
  nie znalazło nic; te same kawałki włożone w 517 prawdziwych feedów znalazły pierwszą rzecz w ciągu
  minuty. Prawdziwy feed ma budowę, w której zabłąkane `<pre>` coś znaczy: nagłówek, link, tabelę.
- Gdzie prawie nic losowego nie jest poprawne, jak przy datach (1 % z trzech milionów napisów),
  wypełniaj formularze: dzień, miesiąc, rok, godzina i strefa, każde z listy z krańcami zakresu. W
  następnych trzech milionach znalazło to tę jedną datę, która zatrzymywała program.
- Wersja release robi dziesięć razy więcej przypadków. Do testu potrzebuje `panic = "unwind"`, żeby po
  znalezisku iść dalej, i `overflow-checks = true`, bo inaczej przepełnione sumy milczą; jedno i drugie
  da się ustawić dla jednej kompilacji przez `CARGO_PROFILE_RELEASE_…`.
- Mała wersja ma swoje miejsce w repozytorium, z tymi samymi ziarnami za każdym razem:
  `src/broken_tests.rs` zajmuje kilka sekund, a `XFEEDER_BROKEN=2000` tyle, ile się chce. Narzędzia,
  które patrzą, do jakiego kodu dociera przypadek
  ([cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)), wchodzą głębiej w jeden parser; potrzebują
  kompilatora nightly i osobnej funkcji na każdy cel. Dla „wszystkiego od odpowiedzi do wiadomości”
  wystarczyło kilkadziesiąt linii, które tną, kopiują i wstawiają, bez zależności.
- **Czego to nie znajdzie**, to wiadomość, która trzyma się wszystkich reguł i jest błędna: tu pomaga
  tylko patrzenie.

## Odtwarzany internet

- Lokalne proxy, które odpowiada za 293 feedy z plików przez prawdziwy TLS, czyni dzień workera
  powtarzalnym: te same bajty, walidatory, przekierowania i kompresja dla każdej wersji. Szum sieci
  znika, zostaje program.
- **O to, czego ono nie pokaże, trzeba zapytać prawdziwą usługę.** Dokumentacja Discorda nie wspomina
  o limicie w bajtach, o hostach, które odrzuca, ani o tym, że `nonce` nic nie robi dla webhooków;
  pokazała to godzina z wątkiem do testów ([Dostarczanie wiadomości](delivery.pl.md)). Jedna
  wiadomość edytowana wiele razy mierzy limity bez zaśmiecania wątku.

## Awarie na żądanie

- Lokalne serwery, które rozłączają się przed odpowiedzią, w jej trakcie i po niej, odróżniają
  „niewysłane” od „nikt nie wie”.
- Serwer na gołym gnieździe umie odpowiadać na wszystkie złe sposoby: losowe bajty, nagłówki podwójne
  albo bez dwukropka, nieprawdziwa długość, ucięte dane skompresowane, 150 MB spacji w 150 KB,
  przekierowania na `file:` albo na siebie, 300 wczesnych wskazówek. 22 takie odpowiedzi wokół jednego
  dobrego feedu: liczy się, czy ten dobry i tak wychodzi, czy na czas i ile to wzięło pamięci (45
  przebiegów: zawsze; 306 MB przy kilku bombach naraz, czyli limit 16 MB na odpowiedź razy to, co
  czytane jest jednocześnie).
- Pełny dysk i nieudany `fsync` przez `LD_PRELOAD` ([wątek](https://users.rust-lang.org/t/140017));
  biblioteka, która psuje jedno wywołanie po nazwie pliku, nie wymaga zmian w programie.
- **Psuj w najgorszej chwili.** Webhook, który nie działa przez minutę, w południe nie szkodzi, a o
  18:00, gdy wszystko, co czekało, wychodzi jedną wiadomością, już tak. Przebieg z restartami nie
  zgubił niczego; ten, w którym serwer przestał działać osiem sekund przed godziną wiadomości,
  zgubił 12 z 35 wpisów. Gdy program czeka na jakąś chwilę, właśnie wtedy trzeba wyciągnąć wtyczkę:
  na minutę i na dłużej, niż on próbuje.
- **Nowa rzecz spotyka każde stare ustawienie.** Reguła o wieku wpisu powstała, gdy wpisy wychodziły
  zaraz po przyjściu; w liście wysyłanej raz w tygodniu wyrzucała pięć dni z siedmiu. Dla każdego
  ustawienia, które mówi „jak stary”, „ile” albo „od kiedy”: co ono znaczy tutaj?

## Liczby

- Sekundy CPU i liczba instrukcji z callgrinda, a nie czas zegarowy; mediana z nieparzystej liczby
  przebiegów, wersje na zmianę.
- Mierz działającego workera i to z plikiem stanu, który zapisała ta sama wersja: pierwsze
  sprawdzenie po aktualizacji parsuje wszystko jeden raz.
- `as` z liczby zmiennoprzecinkowej nigdy nie panikuje: zatrzymuje się na końcach typu, a z NaN robi
  0 (od Rusta 1.45). Dlatego cena, która wynosiła 0, a wynosi 5, wzrosła o 9223372036854775807%, bo
  tym jest nieskończoność jako `i64`. Najpierw sprawdź, przez co dzielisz, i zaokrąglaj dopiero po
  porównaniu: grosz zamiast 20 € to po zaokrągleniu „−100%”.
- `--release`, ten sam cel co na produkcji (musl i glibc różnią się alokatorem) i `black_box` wokół
  danych wejściowych ([wątek](https://users.rust-lang.org/t/140697)).
- Dwie kopie repozytorium nie mogą dzielić katalogu `target` przy testach: cargo poznaje, co świeże, po
  czasie plików i jedna z nich bez słowa uruchamia kod drugiej.
- Wynik zbyt dobry jest pomyłką, dopóki się go nie wyjaśni.
