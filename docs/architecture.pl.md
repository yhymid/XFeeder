# Architektura (Rust, 3.0)

[English](architecture.md) · **Polski**

Jeden plik wykonywalny, dwa tryby: **worker** (domyślny) i **dashboard**
(`xfeeder dashboard`). Nie dzielą pamięci; dashboard edytuje `config.json`/`.env`,
czyta zrzuty telemetrii workera, `sent.json` i dziennik systemd, a prośby dla workera
zostawia w `requests/`.

```
config.json + .env ──► config ──► app (harmonogram) ──► potok feedów ──► wysyłka
                                     │                  │  http / scrapling │  discord / telegram
                                     ▼                  ▼                   ▼
                                  telemetria        stan (cache.feeds.json, cache.json)
                                     │
                                     ▼
              config.json.{network,activity}-runtime.json ◄── dashboard (axum)
                                                                   │
              app (co takt 30 s) ◄── requests/*.json ◄─────────────┘  Sprawdź teraz, Zapomnij
```

## Moduły (`src/`)

| Moduł | Za co odpowiada |
|---|---|
| `main.rs` | CLI, środowisko Tokio, obsługa sygnałów, uruchamianie workera i dashboardu. |
| `config.rs` | Odczyt `.env`, podstawianie `${VAR}`, configi 2.x i schema v2, zbieranie i sprawdzanie kanałów, ustawienia sieci, odciski kluczy cache (obecne i ze starszego 2.x). |
| `config_check.rs` | Odczyt `config.json` i `.env` tak, jak ludzie je zapisują, porady przy zepsutym JSON-ie i pomyłki, które się wczytują i nic nie robią (literówki w nazwach, brak zmiennych, powtórzone kanały). |
| `app.rs` | Obsługa kanału (wykrywanie nowych wpisów, osobne kubełki na cel, limit serii, 500 ms odstępu między wysyłkami, zapis po każdej potwierdzonej wysyłce) i harmonogram round-robin (takt 30 s, interwał na kanał, wydłużanie po błędach, opcjonalna równoległość, łagodne zamykanie). |
| `feed.rs` | Potok feedu: pobieranie warunkowe, ścieżki zapasowe, łańcuch parserów, odtworzenie zapisanego stanu po błędzie, bezpiecznik na feed. |
| `histories.rs` | Który kubełek `cache.json` należy do którego kanału, także po ręcznej edycji, która zmieniła jego klucz: zmiana nazwy, przestawienie, połączenie, podział kanałów. |
| `moved.rs` | Co ostatnia lista feedu mówi o nowej, zanim ta ją zastąpi: wpisy, których adres się zmienił (`Settings.MovedEntries`), stare wpisy listy, która się wydłużyła albo którą pamięć podręczna oddała w starej wersji (`Settings.SkipOldEntries`). |
| `ahead.rs` | Czyta kilka feedów kanału naraz (`Settings.MaxConcurrentFeeds`) i oddaje je w ich kolejności; czytanie trwa dalej, gdy wychodzą posty jednego feedu. |
| `shared.rs` | Co sprawdzenie jednego kanału właśnie przeczytało z feedu, który ma kilka kanałów, dla pozostałych (`Settings.ShareFeeds`). |
| `quiet.rs` | Cisza nocna (`QuietHours`): kiedy kanał nie jest sprawdzany i jak to, co przyszło w tym czasie, idzie jedną wiadomością. |
| `held.rs` | Co przychodzi w czasie ciszy nocnej kanału (`QuietHours.Collect`) albo przed jego następną listą (`DigestAt`): czeka do tej chwili. |
| `digest_at.rs` | Godziny, o których kanał wysyła jedną wiadomość ze wszystkim, co przyszło (`DigestAt`). |
| `ping.rs`, `sender.rs`, `forum.rs`, `template.rs`, `replace.rs` | Jak wychodzą posty kanału: kogo wołają (`Ping`), pod jaką nazwą i obrazkiem (`Username`, `AvatarUrl`), jako wątek na forum (`ForumPosts`, `ForumTags`), własnymi słowami kanału (`Template`), bez tego, co strona dopisuje do każdego z nich (`Replace`). |
| `on_time.rs` | Źródła, które mówią, kiedy coś się zacznie (następna gra Epica, darmowe weekendy, wyprzedaże Steama), są sprawdzane w tej sekundzie, `Settings.OnTime`: pory z wpisów, które są zapowiedzią, i to, co lista wie poza nimi; o to, co miało się zacząć i się nie zaczęło, pyta co minutę przez pół godziny |
| `once.rs` | Wpis, który mają dwa feedy kanału, albo darmowa gra, którą podają dwa źródła (`free_games::giveaway`), jest wysyłany raz (`Settings.OncePerChannel`): który feed co wysłał, z pamięci, z `__xfeeder.posted` w `cache.json` (100 ostatnich postów, zapisywane z każdym postem) i z `sent.json`. |
| `whole.rs` | Czy wpis ma już wszystko, co jest do przeczytania, dla `FullText`: co parsery mówią o swoich listach (`whole`), wpisy ze wspólną stroną. |
| `full_text.rs`, `excerpt.rs`, `about.rs`, `deal.rs`, `mail.rs` | `FullText`: artykuł wpisu, który ma mało tekstu albo tylko jego początek, to, co strona mówi o sobie, cała okazja z serwisów Pepper, mail ze strony archiwum listy. |
| `og_image.rs`, `image_proxy.rs` | Obrazki: ten, który strona podaje do podglądu linku (`OgImage`), i pośrednik dla stron, które swoich nie oddają (`ImageProxy`). |
| `beginning.rs`, `refrain.rs`, `buttons.rs`, `byline.rs`, `contents.rs`, `addresses.rs`, `run_on.rs`, `wrapped.rs`, `breaks.rs`, `short_lines.rs`, `typed.rs`, `discussion.rs`, `steam_tables.rs`, `formula.rs` | Tekst posta (`Settings.TidyPosts`): z długiego tylko tyle, ile widać, bez tego, co ma każdy post strony, bez przycisków, linii z datą i autorem i spisów treści; naprawione linki, zgubione i zbędne końce linii, liczby i linki, które zostają w jednej linii, krótkie linie razem, to, co autorzy piszą ręcznie, cztery linie agregatora jako jedna, tabele Steama, potęgi i wzory. |
| `tag.rs` | Tagi strony i ich atrybuty czytane tak jak w przeglądarce, bez drzewa całej strony: feedy, które strona podaje, jej obrazek do podglądu, jej własny adres, odtwarzacze filmów. |
| `subject.rs` | Czego dotyczy post, gdy nie mówi tego tytuł (`Settings.PostSubject`): nazwa gry ze Steama, o którą XFeeder pyta raz; repozytorium albo pakiet z linku, gałąź commita z adresu jego feedu. |
| `things.rs` | Czym są wpisy jednej wiadomości, która zbiera wiele: commity, gry, filmy, … |
| `video.rs` | Film, który odtwarza się w poście wpisu na Discordzie (`Settings.PostVideos`): z tekstu, z elementów wpisu albo z Bluesky, i jego klatka. |
| `gaps.rs` | Pusta linia między akapitami posta (`Settings.ParagraphGaps`). |
| `fold.rs` | W którym miejscu długi tekst dzieli się na to, co widać, i to, co rozwija „Czytaj dalej” (`FoldText` kanału), oraz ta część wiadomości na Discordzie. |
| `adult.rs` | Obrazki, które feed oznacza jako nie dla każdego (`Settings.HideAdultPictures`): odczytane z elementów wpisu; układy postów je rozmywają albo pomijają. |
| `stopper.rs` | Feed, przy którym zatrzymał się sam XFeeder (panic): jego adres trafia do `cache.stopped.json`, a następny start omija go przez kilka godzin (`Settings.SkipCrashingFeeds`). |
| `trouble.rs` | `xfeeder://problems`: co jest nie tak z workerem i jego feedami, jako wpisy kanału. Stan feedów z zapisanego stanu, `config.json`, którego nie da się odczytać, webhooki, których już nie ma; lista z ostatniego sprawdzenia mówi, co już wyszło. |
| `in_flight.rs` | Post w drodze (`Settings.SendJournal`): zapisany w `cache.sending.json` przed zapytaniem, rozliczany przy następnym starcie, gdy XFeeder skończył w trakcie. |
| `find_feed.rs` | Gdzie może być feed strony internetowej (`Settings.FindFeeds`): feedy, które wskazuje, linki, które na feed wyglądają, blog serwisu, typowe adresy; oraz kalendarz strony z wydarzeniami. Tylko czyta stronę; o adresy pyta `feed.rs`. |
| `pages.rs` | Strony, których feed wynika z ich adresu (pakiet, gra na Steamie, tag), i takie, które mają go w swoich danych. |
| `html_list.rs`, `json_list.rs` | To, co opisuje config: strona jako lista kart (`Settings.HtmlLists`), JSON dowolnego API (`Settings.JsonLists`), razem ze śledzonymi w nim wartościami. |
| `page_list.rs`, `price.rs` | Strony bez feedu, które mówią wyszukiwarkom, co pokazują (`ld.rs`): listy ogłoszeń, mieszkań, towarów i wydarzeń oraz cena jednego produktu, śledzona od sprawdzenia do sprawdzenia. |
| `page_links.rs` | Strony bez feedu, które nic o sobie nie mówią: lista linków, z której składa się strona z aktualnościami, znaleziona po tagach wokół nich, z tytułem, dniem, obrazkiem i pierwszymi zdaniami każdego bloku, oraz które z nich są nowe. |
| `registries.rs` | Nowe wersje z rejestrów bez feedu (Flathub, AUR, Arch, npm, dodatki Firefoksa, App Store, Google Play, Galaxy Store, Uptodown, APKMirror, Chrome, Discord dla testerów, Open VSX, Modrinth, endoflife.date) i nowe modele konta na Hugging Face, z ich JSON-a. |
| `youtube.rs`, `telegram_channel.rs`, `bluesky.rs`, `wordpress.rs`, `rsshub.rs` | Źródła czytane po swojemu: kanały i playlisty YouTube, publiczne kanały Telegrama, Bluesky, WordPress przez swoje API, trasy RSSHuba. |
| `riot.rs`, `runeterra.rs`, `blizzard.rs`, `overwatch.rs`, `hoyoverse.rs`, `kuro.rs`, `plaync.rs`, `poe2.rs`, `osu.rs`, `epic_news.rs`, `rockstar.rs`, `ea_news.rs`, `ubisoft_news.rs` | Newsy i patch notes gier, których producenci nie mają feedu, z danych, które wczytują ich własne strony. |
| `nvidia.rs`, `amd.rs`, `unity.rs`, `md_changelog.rs`, `helpcenter.rs` | Sterowniki, wersje Unity, changelogi w plikach Markdown (OpenAI, Gemini, xAI) albo w jednym długim artykule pomocy (ChatGPT). |
| `free_games.rs`, `gog.rs`, `gamepass.rs` | Co sklepy dają za darmo (Epic, Steam, katalog i strona główna GOG-a, GamerPower) i co przychodzi do Xbox Game Pass i z niego znika. |
| `workshop.rs` | Aktualizacje przedmiotu z Warsztatu Steam ze strony z informacjami o zmianach. |
| `steam_calendar.rs` | Wyprzedaże i festiwale Steama z kalendarza, który Valve prowadzi dla twórców: wpis, gdy któryś się zaczyna, i gdy duży zostaje zapowiedziany albo odwołany. |
| `calendar.rs`, `calendar/file.rs`, `calendar/rule.rs`, `zones.rs` | Kalendarze (`.ics`, [calendars.pl.md](calendars.pl.md)): wydarzenie jest wpisem, gdy przychodzi pora na jego post, a worker budzi się na nią (`calendar::due`). Co mówi plik, dni serii (`RRULE`) i strefy czasowe po nazwie, z plików systemu albo z listy. |
| `twitch.rs` | Kto nadaje na Twitchu, z tego, co strona kanału mówi wyszukiwarkom: wpis na każdą transmisję. |
| `essence.rs` | Które części odpowiedzi decydują o jej wpisach (`Settings.SkipUnchangedBody`): czas wygenerowania, liczniki i host obrazków Steama nie wchodzą do klucza, po którym poznaje się odpowiedź bez nowości. |
| `http.rs` | Wspólne klienty `reqwest`, ponawianie GET z `Retry-After` (bez ponawiania, gdy strona ma kłopoty), ograniczanie pasma i liczby połączeń, opcjonalna polityka tylko adresów publicznych, liczniki bajtów i zapytań. |
| `parsers.rs`, `xmltree.rs` | Parsery feedów (YouTube, Atom, XML/RSS, JSON, API, RSS przez regex, zapasowy HTML) i drzewo XML zgodne z xml2js; wykrywanie stron blokady i wyzwań. |
| `solver.rs` | Opcjonalny klient `/v1` zgodny z FlareSolverr; zdejmuje opakowanie przeglądarkowego podglądu XML/JSON. |
| `filter.rs`, `bargain.rs` | `Filters` kanału (include/exclude, regex, pola, maksymalny wiek) oraz co wpis podaje jako cenę i zniżkę (`MaxPrice`, `MinDiscount`). |
| `scrapling.rs` | Opcjonalny worker w Pythonie (`scrapling/browser_worker.py`, wbudowany w plik) rozmawiający JSON-em linia po linii; analiza sygnałów anty-bot i wybór trybu. |
| `deliver.rs` | Payloady webhooków Discorda (Components V2), obsługa 429; wiadomości HTML na Telegram; odczyt kanału Discorda jako źródła; edycja wysłanych wiadomości. |
| `state.rs` | `cache.json` (historia dostaw) z atomowym zapisem, kwarantanną uszkodzonych plików i blokadą „unsafe”; zmiany stanu feedów i kiedy są zapisywane. |
| `feed_store.rs` | `cache.feeds.json` (walidatory, zdrowie, zapisane wpisy): wpisy spakowane w pamięci, plik czytany i zapisywany feed po feedzie; jego odczyt dla dashboardu. |
| `diagnostics.rs` | Opcjonalny stały rejestrator: pliki zdarzeń JSON-lines i okresowy raport opóźnień w Markdown (`Settings.Diagnostics`). |
| `alive.rs` | Czy worker działa: `READY` i watchdog systemd, `xfeeder health`. |
| `words.rs` | Własne słowa XFeedera w postach, po angielsku i po polsku (`Settings.Language`), i język, w którym pytany jest Steam (`Settings.SteamLanguage`). |
| `telemetry.rs` | Ograniczone, pseudonimizowane zdarzenia aktywności i metryki dla dashboardu: wszystkie raz na minutę, nowe co 2 s (co 4 s, gdy ich nie ma). |
| `dashboard.rs` | API JSON, sesje z hasłem, sprawdzanie Host/Origin, rewizje `If-Match`, sterowanie workerem. |
| `update.rs` | XFeeder aktualizuje się sam: programy w `updates/` obok `config.json` i ten zainstalowany, który przy każdym starcie oddaje proces najnowszemu z nich, a zabiera go temu, który nie przetrwa pierwszych dwóch minut. |
| `update/news.rs` | Na co można się zaktualizować: najnowsze wydanie albo najnowsza zmiana na Becie, której testy przeszły, i ile zmian jest pomiędzy (API GitHuba). |
| `update/make.rs` | `xfeeder update`, osobny proces: pobiera wydanie albo kompiluje kod (kompilatorem, który w razie braku sam pobiera), sprawdza nowy program, przełącza; jak daleko zaszedł, stoi w `updates/job.json`. |
| `unzip.rs` | Czyta pliki ZIP takie, jakie robi GitHub: program z wydania, kod zmiany; sprawdza sumy, nie zapisuje niczego poza swoim folderem. |
| `dashboard/simple/update_page.rs` | Strona **Aktualizacja**: gałęzie, co jest nowe, postęp, co poszło nie tak zwykłymi słowami, droga powrotna. |
| `dashboard/base_path.rs` | Dashboard pod ścieżką innej strony (`XFEEDER_DASHBOARD_BASE_PATH`): zdejmowana z zapytania, dodawana do linków, formularzy, przekierowań i ciasteczek odpowiedzi. |
| `dashboard/simple.rs` | Strony, które widzi każdy: Start, Kanały, Posty, Ustawienia, dodawanie strony; jedno pytanie na stronie, zwykłe słowa w dwóch językach, cofanie ([dlaczego](dashboard-design.pl.md)). |
| `dashboard/ui.rs` | Sekcja Developer: strony HTML renderowane po stronie serwera i formularze (bez JavaScriptu; CSP `default-src 'none'`), zapis ze sprawdzaniem rewizji, wykresy SVG, odczyt dziennika, sprawdzanie webhooków Discorda tylko do odczytu. |
| `dashboard/i18n.rs` | Tłumaczenie gotowego HTML z angielskiego na polski (dokładne teksty i wzorce), wybierane ciasteczkiem `xf_lang`, a bez niego językiem przeglądarki. |
| `opml.rs` | Feedy wszystkich kanałów jako jeden plik OPML i feedy z takiego pliku w kanale. |
| `requests.rs` | Prośby dashboardu do workera: jeden plik JSON na prośbę w `requests/`, wykonywany przez harmonogram w każdym takcie (`Check`, `Forget`, `Enable`, `Added`). |
| `adaptive.rs` | Kiedy feed jest znów sprawdzany: zaraz po okrągłych godzinach, o których publikuje (`Settings.RoundTimes`); opcjonalny własny interwał liczony z dat wpisów (`Settings.AdaptivePolling`), nigdy dłuższy niż `TimeChecker`. |
| `clearance.rs` | Tymczasowe, opcjonalne ponowne użycie ciasteczka Cloudflare z przeglądarki (`Scrapling.ReuseClearance`). |
| `github_api.rs` | Listy z REST API GitHuba jako feedy; token tylko dla api.github.com. |
| `markdown.rs` | Markdown GitHuba (issue, wydania, komentarze z API) jako HTML, dla wspólnej ścieżki tekstu wszystkich feedów. |
| `sent.rs` | `sent.json`: ID wiadomości i wpisy postów z webhooków, do późniejszej edycji. |
| `hooks.rs` | Slack, Mattermost i dowolny adres, który przyjmuje JSON, jako cele. |
| `steam_merge.rs` | Jeden post na aktualizację gry: ogłoszenie Steam i build SteamDB edytują wspólny post (`Settings.SteamMerge`). |
| `mojang.rs` | Notki o zmianach Minecraft Java i Bedrock z plików JSON launchera; każdy wpis ma własny identyfikator. |
| `steam_events.rs` | JSON wydarzeń sklepu Steam jako feed; łatki odróżnione od newsów po typie wydarzenia. |
| `steam_changes.rs` | Co zmieniło się w grze na Steamie, słowami (`SteamPics.Details`). |
| `steam_lists.rs` | Publiczne listy Steama: co klient pokazuje przy starcie, bestsellery i najczęściej grane gry tygodnia, wersje gier Valve. |
| `achievements.rs`, `steam_wishlist.rs` | Nowe osiągnięcia gry na Steamie; lista życzeń konta: taniej, z datą, już jest, za darmo. |
| `pics_live.rs` | `SteamPics.Live`: połączenie ze Steamem, które mówi o nowym buildzie w kilka sekund. |
| `steam_new.rs` | Co nowego w sklepie Steam: gry studia, to, co należy do gry, to, na co czekają gracze; zapowiedź, dzień premiery, premiera. |
| `service_status.rs` | Czy usługa działa: strony statusu (Statuspage, Riot, PlayStation, Xbox, Nintendo) wymieniają to, co nie działa teraz; po porównaniu z ostatnią listą problem ma post, gdy się zaczyna, i drugi, gdy się kończy. |
| `aurora.rs` | Burze magnetyczne i zorza: alerty NOAA, czytane razem z innymi ostrzeżeniami. |
| `alarms.rs` | Ostrzeżenia: listy IMGW o pogodzie i rzekach w Polsce, Regionalny System Ostrzegania (RSO), MeteoAlarm dla Europy; 380 polskich powiatów z nazwy i numeru. |
| `steam_tokens.rs` | `xfeeder steam-tokens`: tokeny dostępu ukrytych gier, z plików klienta Steam. |
| `steam_free.rs` | `steampics://free`: rozdawnictwa i darmowe weekendy wszystkich gier, z pakietów Steama. |
| `steam_net.rs` | Połączenie z samym Steamem (WebSocket, anonimowe): co się zmieniło od danego numeru zmiany, informacje o grach i pakietach. |
| `steam_pics.rs` | `steampics://APPID`: buildy, gałęzie i numery zmian od samego Steama albo ze SteamCMD (`Settings.SteamPics`). |
| `preview.rs`, `rerender.rs` | `xfeeder preview` (co daje feed, czasy, benchmarki) i `xfeeder rerender` (przebudowa wysłanych postów). |
| `profile_tests.rs` | Testy migawkowe na zapisanych feedach z produkcji (`profiles/`). |
| `build.rs` (główny folder) | Wpisuje krótki commit gita (`XFEEDER_GIT_COMMIT`) pokazywany w dashboardzie. |
| `text.rs`, `dates.rs`, `js.rs`, `ld.rs`, `diag.rs` | Pomocnicze funkcje HTML, encji i dat oraz normalizacja linków, daty tak, jak naprawdę piszą je feedy i strony, semantyka wartości zgodna z JavaScriptem, dane stron dla wyszukiwarek (schema.org), logger maskujący sekrety. |

