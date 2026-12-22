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

## Uszkodzenia

- **Rań prawdziwe dokumenty**, zamiast wymyślać zepsute: utnij, powtórz, zamień albo usuń kawałek w
  losowym miejscu, z wypisanym ziarnem. Pytaj o własności, nie o wyniki: żadnej paniki, żadnego
  wpisu z inną tożsamością, żadnego wpisu z dokumentu, który nie jest feedem.
- Znalazło to więcej, niż miało: test własności dla rozpoznanych odpowiedzi wskazał zepsute
  dokumenty, a za nimi stał błąd, przez który całe feedy szły drugi raz.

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
- Pełny dysk i nieudany `fsync` przez `LD_PRELOAD` ([wątek](https://users.rust-lang.org/t/140017));
  biblioteka, która psuje jedno wywołanie po nazwie pliku, nie wymaga zmian w programie.

## Liczby

- Sekundy CPU i liczba instrukcji z callgrinda, a nie czas zegarowy; mediana z nieparzystej liczby
  przebiegów, wersje na zmianę.
- Mierz działającego workera i to z plikiem stanu, który zapisała ta sama wersja: pierwsze
  sprawdzenie po aktualizacji parsuje wszystko jeden raz.
- `--release`, ten sam cel co na produkcji (musl i glibc różnią się alokatorem) i `black_box` wokół
  danych wejściowych ([wątek](https://users.rust-lang.org/t/140697)).
- Wynik zbyt dobry jest pomyłką, dopóki się go nie wyjaśni.
