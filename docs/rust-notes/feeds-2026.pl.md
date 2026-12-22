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
  powodem, żeby od razu porzucić feed.
- **Fandom** usunął feedy swoich wiki.
- **GitHub**: feedy Atom działają dalej; API bez tokenu daje 60 zapytań na godzinę.
- Duzi wydawcy budują strony z nowościami jako aplikacje JavaScript bez feedu. Prawie wszyscy mają tę
  listę jako JSON w stronie (`__NEXT_DATA__`) albo pod adresem, o który pyta sama strona.

## Obrazki

- Obrazki posta Discord wczytuje sam. Z 624 obrazków tych feedów wczytał 620. Reszta: strona, która
  każdemu programowi pokazuje test na człowieka (blender.org), i jeden TIFF. W prawdziwych postach
  doszły do nich amd.com i przez chwilę gry-wideo.pl.
- Gdy feed nie ma obrazka, najpewniejszy jest `og:image` strony.

## Co robi dobry feed

Za [listą Kevina Coxa](https://kevincox.ca/2022/05/06/rss-feed-best-practices/) i tym, co psuło się
tutaj:

- Atom albo RSS 2.0 z właściwym typem treści, do znalezienia przez `<link rel="alternate">` w stronie.
- Identyfikator każdego wpisu, który nigdy się nie zmienia, także gdy zmienia się adres albo tytuł.
- Adresy bezwzględne, daty ze strefą, cały tekst.
- Odpowiedź taka sama co do bajtu, dopóki nie ma nic nowego, i 304.
- Stare wpisy zostają na liście przez jakiś czas: czytnik, którego nie było przez dzień, musi je
  znaleźć.