## Tożsamość wpisu i cache

Układ `cache.json` (bez zmian od 2.x):

```
{ "<kluczCacheKanału>": { "<adresFeedu>::webhook": ["<id>", …], "<adresFeedu>::telegram": [...] } }
```

- ID wpisu = znormalizowany `link` (bez parametrów śledzących i fragmentu), w drugiej
  kolejności `guid`, a na końcu `hash:` + 20 znaków hex SHA-1 z tytułu, daty, autora i fragmentu treści.
- Listy są od najnowszych i mają limit 2000 na kubełek.
- Stary pojedynczy kubełek (`"<adresFeedu>": [...]`) jest przy pierwszym użyciu
  rozdzielany na cele.
- Klucz cache kanału = `<grupa>:<12 znaków hex SHA-1>` definicji kanału. 2.x
  hashował nieco inny zestaw pól; worker liczy oba i używa klucza z 2.x, gdy tylko
  ten jest w cache.
- Pierwsze zobaczenie: gdy cel nie ma historii dla feedu (brak kubełka
  `<feed>::<cel>` albo jest pusty, i brak starego kubełka), obecne wpisy trafiają do
  kubełka jako już widziane, poza `FirstRunSend` najnowszymi (wg daty, spośród wpisów
  przepuszczonych przez filtr). Zapisywany jest każdy wpis z listy, także ukryty filtrem.
  Feed, który nic jeszcze nie wymienia, dostaje znacznik z czasem (`first-check:<ms>`), więc
  jego pierwsze wpisy są nowe.
