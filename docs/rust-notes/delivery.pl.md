# Dostarczanie wiadomości

[English](delivery.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Post nie może przyjść dwa razy i nie powinien zginąć. Obu rzeczy naraz nikt nie obieca; oto co
zostaje.

## Dwa razy albo wcale

- Gdy zapytanie wyszło, a odpowiedź nie wróciła, **nikt nie może wiedzieć**, czy dotarło. Ponowne
  wysłanie grozi drugim postem, niewysłanie jego utratą. Wybierz jedno świadomie, dla każdego kroku.
- Co *nie* zostawia tej wątpliwości: połączenie w ogóle nie powstało albo wrócił status błędu.
  hyper odróżnia jedno od drugiego; sam limit czasu nie.
- Sprawę załatwiłby klucz idempotencji, jeśli druga strona go ma. Discord ma dla botów `nonce` z
  `enforce_nonce`. **Webhooki go ignorują**: dwa posty z tym samym nonce dały dwie wiadomości
  (sprawdzone 22 grudnia 2026). Telegram nie ma nic takiego.
- Recenzja usługi webhooków na forum wylicza typowe braki: jedna zła dostawa kładzie całą usługę
  (`expect` po drodze), brak limitu treści i kolejki, budzenie przez odpytywanie
  ([HookForge](https://users.rust-lang.org/t/143990)).

## Pliki

- Podmiana atomowa: nowy plik w tym samym katalogu (utworzony z `create_new` i od razu z docelowymi
  prawami), zapis, `fsync`, `rename`, `fsync` katalogu. Pominięcie jednego kroku gubi plik przy
  jakiejś awarii.
- Plik, w którym jest wszystko i który jest podmieniany po każdej rzeczy, kosztuje liczbę rzeczy razy
  rozmiar. Pierwsze sprawdzenie 300 feedów zapisywało każdy z nich obok 2,8 MB historii i dało 1441 MB
  zapisu. Bazy danych każą kilku zmianom czekać na jeden `fsync`
  ([group commit](https://docs.rs/crate/fsys/0.9.8)). Czekać może to, co następne uruchomienie i tak
  ustali od nowa; wysłany post jest zapisywany od razu, a to, co czekało, idzie razem z nim: 17 MB.
- Największa grupa wśród 44 błędów bezpieczeństwa znalezionych w 2026 w coreutils w Ruście: ścieżka
  sprawdzona w jednym wywołaniu i użyta w następnym. Blisko tego: prawa nadane, gdy plik już był
  ([Bugs Rust won't catch](https://corrode.dev/blog/bugs-rust-wont-catch/)).
- Błędy dysku da się testować: biblioteka z własnym `write` albo `fsync`, wczytana przez
  `LD_PRELOAD`, zawodzi wtedy, gdy chce tego test ([wątek](https://users.rust-lang.org/t/140017)).

## Co naprawdę przyjmuje Discord (zmierzone 22 grudnia 2026)

| Reguła | Limit | Co się dzieje powyżej |
| --- | --- | --- |
| Tekst wiadomości, wszystkie pola razem | 4000 znaków (punktów kodowych) | 400 |
| Cała wiadomość, razem z adresami | około 10 240 bajtów UTF-8 | 413; edycja dostaje 500 |
| Adres przycisku | 512 znaków | 400 dla całego posta |
| Adres obrazka | 2048 znaków | 400 dla całego posta |
| Host | litery, cyfry i myślniki w środku, końcówka z co najmniej dwóch liter, `localhost`, adres IP | 400 dla całego posta |
| Spacja w adresie | nieprzyjmowana, `%20` tak | 400 dla całego posta |

- 4000 znaków po chińsku, japońsku albo koreańsku to 12 000 bajtów: za dużo.
- Błąd 400 dla wiadomości w Components V2 mówi tylko `{"components":["0"]}`, bez wskazania adresu.
  Dlatego odrzucony post jest wysyłany jeszcze raz jako sam tekst.
- Obrazki Discord pobiera sam, sekundę lub dwie po poście. `loading_state` zapisanej wiadomości
  mówi, jak poszło: 2 wczytany, 3 nie; 2 z szerokością 0 to też niewczytany. Pokazuje JPEG, PNG,
  WebP, GIF, AVIF, MP4 i WebM, a nie SVG, ICO, TIFF, BMP, HEIC, JPEG 2000 ani PSD.
- Wątek, którego nie ma: 400 z kodem 10003. Wiadomość, której nie ma: 404 z kodem 10008.
- `x-ratelimit-remaining` i `x-ratelimit-reset-after` przychodzą z każdą odpowiedzią: dwanaście
  postów pod rząd w ich tempie nie dostało ani jednego 429. Jednemu nadawcy to wystarcza. Kilku na
  tym samym webhooku musi liczyć też posty w drodze: odpowiedź, która mówi, ile zostało, przychodzi
  ćwierć sekundy po tym, jak następny już sprawdził. Ze 150 postów z pięciu kanałów naraz odrzuconych
  zostało 76, a żaden, odkąd każdy zajmuje swoje miejsce przed wysłaniem.
- Drugi limit należy do kanału (albo wątku), wspólnie dla wszystkich webhooków, i żaden nagłówek go
  nie zapowiada: 30 postów naraz, a potem jeden na 2 s. Zmierzone na 1200 postach 23 grudnia 2026:
  44 przyjęte w pierwszych 30 s, potem po 15 na każde 30 s. Odmowa ma
  `x-ratelimit-scope: shared`, choć w kubełku webhooka są jeszcze wolne zapytania, a `retry_after`
  w treści to czekanie w sekundach (`x-ratelimit-reset-after` nadal dotyczy webhooka). Kto próbuje
  ponownie po sekundzie, trafia na nią raz za razem: odrzucona była połowa zapytań. Kubełek
  prowadzony po swojej stronie (30 miejsc, jedno wraca co 2 s, poprawiany przy każdej odmowie)
  trafia na nią raz.

## Jak post wygląda (obejrzane 1 stycznia 2027)

Post może być poprawny i mimo to wyglądać źle. To pochodzi z nagrania 350 postów w aplikacji na
komputerze, obejrzanego linia po linii, i z policzenia tego samego w 8350 postach.

| Co | Co robi z tym aplikacja | Co pomaga |
| --- | --- | --- |
| Link z wielu słów w środku zdania | To jeden kawałek: zaczyna się w osobnej linii, przed nim jest dziura, a to, co dalej, też schodzi niżej | W zdaniu najwyżej 45 znaków: link stoi na pierwszych słowach, reszta jest zwykłym tekstem. Dłuższy miały 194 posty |
| Czas (`<t:…:R>`) | Też jeden kawałek, który potrafi odejść od nawiasu przed sobą | Jeden czas względny w linii: z dwóch dat tylko najbliższa mówi, za ile |
| `1 299 zł`, `EUR 20` | Złamane na spacji | Twarde spacje między tysiącami i przed walutą |
| Emoji narysowane na ciemno (🎮) | Niewidoczne na ciemnym motywie | Takie z własnym kolorem |
| Obrazek jako spoiler | Ostry dla każdego, kto w ustawieniach ma pokazywanie spoilerów | Nic: rozmazany to nie ukryty. Kto nie chce żadnych, filtruje kategorię `Sensitive` |
| Część do rozwinięcia (typ 24) | Otwiera się i zamyka jak należy; w środku od 1 do 10 komponentów, etykieta do 100 znaków | Tekst w środku liczy się do 4000 znaków, a komponenty do 40 w wiadomości. Może ją wysłać webhook bez aplikacji |
| Adres pliku dźwiękowego | Odtwarzacz, ale tylko w wiadomości bez komponentów układu i bez własnego embeda | Inne adresy w tej wiadomości stoją w `<…>`, bo inaczej podgląd dostanie któryś z nich |

- Niczego z tego nie widać w odpowiedzi API. Posty narysowane z zapisanych wiadomości pokazują, co
  jest nie tak z tekstem, ale nie to, gdzie aplikacja łamie linię: do tego trzeba było jej samej.
- To, co wygląda na błąd jednego posta, jest brakującą regułą. Najpierw warto ją policzyć w kilku
  tysiącach postów, wtedy widać, czy jest jej warta: 50 z 58 postów z dwiema datami, 11 z 8350 ze
  słowami wpadającymi na link.

## W XFeederze

- `src/breaks.rs` ma reguły dla linków i liczb, `Settings.TidyPosts: false` je wyłącza.
- Post bez odpowiedzi liczy się jako wysłany (`Settings.RetryUnconfirmed` to odwraca).
- Historia jest zapisywana po każdym potwierdzonym poście, przed następnym, więc awaria może
  powtórzyć najwyżej jeden post.
- Jeden worker na `cache.json`, pilnowany plikiem blokady.
