# Feedy w 2026

[English](feeds-2026.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Co robią same źródła, o ile decyduje to o tym, jak czyta je XFeeder. Zmierzone 22 i 23 grudnia 2026,
chyba że link mówi inaczej.

## Inne bajty, te same wiadomości

- 293 feedy zapytane dwa razy w ciągu 200 sekund: 238 odpowiedziało innymi bajtami, **jeden** miał
  coś nowego. Co zmieniało się bez nowości:

| Gdzie | Co |
| --- | --- |
| Steam (każdy feed, każde zapytanie) | czas wygenerowania; host obrazków, na zmianę |
| WordPress | `lastBuildDate`, liczba komentarzy (`slash:comments`) |
| YouTube | liczba wyświetleń i ocen |
| Atom w ogóle | własne `<updated>` feedu |
| Strony | tokeny, numery kompilacji, reklamy |

- W tych samych miejscach brakuje `ETag` i `Last-Modified` albo nic z nich nie wynika. Odpowiedź
  trzeba więc rozpoznawać po tym, z czego powstają wpisy ([`essence.rs`](../../src/essence.rs)), a
  nie po bajtach.

## Źródła, które się zmieniły

- **Reddit** wyłączył feedy RSS 13 listopada 2026, a do marca 2027 zamyka otwarte API
  ([TechCrunch](https://techcrunch.com/2026/09/30/reddit-is-killing-rss-feeds-ending-public-api-access-because-of-ai-bots/)).
  Nie została żadna droga zgodna z jego zasadami.
- **YouTube**: feedy kanałów, które istnieją, odpowiadają nocą godzinami 404 albo 500
  ([Open RSS](https://openrss.org/blog/youtube-your-feeds-are-broken)). Samo 404 nie jest więc
  powodem, żeby od razu porzucić feed. 25 i 26 grudnia było to 503, na 1665 z 1998 zapytań między
  czwartą a dziewiątą rano. Przerwy, które rosną z każdą porażką, tylko pogarszają sprawę:
  [MonitoRSS](https://github.com/synzen/MonitoRSS/blob/main/docs/adr/011-feed-retry-backoff.md)
  znalazł film dziesięć godzin po czasie, choć feed dawno wrócił. XFeeder czeka najwyżej ćwierć tego,
  jak długo feed już zawodzi, a jeden, który wrócił, budzi pozostałe z tej samej strony.
- **Fandom** usunął feedy swoich wiki.
- **GitHub**: feedy Atom działają dalej; API bez tokenu daje 60 zapytań na godzinę.
- Duzi wydawcy budują strony z nowościami jako aplikacje JavaScript bez feedu. Prawie wszyscy mają tę
  listę jako JSON w stronie (`__NEXT_DATA__`) albo pod adresem, o który pyta sama strona.

## Kiedy publikują

- 24% z 7695 wpisów 438 feedów ma datę dokładnie o pełnej godzinie albo o połówce, a 28% o pełnych
  pięciu minutach: program publikuje to, co napisano wcześniej. Sprawdzanie co 30 minut od
  przypadkowej chwili znajduje je po 17 minutach (mediana). Tuż po połówce znajduje je po 4 minutach,
  przy tej samej liczbie sprawdzeń (`Settings.RoundTimes`).
- Nie równo o godzinie: feed powstaje chwilę później i ćwierci tych wpisów nadal brakowało, gdy
  sprawdzenie przyszło 45 sekund po ich czasie albo później. Licząc wszystkie razem, najlepsze jest
  45 do 65 sekund; chwila wyuczona osobno dla każdego feedu wypadła gorzej.
- Niektóre feedy powstają tylko co jakiś czas, cokolwiek mówią ich daty: ten z joemonster.org raz na
  godzinę, gsmManiaK do 68 minut po czasie, wszystko za FeedBurnerem jakieś pół godziny.
- Data może być z innej strefy, niż mówi: strony główne focus.pl i chip.pl nazywają czas w Warszawie
  UTC, więc artykuł przychodzi z przyszłości o godzinę.

## Obrazki

- Obrazki posta Discord wczytuje sam. Z 624 obrazków tych feedów wczytał 620. Reszta: strona, która
  każdemu programowi pokazuje test na człowieka (blender.org), i jeden TIFF. W prawdziwych postach
  doszły do nich amd.com i przez chwilę gry-wideo.pl.
- Gdy feed nie ma obrazka, najpewniejszy jest `og:image` strony.

- Feedy często niosą miniaturę, która ma swój rozmiar w adresie, a strona ma większe:
  `/re/150x150/` na Pepperze i jego siostrzanych serwisach, `/308x/` w WP.pl, `120px-` w Wikimediach
  (są tylko niektóre szerokości; 960 jest).

## Zwyczaje programów, które robią feedy

- **WordPress** kończy każdy wpis linkiem do niego samego, w języku strony: „The post X first appeared
  on Y”, „Artykuł X pochodzi z serwisu Y”. Wtyczki dodają swoje („Jeśli artykuł nie wygląda
  prawidłowo w Twoim czytniku…”). Wspólne mają to, dokąd prowadzą linki.
- **Drupal** wkłada do tekstu tytuł, autora i datę, w elementach `field--name-title`,
  `field--name-uid` i `field--name-created`, a adres strony do guida: `116533 at https://site.example`.
  Strona o dwóch adresach odpowiada raz jednym, raz drugim i każdy link i guid jest nowy.
- **Jekyll, Docusaurus, MkDocs** dokładają link do każdego nagłówka: `¶`, `#` albo niewidoczny znak.
- **Substack, beehiiv** dają na początku film, jako odtwarzacz albo obrazek, który do niego prowadzi.

- **Steam** robi swój RSS z BBCode: nagłówki i tabele to `<div class="bb_h2">`, przycisk to link, którego
  adres kończy się na `style=button`, a każdy link prowadzi przez `linkfilter/?u=`. Samo BBCode ma
  JSON wydarzeń sklepu.
- **Pepper** i jego siostrzane serwisy kończą po 130 znakach; strona ma całą okazję, cenę i kod jako
  JSON dla własnych skryptów. Emotki przychodzą jako `(y)`.
- **Wydawcy** dają jedno zdanie. Tekst jest na stronie albo w pliku JSON, który ona wczytuje.
- Listy często nie są listami: wiersze zaczynające się od `·`, `・`, `●`, `*`, `+` albo `–`, nagłówki w
  nawiasach (`[ MAPS ]`), zdania bez spacji tam, gdzie zginął koniec wiersza, `<sup>`, który gdzie
  indziej jest zwykłym tekstem („CO2”, „10^6”).
- `utm_source` liczy wejścia w newsletterze, a w linku do sklepu płaci autorowi: nie wszystko za `?`
  jest szumem.

## Jeden feed w kilku językach

- Newsy ze Steama i większość list wydawców mają w każdym języku te same wpisy z tymi samymi
  identyfikatorami: z 203 gier na Steamie wszystkie, z tymi samymi linkami i datami. Wpisu nie może
  więc identyfikować tytuł.
- `ETag` bywa wspólny dla wszystkich języków: zapytany o polski z `ETag` angielskiej odpowiedzi Steam
  mówi 304.
- Dzień jest zapisany w języku listy („17 gru 2026”, „26. 12. 10. 오후 3:00”), także w odpowiedziach,
  które są JSON-em.

## Nie wszystko, co mówi feed, jest prawdą

- 77 z 526 feedów ma same streszczenia, a 23 ucina każdy tekst. Nic w feedzie tego nie mówi; mówią to
  długości pięciu wpisów.
- Pamięć podręczna po drodze potrafi raz odpowiedzieć kopią feedu sprzed dziesięciu miesięcy, z HTTP
  200. Wszystkie jej wpisy wyglądają na nowe. Zanim się jej uwierzy, trzeba ją porównać z ostatnią
  listą.

## Co robi dobry feed

Za [listą Kevina Coxa](https://kevincox.ca/2022/05/06/rss-feed-best-practices/) i tym, co psuło się
tutaj:

- Atom albo RSS 2.0 z właściwym typem treści, do znalezienia przez `<link rel="alternate">` w stronie.
- Identyfikator każdego wpisu, który nigdy się nie zmienia, także gdy zmienia się adres albo tytuł.
- Adresy bezwzględne, daty ze strefą, cały tekst.
- Odpowiedź taka sama co do bajtu, dopóki nie ma nic nowego, i 304.
- Stare wpisy zostają na liście przez jakiś czas: czytnik, którego nie było przez dzień, musi je
  znaleźć.