- Feed z poprawionym adresem zachowuje historię (`App::keep_corrected`): `movedTo` w jego
  rekordzie w `cache.feeds.json` mówi, dokąd prowadziło stałe przekierowanie, a `unusedSince`,
  że wyszedł z configu w ostatnich 24 godzinach. Jego listy przechodzą pod nowy adres, a zapisane
  wpisy są tam kopiowane.
- Edycja kanału z listy albo zmiana nazwy kanału lub grupy zmienia klucz cache.
  `__xfeeder.channelKeys` w `cache.json` trzyma klucze ostatniego configu według miejsca
  (`<grupa>#<pozycja>`), a `formerKeys` te, które wyszły z użycia w ostatnich 24 godzinach.
  `channelIs` mówi, czym każdy z nich był (skrót miejsc, do których wysyła, i skrót jego
  feedów). Kanał z tymi samymi dwoma skrótami pod innym kluczem to ten sam kanał: dostaje cały
  kubełek, cokolwiek było wcześniej pod jego nowym kluczem (`histories.rs`). Każdy inny kanał
  bez historii przejmuje to, co klucze ostatniego configu mają dla jego feedów: kubełek
  przechodzi do kanału na starym miejscu albo z największą częścią feedów, pozostałe dostają
  listy swoich feedów, a z listy feedu, który miały dwa kanały, tę z tego, który wysyłał w to
  samo miejsce. Jego wiadomości w `sent.json` idą za nim. Trwające jeszcze sprawdzenie dawnego
  kanału najpierw się kończy; gdy dwa kanały zamieniają się kluczami, kończą się wszystkie,
  a nowe nie ruszają, dopóki nowy config nie wejdzie w życie.
