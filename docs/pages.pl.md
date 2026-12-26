# Strony bez feedu

*[English version](pages.md)*

Wpisz adres strony w `RSS`, tak jak pokazuje go przeglądarka. XFeeder próbuje po kolei:

1. **Feed, który strona podaje** w swoim `<head>`, albo ten, do którego prowadzi jej adres (pakiet, gra,
   tag).
2. **To, co strona mówi wyszukiwarkom**: ceny, ogłoszenia, mieszkania, wydarzenia
   ([prices.pl.md](prices.pl.md)).
3. **Feed, którego nikt nie podaje**: linki na stronie, blog serwisu, typowe adresy. Najwyżej 14 zapytań,
   raz na tydzień.
4. **Linki strony** (ten poradnik).

`xfeeder preview ADRES` pokazuje, co znalazł i jak. Nic nie trzeba ustawiać; `Settings.PageLists: false`
wyłącza 2 i 4, a `Settings.FindFeeds: false` wyłącza 3.

## Strona czytana po linkach

Strona z aktualnościami to lista takich samych bloków, każdy z linkiem do osobnej strony i tekstem długim
jak tytuł. XFeeder znajduje tę listę po jej budowie (`src/page_links.rs`), bez selektorów, i bierze
z każdego bloku tytuł, dzień, obrazek i pierwsze zdania. Menu, stopki, boczne kolumny i „najczęściej
czytane" pomija. Ze strony głównej serwisu czyta wszystkie listy, z każdej innej tylko najdłuższą, najwyżej
60 wpisów.

Sprawdzone 2026-12-25, za każdym razem samym adresem:

| Strona | Wpisy | W tym z dniem / z obrazkiem |
|---|---|---|
| `https://www.anthropic.com/news` | 24 | 24 / 3 |
| `https://cohere.com/blog` | 20 | 20 / 20 |
| `https://artificialanalysis.ai/articles` | 12 | 12 / 12 |
| `https://supercell.com/en/news/` | 6 | 6 / 6 |
| `https://www.cyberpunk.net/en/news` | 17 | 17 / 17 |
| `https://www.arcraiders.com/news` | 12 | 12 / 12 |
| `https://www.marvelrivals.com/news/` | 9 | 9 / 9 |
| `https://www.vlr.gg/news` (esport VALORANT) | 30 | 30 / 0 |
| `https://www.nintendo.com/us/whatsnew/` | 30 | 0 / 30 |
| `https://www.projektpulsar.pl/` | 60 | 5 / 58 |

Czego o nowym artykule nie mówi lista, to mówi jego własna strona: XFeeder pyta ją raz, tuż przed
postem, o dzień, obrazek, pierwsze zdania i tytuł, który był ucięty. Nic nie trzeba ustawiać.
Z `"FullText": true` post ma cały artykuł.

## Co jest nowe, a co nie

- Wpisem jest adres linku. Nowy tytuł, inne miejsce na stronie ani nowy wygląd niczego nie wysyłają.
- To, co raz było na stronie, nigdy nie jest znowu nowe: do 200 adresów, które zniknęły, zostaje
  zapamiętanych.
- Wpis z dniem sprzed ponad tygodnia nie wychodzi, tak samo jak ten, który pojawia się na końcu długiej
  strony: przesunął się z następnej.
- Dzień wpisu, przy którym go nie ma, XFeeder sprawdza na stronie artykułu (najwyżej dziesięć przy jednym
  sprawdzeniu). Po nim poznaje stary artykuł, który serwis pokazuje znowu, i go nie wysyła. Gdy i ta
  strona nic nie mówi, liczy się godzina, o której link został znaleziony.
- Gdy na stronie nie ma nic z ostatniej listy (przerwa techniczna, inny serwis), to, co na niej teraz jest,
  nie jest nowością.

Ten sam adres z `#links` na końcu (`https://example.com/news#links`) czyta linki także wtedy, gdy strona
podaje feed: dla działu serwisu, którego feed ma wszystko, albo gdy feed się spóźnia.

Strona jest większa niż feed (anthropic.com: 350 KB). `"TimeChecker": 30` często wystarcza dla aktualności,
a 60 dla bloga.

## Gdy to nie działa

| Co widać | Co zrobić |
|---|---|
| „No data from feed": stronę rysuje skrypt, a jej HTML nie ma linków | Poszukaj w przeglądarce, w karcie sieci, JSON-a, który strona wczytuje: [`JsonLists`](json-lists.pl.md). Albo czytaj ją przeglądarką: [`Scrapling`](configuration.pl.md). |
| Czytana jest inna lista ze strony | Adres samego działu (`/news`, `/blog`, kategoria) albo [`HtmlLists`](configuration.pl.md) z selektorem bloków. |
| Serwis nie wpuszcza programów (403) | Zostaw go. |
