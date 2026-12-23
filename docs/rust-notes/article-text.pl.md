# Tekst artykułu

[English](article-text.md) · **Polski** · [Wszystkie notatki](README.pl.md)

Post pokazuje kilkaset znaków artykułu. Feed daje je z tym, co serwis dokłada od siebie, albo daje sam
tytuł i trzeba przeczytać stronę. Co pomaga znaleźć tekst i co zostało zmierzone na około 12 000
wpisów z 526 feedów i na 342 stronach.

## Gotowe narzędzia

- Większość crate'ów w Ruście to przekłady trybu czytania Mozilli: oceniają elementy po tym, ile mają
  tekstu, a jak mało linków ([dom_smoothie](https://docs.rs/crate/dom_smoothie/latest),
  [readabilityrs](https://github.com/theiskaa/readabilityrs),
  [libreadability](https://docs.rs/libreadability)).
- [rs-trafilatura](https://docs.rs/rs-trafilatura) najpierw rozpoznaje rodzaj strony (artykuł, forum,
  produkt, dokumentacja, …) i dla każdego ma osobne reguły. Autor podaje F1 0,859 na 1497 stronach
  różnych rodzajów, wobec 0,792 pythonowego oryginału. Narzędzie mówi też, jak bardzo jest pewne
  wyniku, co jest dobrym pomysłem dla programu, który może się bez tekstu obejść.
- W XFeederze nie ma żadnego: post potrzebuje pierwszych akapitów, a nie całego artykułu w idealnym
  porządku, a parser (html5ever) i tak już jest. Na stronach XFeedera nie były z nim porównane.

## Gdzie jest tekst

- Na większości stron trafne jest `<article>` albo `<main>`. Pułapki: kilka `<article>` (po jednym na
  część albo zajawki innych tekstów), cytat dłuższy od wpisu, w którym stoi, temat na forum, w którym
  najdłuższa odpowiedź wygrywa z pytaniem.
- Strony bez akapitów często podają cały tekst wyszukiwarkom (`articleBody` w JSON-LD). Najpierw
  spójrz na `isAccessibleForFree`.
- Stronę czyta się do limitu (tutaj 1 MB). Ostatni kawałek jest wtedy ucięty w połowie i lepiej go
  pominąć.

## Co tekstem nie jest

Reguły, które się utrzymały, nie znają słów, tylko miejsca i kształty:

- **Dokąd prowadzi link.** Ostatni wiersz, którego jedyne linki prowadzą do samego wpisu albo na
  stronę główną, mówi „Artykuł X pochodzi z serwisu Y”, w każdym języku.
- **Co się powtarza.** Pierwsze albo ostatnie zdanie, które ma jedna trzecia wpisów feedu, jest od
  serwisu, nie od artykułu. Na stronach wystarczą akapity dwóch ostatnich artykułów serwisu, trzymane
  jako skróty. Dwa wyjątki: akapit, w którym słowa się powtarzają, ale link jest za każdym razem inny,
  i informacja o reklamie, która musi zostać.
- **Co czytelnik widzi gdzie indziej.** Data, autor, „3 min read”: pierwsze dwa post pokazuje na dole.
  Ale tylko, gdy są te same. „Winter Update – 22 December 2026” wygląda dokładnie jak „Jane Doe –
  22 December 2026”.
- **Czym jest element.** `<nav>`, `<button>` i `<svg>` w feedzie to spis treści, „Copy to clipboard” i
  wykres, którego litery przychodzą po jednej. Przycisk w środku zdania jest jego częścią.
- **Listy nazw klas** (`related-posts`, `share`) pomagają, ale z ograniczeniem: nic, co zabrałoby
  większą część tekstu.

## Zwykły tekst

- Łamanie wiersza co 72 znaki (maile, opisy commitów) nie pochodzi od autora. Należy do zawijania, gdy
  następne słowo nie zmieściłoby się przed nim; miarą jest najdłuższy wiersz tekstu. Listy, cytaty,
  kod i „Nazwa: wartość” zachowują swoje wiersze.
- Tekst zabezpieczony dwa razy pokazuje `&apos;`. Jeszcze jedno rozkodowanie jest bezpieczne tylko tam,
  gdzie nikt nie mógł tego napisać celowo, na przykład między dwiema literami: artykuły o HTML są
  pełne prawdziwych encji.

## Jak pracować nad takimi regułami

- Trzymaj feedy i strony na dysku i porównuj każdy tekst przed zmianą i po niej, obok siebie. Prawie
  każda reguła zmieniła też coś, o czym nikt nie pomyślał, i została zawężona po pierwszym porównaniu:
  „Updated Steamworks & Steamclient” to nie „Updated by”, a wiersz będący samym linkiem to nie
  zawinięte zdanie.
- Czytaj wynik tak jak czytelnik, na czacie. „Comments” jako cały tekst posta albo „2 min read” jako
  pierwszy wiersz to błędy, których nie szukał żaden test.
- To, po czym rozpoznaje się wpis, nigdy nie może przechodzić przez te reguły. XFeeder zna wpisy bez
  linku po skrócie ich krótkiego tekstu, dlatego ten zostaje taki, jaki ma feed.
- Jeden przełącznik na wszystkie (`Settings.TidyPosts`) i test, że teksty przy wyłączonym są takie jak
  przedtem.

## W XFeederze

`src/full_text.rs` (strony), `src/parsers.rs` (`without_edges`), `src/refrain.rs`, `src/byline.rs`,
`src/wrapped.rs`, `src/discussion.rs` i `src/text.rs`.