- Historia strony jest zapisana pod feedem, do którego prowadzi. Gdy zacznie prowadzić pod
  inny adres, lista przechodzi tam razem z feedem (`App::follow_feed`), chyba że zna mniej niż
  połowę wpisów nowego feedu: wtedy to inny feed tej strony.
- `Filters` decydują tylko o tym, co czeka na wysłanie: decyzje o historii widzą każdy wpis
  z listy. Wpisy ukryte filtrem przy późniejszym sprawdzeniu nie są zapisywane, więc
  złagodzenie filtra może je przepuścić.
- Gdy cel jest trwale nieosiągalny (usunięty wątek lub webhook, unieważniony token,
  nieznany czat), reszta obiegu kanału go pomija; w następnym interwale jest jedna próba.
- Zapisywane są tylko ID **potwierdzonych** wysyłek, a plik jest zapisywany po każdej,
  więc awaria nigdy nie gubi historii ani nie powoduje duplikatów.

## Harmonogram

- Kanały, którym minął `TimeChecker`, są uruchamiane kolejno w kolejności round-robin;
  harmonogram śpi 30 s tylko wtedy, gdy żaden kanał nie czeka. 2.x brał jeden kanał na
  takt 30 s, więc kanał mógł czekać do N × 30 s.
- Po obiegu z błędami następny jest opóźniony o `interwał × 2^(n-1)`, maksymalnie
  8 interwałów albo 1 godzina.
