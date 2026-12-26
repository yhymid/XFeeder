# Strony z aktualnościami bez feedu

[← Spis](README.pl.md) · [English](pages.md)

Sprawdzone **2026-12-26** zwykłymi publicznymi zapytaniami GET, przed każdą stroną jej `robots.txt`. Te strony nie mają feedu. XFeeder (gałąź `Beta`, od 960c03f) czyta je po linkach: wystarczy adres strony w `RSS`, bez selektorów i bez klucza. Jak to działa, co jest nowością, a co nie, opisuje [docs/pages.pl.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/pages.pl.md).

- **Wpisy**: ile ich strona pokazuje naraz i ile z nich ma dzień.
- `#links` na końcu adresu: czytaj od razu linki, bez szukania feedu przy pierwszym sprawdzeniu.
- Dzień, obrazek i pierwsze zdania, których nie ma lista, pochodzą ze strony nowego artykułu (od Bety 2b1e3d2); `"FullText": true` dodaje cały artykuł.

## Gry

| Gra | Adres | Wpisy | Najnowszy | O czym |
|---|---|---|---|---|
| Cyberpunk 2077 | https://www.cyberpunk.net/pl/news/ | 17, wszystkie z dniem | 2026-12-20 | po polsku: aktualizacje i patch notes, seriale, konkursy; po angielsku `/en/news` |
| Wiedźmin 3 i 4 | https://www.thewitcher.com/pl/news#links | 12, wszystkie z dniem | 2026-12-20 | po polsku: aktualizacje Remastera, zapowiedzi czwartej części |
| Wild Rift | https://wildrift.leagueoflegends.com/pl-pl/news/#links | 7, wszystkie z dniem | 2026-12-23 | po polsku: opisy patchy |
| ARC Raiders | https://arcraiders.com/news | 12, wszystkie z dniem | 2026-12-22 | sklep, aktualizacje; patch notes ma też Steam 1808500 |
| Marvel Rivals | https://www.marvelrivals.com/news/ | 9, wszystkie z dniem | 2026-12-23 | patch notes, turnieje; ma je też Steam 2767030 |
| Supercell (Brawl Stars, Clash Royale, Clash of Clans) | https://supercell.com/en/news/ | 6, wszystkie z dniem | 2026-12-10 | firma i silnik; nowe wersje gier: [android.pl.md](android.pl.md) |
| VALORANT: esport | https://www.vlr.gg/news | 30, wszystkie z dniem | 2026-12-25 | wyniki, transfery, składy |
| Nintendo: What's New | https://www.nintendo.com/us/whatsnew/ | 30, bez dni | — | nowości ze Switcha, wyprzedaże, dema |

## Sztuczna inteligencja

| Źródło | Adres | Wpisy | Najnowszy | O czym |
|---|---|---|---|---|
| Anthropic | https://www.anthropic.com/news | 24, wszystkie z dniem | 2026-12-21 | nowe modele Claude, badania, ogłoszenia |
| Cohere | https://cohere.com/blog | 20, wszystkie z dniem | 2026-12-23 | modele i narzędzia dla firm |
| Artificial Analysis | https://artificialanalysis.ai/articles | 12, wszystkie z dniem | 2026-12-24 | porównania nowych modeli; wystarcza sam adres, wpis `HtmlLists` z [ai.pl.md](ai.pl.md) nie jest już potrzebny |

## Po polsku

| Źródło | Adres | Wpisy | O czym |
|---|---|---|---|
| pulsar (Polityka) | https://www.projektpulsar.pl/ | 60, dzień ma 5 | nauka: artykuły i podcast |

## Na żywo na Twitchu

Twitch nie ma feedów, ale strona kanału mówi, kiedy nadaje (od Bety 931788e): jeden post, gdy zaczyna się transmisja, z tytułem, kategorią i kadrem. `#list` na końcu adresu daje zamiast tego ostatnie filmy. Sprawdzone 26.12.2026, robots.txt pozwala czytać strony kanałów.

| Kanał | Adres | O czym |
|---|---|---|
| Riot Games | https://www.twitch.tv/riotgames | LoL Esports |
| VALORANT | https://www.twitch.tv/valorant | własny kanał gry, VCT |
| ESL Counter-Strike | https://www.twitch.tv/eslcs | IEM i Pro League; powtórki prawie cały czas |
| Games Done Quick | https://www.twitch.tv/gamesdonequick | speedruny, AGDQ w styczniu i SGDQ latem |
| The Game Awards | https://www.twitch.tv/thegameawards | gala w grudniu |
| Xbox | https://www.twitch.tv/xbox | pokazy |
| PlayStation | https://www.twitch.tv/playstation | State of Play |

## Do skopiowania

```json
{
  "Settings": { "Language": "pl" },
  "channels": {
    "Gry po polsku": {
      "Webhook": "${DISCORD_WEBHOOK_GRY}",
      "TimeChecker": 30,
      "OgImage": true,
      "RSS": [
        "https://www.cyberpunk.net/pl/news/",
        "https://www.thewitcher.com/pl/news#links",
        "https://wildrift.leagueoflegends.com/pl-pl/news/#links"
      ]
    }
  }
}
```

Strony są większe niż feedy (Anthropic 350 KB, Wild Rift 480 KB), a piszą najwyżej kilka razy dziennie: `TimeChecker` 30 wystarcza.

## Nie do odczytania

| Strona | Co było 2026-12-26 |
|---|---|
| Runway (`runwayml.com/news`), Midjourney (`midjourney.com/updates`) | stronę rysuje skrypt, w HTML nie ma listy |
| FACEIT, Culture.pl | odpowiadają programom 403 |
| Call of Duty | z maszyny w chmurze nie odpowiada; `HtmlLists` w [games/publishers.pl.md](games/publishers.pl.md) |
