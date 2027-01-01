# Źródła XFeedera: skąd brać aktualizacje gier, sterowników i aplikacji i co warto czytać

[English](README.md) · **Polski**

W tej gałęzi **nie ma kodu bota**. Jest tu posegregowana baza linków do śledzenia aktualizacji: patch notes, sterowniki, darmowe gry, listy zmian silników i narzędzi AI, a od grudnia 2026 także strony warte czytania. Przy każdym wpisie są: skąd pochodzą dane, w jakim formacie, jak je filtrować i czy działały przy ostatnim sprawdzeniu.

Kod bota jest w gałęziach [`main`](https://github.com/yhymid/XFeeder/tree/main) i [`Beta`](https://github.com/yhymid/XFeeder/tree/Beta).

Każdy plik ma wersję polską i angielską.

## Spis treści

| Plik | Co jest w środku | Wpisów |
|---|---|---|
| [games/steam.pl.md](games/steam.pl.md) | Gry na Steamie: trzy źródła Steama, odróżnianie łatek od newsów, obrazki i wszystkie gry ze sprawdzonym AppID | 203 gry |
| [games/publishers.pl.md](games/publishers.pl.md) | Gry spoza Steama albo z lepszym źródłem niż Steam: Riot, Blizzard, Mojang, HoYoverse, EA, Ubisoft, Activision, Epic, Bungie, Jagex, GGG, Wargaming, Square Enix i inni | 49 gier |
| [games/polish.pl.md](games/polish.pl.md) | Które gry mają newsy po polsku: na Steamie i we własnych listach wydawców, z adresami | 49 gier na Steamie, 31 list |
| [free-stuff.pl.md](free-stuff.pl.md) | Darmowe gry: Epic, Steam (do zatrzymania i darmowe weekendy), GOG, Xbox PC Game Pass (nowe / wkrótce / znikające / EA Play), GamerPower dla innych sklepów | 4 sklepy + GamerPower |
| [status.pl.md](status.pl.md) | Czy działa? Awarie i prace serwisowe: Riot, PlayStation, Xbox, Nintendo i 33 usługi ze Statuspage (Epic, Discord, Twitch, GitHub, OpenAI, …) | 37 usług |
| [warnings.pl.md](warnings.pl.md) | Ostrzeżenia przed pogodą, stanem rzek i innymi zagrożeniami: Polska według powiatów (IMGW, RSO), 39 krajów według regionów (MeteoAlarm), trzęsienia ziemi, zorza | 46 list |
| [calendars.pl.md](calendars.pl.md) | Kalendarze: post, gdy coś się zaczyna. Ligi i kluby piłkarskie, Formuła 1, skoki narciarskie, UFC, League of Legends, starty rakiet, nocne niebo, wyprzedaże na Steamie, dni wolne, wydania programów | 31 kalendarzy |
| [json-apis.pl.md](json-apis.pl.md) | API bez feedu: ProtonDB, anti-cheaty na Linuksie, Hacker News według słowa, starty rakiet, NBP, powietrze, ceny na GOG, nowe ustawy | 9 API |
| [drivers.pl.md](drivers.pl.md) | NVIDIA Game Ready / Studio / Linux, AMD Radeon i chipset, Intel Arc i Arc Pro, Mesa | 9 źródeł |
| [ai.pl.md](ai.pl.md) | Claude, ChatGPT / OpenAI, Gemini, GitHub Copilot, Cursor, Ollama, OpenClaw, Grok, Artificial Analysis | 17 źródeł |
| [game-dev.pl.md](game-dev.pl.md) | Unreal Engine, Unity, Roblox, Blender, OBS Studio, Godot (4.x / 3.x, stabilne / testowe), s&box | 7 narzędzi |
| [software.pl.md](software.pl.md) | Nowe wersje programów, pakietów, modeli AI i modów: Arch Linux, AUR, Flathub, npm, crates.io, PyPI, endoflife.date, Hugging Face, dodatki Firefoksa, Modrinth, GameBanana, Open VSX, App Store, Warsztat Steam | 102 adresy |
| [android.pl.md](android.pl.md) | Aplikacje na Androida: gdzie nowa wersja, beta i alpha są najszybciej. Porównanie Google Play, własnych list Discorda i Chrome'a, Uptodown, APKMirror i innych, z godzinami | 80 adresów |
| [prices.pl.md](prices.pl.md) | Ceny, ogłoszenia, mieszkania, praca, wydarzenia: strony bez feedu, które XFeeder czyta z tego, co mówią wyszukiwarkom. Skąpiec, Morele, PlayStation Store, Xbox, GOG, OLX, Allegro Lokalnie, Gratka, eBilet i inne | 30 adresów |
| [pages.pl.md](pages.pl.md) | Strony z aktualnościami bez feedu, które XFeeder czyta po linkach: Cyberpunk 2077, Wiedźmin i Wild Rift po polsku, ARC Raiders, Marvel Rivals, Anthropic i inne; do tego kanały na Twitchu, post gdy zaczynają nadawać | 12 stron, 7 kanałów |
| [alerts.pl.md](alerts.pl.md) | Słowo w dowolnym z twoich feedów: gotowe filtry na to, co nie ma własnego feedu, policzone na 19 451 wpisach | 8 powiadomień |
| [speed.pl.md](speed.pl.md) | Po jakim czasie artykuł jest w feedzie: zmierzone na 1200 artykułach, od „od razu” do ponad godziny, i o których minutach strony publikują | 50 feedów |
| [tracked.pl.md](tracked.pl.md) | Co XFeeder śledzi na produkcji: polskie newsy, darmowe gry, repozytoria, YouTube, Steam (ze SteamDB) | 49 feedów |
| [reading/polish.pl.md](reading/polish.pl.md) | Strony po polsku: bezpieczeństwo, technologia, gry, przeceny, nauka, ciekawostki | 71 feedów |
| [reading/tech.pl.md](reading/tech.pl.md) | Wiadomości o technologii, Linux i Steam Deck, sprzęt, telefony, bezpieczeństwo, własny serwer | 76 feedów |
| [reading/programming.pl.md](reading/programming.pl.md) | Rust, inżynieria oprogramowania, AI, tworzenie gier, sieć WWW | 72 feedy |
| [reading/games-deals.pl.md](reading/games-deals.pl.md) | Newsy o grach, pakiety, przeceny i jak dostawać tylko naprawdę gorące okazje | 21 feedów |
| [reading/curiosities.pl.md](reading/curiosities.pl.md) | Nauka, kosmos, historia, sztuka i osobliwości | 47 feedów |
| [reading/leisure.pl.md](reading/leisure.pl.md) | Czas wolny: filmy, seriale, anime, muzyka, sport, szachy, planszówki i kuchnia, po polsku i po angielsku | 15 feedów |
| [reading/youtube.pl.md](reading/youtube.pl.md) | Kanały YouTube, po polsku i po angielsku | 46 kanałów |
| [index.pl.md](index.pl.md) | Wszystkie gry, narzędzia, sterowniki i sklepy od A do Z, z informacją, czy XFeeder czyta to już dziś (test z 2026-11-23) | 298 wierszy |
| [notes/feed-quirks.pl.md](notes/feed-quirks.pl.md) | Dziwactwa prawdziwych feedów: formaty, daty, blokady, limity odpytywania | — |

## Zasady bazy

1. **Najpierw źródła oficjalne.** Kanał, API albo strona wydawcy zawsze są na pierwszym miejscu. Kanały społeczności mogą zniknąć w każdej chwili, więc są tylko zapasem i są tak oznaczone.
2. **Każdy link został otwarty.** W wierszu jest kod HTTP i data sprawdzenia. Niesprawdzone przypuszczenia mają ❓ albo „not tested”.
3. **Żadnych danych skopiowanych z innych botów.** Istnieją podobne boty na Discorda, ale nic tutaj nie pochodzi z ich stron, katalogów, tekstów ani ikon. Każde źródło należy do wydawcy.
4. **Tylko publiczne zapytania GET.** Bez logowania, kluczy API, prywatnych API i obchodzenia płatnych dostępów.

## Oznaczenia

| Znak | Znaczenie |
|---|---|
| ✅ 200 | otwarte w dniu sprawdzenia, zwróciło to, co opisano |
| ⚠️ | działa, ale jest kruche: format często się zmienia albo dane są niepełne |
| ❌ | brak oficjalnego źródła albo blokada |
| ❓ | jeszcze niezbadane |
| ↪ | przekierowanie: trzeba wpisać nowy adres |
| **RSS / Atom** | XFeeder czyta to już dziś, najwyżej z wpisem w `Filters` |
| JSON / NEXT / HTML / MD | potrzebny adapter w XFeederze (planowany; [index.pl.md](index.pl.md) pokazuje, które już czyta): czysty JSON, JSON w `__NEXT_DATA__`, lista w HTML albo lista zmian w Markdown |

## Jak użyć linku w XFeederze już teraz

Każdy wiersz oznaczony **RSS** albo **Atom** wpisujesz po prostu do listy feedów kanału w `config.json`. Jeśli wiersz podaje filtr, dodajesz też filtr:

```json
{
  "Webhook": "${DISCORD_WEBHOOK_MAIN}",
  "RSS": ["https://github.com/ollama/ollama/releases.atom"],
  "Filters": { "Exclude": ["/-rc\\d+/"], "Fields": ["title"] }
}
```

Każda gra ze Steama działa tak samo, przez RSS sklepu: `https://store.steampowered.com/feeds/news/app/<AppID>/`.

Dla strony, której nie ma na żadnej liście, wystarczy jej adres: Beta XFeedera sama znajdzie feed (`"RSS": ["https://sekurak.pl/"]`). Sprawdzone 23.12.2026 na stronach głównych 252 serwisów z [reading/](reading/tech.pl.md): 237 prowadzi do feedu, większość pozostałych odrzuca każde zapytanie. `xfeeder preview https://sekurak.pl/` pokazuje, który to feed.

Źródła JSON, HTML i Markdown są tu opisane, żeby mogły z nich korzystać planowane trackery XFeedera.

## Aktualizowanie

- Ostatnie pełne sprawdzenie: **2026-11-23**; strony z `reading/`: **2026-12-23** (23 z nich 2027-01-01), po dwa posty z każdej aż do formatu Discorda.
- Gdy link przestanie działać, dopisz w jego wierszu nowy status i datę zamiast go kasować. Dzięki temu widać historię.
- Przy nowym źródle zapisz: adres, format, jak odróżnić łatki od innych postów, stały identyfikator do rozpoznawania duplikatów, otrzymany kod HTTP i źródło zapasowe.