- Z `Settings.AdaptivePolling` kanał budzi się dla feedu, który najwcześniej ma termin,
  i pobiera tylko feedy, którym termin minął.
- W każdym takcie worker wykonuje czekające prośby z dashboardu: *Sprawdź
  teraz* od razu oznacza kanał do sprawdzenia, *Zapomnij* usuwa jeden
  identyfikator z kubełka (odkładane, gdy kanał akurat pracuje) i zapisuje
  `cache.json`.
- `MaxConcurrentChannels > 1` uruchamia różne kanały równolegle. Kanał, który trwa ponad 10 s, nie
  jest liczony (`Settings.OvertakeSlow`), najwyżej trzy takie. W kanale naraz czytanych jest
  `MaxConcurrentFeeds` feedów (`ahead.rs`), po jednym z każdej strony, a posty wychodzą w kolejności
  z configu. Te, które czekają na kolej swojej strony (najwyżej 32), nie zajmują miejsca.
- O feed kilku kanałów XFeeder pyta raz (`shared.rs`, `Settings.ShareFeeds`): kanał bierze zapisane
  wpisy, jak po 304, gdy inny czytał ten feed najwyżej dwie minuty wcześniej.
- Po SIGTERM/SIGINT żaden nowy kanał nie startuje; trwające dostają
  `network.shutdownGraceMs` na dokończenie, potem są przerywane. Drugi sygnał przerywa
  od razu.
- Stan jest zapisywany przed wyjściem.

## Zmiany względem 2.x

- Pluginy Workshop i obraz Dockera nie zostały przeniesione.
- Klient HTTP ponawia odpowiedzi `406`/`415` raz z `Accept: */*`; niektóre strony
  (np. gry-wideo.pl) odrzucają nagłówek Accept typowy dla feedów.
- Poprawne odpowiedzi XML/JSON nie są skanowane pod kątem sygnatur anty-bot, co
  zapobiega fałszywym alarmom przy artykułach wspominających np. „captcha”.
- Treść odpowiedzi jest dekodowana przez `encoding_rs` (BOM, poprawny UTF-8, kodowanie
  z nagłówka, deklaracja w dokumencie); 2.x mapował bajty ISO-8859-2/windows-1250 jeden
  do jednego, psując polskie znaki.
- Tryb `get` Scraplinga obsługuje stały worker w Pythonie zamiast uruchamiania CLI
  Scraplinga.

## Jak działa „nigdy nie wysyła dwa razy”

Każdy wpis dostaje identyfikator, pierwszy z tych, który istnieje:

1. klucz nadany przez źródło (buildy Steama, notatki Minecrafta);
2. jego link, oczyszczony z `utm_*` i innych parametrów śledzących oraz z `#…`, więc
   `https://strona.pl/post?utm_source=rss` i `https://strona.pl/post` to ten sam wpis;
3. jego guid;
4. skrót z tytułu, daty, autora i tekstu, dla wpisów bez linku i guida.

Wysłane identyfikatory są trzymane osobno dla każdego kanału i celu (Discord, Telegram) w
`cache.json`, do 2000 na feed (wpisy, które feed nadal pokazuje, nigdy nie wypadają), a plik jest zapisywany od razu po każdej udanej wysyłce
(przez plik tymczasowy i zmianę nazwy, więc awaria nie zostawi go w połowie zapisanego).
Z jednego `cache.json` może korzystać tylko jeden worker.

Przykłady:

- **Nowy feed** z 50 starymi wpisami: pierwsze sprawdzenie oznacza je jako widziane i nic
  nie wysyła albo tylko `FirstRunSend` najnowszych. Kanał nie zostaje zasypany.
- **Poprawiony wpis** (nowy tytuł lub tekst, ten sam link): nie idzie drugi raz.
- **Feed z dwoma wpisami pod jednym linkiem** (kernel.org, strony z notatkami wydań): każdy
  ma od tej pory własny identyfikator (`link#guid`), więc żaden nie wraca, gdy drugi zniknie.
- **Restart albo awaria**: historia jest na dysku, więc po restarcie idą tylko naprawdę nowe
  wpisy. Przy zatrzymaniu nie zaczyna się już żaden nowy post, a ten w drodze ma
  `shutdownGraceMs` na odpowiedź.
- **Post bez odpowiedzi** (Discord odpowiadał za długo, połączenie się zerwało): może tam być
  albo nie, więc liczy się jako wysłany, z błędem w logu. `Settings.RetryUnconfirmed` wysyła
  go zamiast tego ponownie.

Ograniczenia:

- Strona, która zmieni linki starych wpisów (nowy schemat adresów, nowa domena), zrobi z
  nich nowe wpisy, chyba że ich guidy zostają te same (onet, 24.11: 21 wpisów).
- Historia należy do adresu feedu: zmiana adresu zaczyna nową historię i stare wpisy
  powstrzymuje tylko zasada pierwszego sprawdzenia (`FirstRunSend`).
- Jeśli worker zostanie zabity dokładnie między przyjęciem posta przez Discorda a zapisem
  historii, ten jeden post może przyjść ponownie.

## Jak pobierane są strony za Cloudflare

1. Każdy feed najpierw jest pobierany zwykłym zapytaniem (ułamek sekundy).
2. Dopiero gdy strona odpowie 403/429/503 albo stroną sprawdzania („Just a moment…”),
   XFeeder otwiera prawdziwą przeglądarkę przez [Scrapling](../scrapling/README.md) (Chromium
   z Patchright), która przechodzi sprawdzenie Cloudflare jak odwiedzający, albo pyta
   FlareSolverr. Feedy, które nie blokują, nigdy nie uruchamiają przeglądarki.
3. Z `Scrapling.ReuseClearance` ciasteczko zdobyte przez przeglądarkę służy zwykłym
   zapytaniom, dopóki nie wygaśnie.

Przykład z produkcji: boop.pl przez przeglądarkę to około 26 s na sprawdzenie, a z
ponownie użytym ciasteczkiem 8–11 ms; gry-wideo.pl przestał blokować i z `"fallback": true`
sam wrócił z 10,5 s do 0,3 s.

Ograniczenia:

- Scrapling musi być zainstalowany obok XFeedera (albo użyty obraz Dockera `scrapling`):
  około 1,6 GB z Chromium i kilkaset MB pamięci, gdy przeglądarka działa.
- Przechodzi automatyczne sprawdzenie Cloudflare. Strona, która każe człowiekowi rozwiązać
  CAPTCHA, reguła zapory przeciw IP serwera (403 bez `cf-mitigated`) albo inne usługi
  (DataDome, Akamai) mogą dalej blokować.
- Służy do publicznych feedów, które otwiera przeglądarka; nie loguje się i nie omija
  paywalli. Pamiętaj o regulaminie strony.

Krok po kroku: [przewodnik konfiguracji, poziom 3](configuration.pl.md#poziom-3-trudny-strony-które-blokują-boty-cloudflare).

## Badanie wersji 3.1

[Badanie architektury i niezawodności 3.1](RESEARCH_3_1_ARCHITECTURE.md) (po angielsku) sprawdzało, jak 3.1
czyta feedy, planuje i wysyła, jakie ma zasady dla adresów i przeglądarki, a także panel i sposób mierzenia.
Dwa jego znaleziska, zbyt wczesne zapytania po 429 Discorda i luki na liście adresów, które nie są
publiczne, są naprawione w 3.2; co stało się z resztą, mówi [roadmapa](roadmap.pl.md).
