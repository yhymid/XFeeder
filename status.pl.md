# Czy działa? Strony statusu

[← Spis](README.pl.md) · [English](status.md)

Awarie i prace serwisowe gier, konsol, sklepów i usług wokół nich. Sprawdzone **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i logowania.

XFeeder czyta je wszystkie od Bety 6e9fa84 (`service_status.rs`): post, gdy coś się zepsuje (🔴, 🟠), gdy są zaplanowane prace (🔧, z godzinami) i gdy jest po wszystkim (🟢, z tym, ile to trwało).

```json
{
  "Webhook": "${DISCORD_WEBHOOK_STATUS}",
  "TimeChecker": 5,
  "RSS": [
    "https://status.epicgames.com/api/v2/summary.json",
    "https://discordstatus.com/api/v2/summary.json",
    "https://status.riotgames.com/lol?region=eun1",
    "https://status.riotgames.com/valorant?region=eu",
    "https://status.playstation.com/data/statuses/region/SCEE.json#PL",
    "https://support.xbox.com/pl-PL/xbox-live-status",
    "https://www.nintendo.co.jp/netinfo/en_US/status.json"
  ]
}
```

- **Te strony mówią, co nie działa teraz, a o końcu nie mówią nic.** Rozwiązany problem znika z listy, więc czytnik musi pamiętać ostatnią listę i porównywać.
- Pięć minut między sprawdzeniami wystarczy: pliki są małe i wszystkie poza Xboksem i OpenAI odpowiadają `304 Not Modified`.
- Pierwsze sprawdzenie strony tylko zapisuje jej stan.

## Gry i konsole

| Usługa | Adres | Po polsku | Co wymienia |
|---|---|---|---|
| Riot Games | `https://status.riotgames.com/<gra>?region=<region>` | ✅ | prace i awarie, każda z aktualizacjami w nawet 27 językach |
| PlayStation Network | `https://status.playstation.com/data/statuses/region/SCEE.json#PL` | ✅ | według krajów: konta, gry i społeczność, sklep, wideo, PlayStation Direct, każde z częściami |
| Xbox | `https://support.xbox.com/pl-PL/xbox-live-status` | ✅ | 108 rzeczy, które robią gracze („Zaloguj się”, „Tworzenie profilów”), w 11 grupach |
| Nintendo | `https://www.nintendo.co.jp/netinfo/en_US/status.json` | ❌ | komunikaty pisane ręcznie, zaplanowane prace |

**Gry i regiony Riotu**

| Gra | W adresie | Regiony |
|---|---|---|
| League of Legends | `lol` | `eun1`, `euw1`, `na1`, `br1`, `la1`, `la2`, `oc1`, `kr1`, `jp1`, `tr1`, `me1`, `ru1`, `sg2`, `tw2`, `vn2`, `pbe` |
| Teamfight Tactics | `tft` | te same, ale `kr`, `ru`, `pbe1` |
| VALORANT | `valorant` | `eu`, `na`, `ap`, `br`, `kr`, `latam`, `pbe` |
| Legends of Runeterra | `lor` | `europe`, `americas`, `apac` |
| Wild Rift | `wildrift` | `eu`, `na`, `br`, `latam`, `mei`, `sea`, `jp`, `kr`, `ru` |
| 2XKO | `2xko` | `eu`, `am`, `apac` |

Strona wczytuje `https://<host>.secure.dyn.riotcdn.net/channels/public/x/status/<region>.json`; hosty to `lol`, `teamfighttactics`, `valorant`, `bacon` (Runeterra), `wildrift` i `lion` (2XKO). `&locale=pl_PL` każe XFeederowi wziąć własny język, a bez tego jest to język postów. Riot trzyma drobiazgi na liście miesiącami: w dniu sprawdzenia serwery Valoranta w Dubaju i Bahrajnie, od marca.

**PlayStation**: `SCEE` to Europa z Bliskim Wschodem, Afryką, Indiami i Oceanią, `SCEA` Ameryki, `SCEJA` Azja. Po `#` kraj (`#PL`); bez niego liczy się problem w każdym kraju. Teksty są w języku kraju.

**Xbox**: strona wczytuje `https://xnotify.xboxlive.com/servicestatusv6/<KRAJ>/<język>`; JSON, gdy prosi się o niego przez `Accept: application/json`, inaczej XML.

## Strony zrobione w Statuspage

Tysiące usług używają Statuspage od Atlassiana, a każda taka strona ma to samo udokumentowane API: `/api/v2/summary.json` (nierozwiązane awarie, zaplanowane prace, wszystkie części) i `/history.atom` z jednym wpisem na każdą awarię. Ma je 34 z 74 sprawdzonych usług; ci, którzy je naśladują (incident.io, instatus), czasem też: dopisz `/api/v2/summary.json` do adresu strony i zobacz.

### Gry i sklepy

| Usługa | Adres |
|---|---|
| Epic Games: Fortnite, Rocket League, Fall Guys, sklep | `https://status.epicgames.com/api/v2/summary.json` |
| NVIDIA GeForce NOW | `https://status.geforcenow.com/api/v2/summary.json` |
| FACEIT | `https://www.faceitstatus.com/api/v2/summary.json` |
| PlayFab (serwery wielu gier) | `https://status.playfab.com/api/v2/summary.json` |
| Twitch | `https://status.twitch.com/api/v2/summary.json` |

### Czaty i społeczności

| Usługa | Adres |
|---|---|
| Discord | `https://discordstatus.com/api/v2/summary.json` |
| Reddit | `https://www.redditstatus.com/api/v2/summary.json` |
| Patreon | `https://status.patreon.com/api/v2/summary.json` |
| Zoom | `https://status.zoom.us/api/v2/summary.json` |

### AI

| Usługa | Adres |
|---|---|
| OpenAI, ChatGPT | `https://status.openai.com/api/v2/summary.json` |
| Claude | `https://status.claude.com/api/v2/summary.json` |
| Perplexity | `https://status.perplexity.com/api/v2/summary.json` |
| Mistral AI | `https://status.mistral.ai/api/v2/summary.json` |
| ElevenLabs | `https://status.elevenlabs.io/api/v2/summary.json` |

### Kod i serwery

| Usługa | Adres |
|---|---|
| GitHub | `https://www.githubstatus.com/api/v2/summary.json` |
| Cloudflare | `https://www.cloudflarestatus.com/api/v2/summary.json` |
| npm | `https://status.npmjs.org/api/v2/summary.json` |
| crates.io, docs.rs, projekt Rust | `https://status.crates.io/api/v2/summary.json` |
| PyPI, python.org | `https://status.python.org/api/v2/summary.json` |
| Docker Hub | `https://www.dockerstatus.com/api/v2/summary.json` |
| Vercel | `https://www.vercel-status.com/api/v2/summary.json` |
| Netlify | `https://www.netlifystatus.com/api/v2/summary.json` |
| DigitalOcean | `https://status.digitalocean.com/api/v2/summary.json` |
| Linode | `https://status.linode.com/api/v2/summary.json` |
| Supabase | `https://status.supabase.com/api/v2/summary.json` |
| bunny.net | `https://status.bunny.net/api/v2/summary.json` |
| Tailscale | `https://status.tailscale.com/api/v2/summary.json` |
| Atlassian | `https://status.atlassian.com/api/v2/summary.json` |

### W domu i w pracy

| Usługa | Adres |
|---|---|
| Plex | `https://status.plex.tv/api/v2/summary.json` |
| Proton | `https://status.proton.me/api/v2/summary.json` |
| 1Password | `https://status.1password.com/api/v2/summary.json` |
| Notion | `https://www.notion-status.com/api/v2/summary.json` |
| Figma | `https://status.figma.com/api/v2/summary.json` |

- `#incidents` na końcu pomija zaplanowane prace. Cloudflare prawie codziennie pracuje przy którymś ze swoich centrów danych.
- Tylko jedna część: `"Filters": { "Include": ["Fortnite"], "Fields": ["title", "categories"] }`. Części, których dotyczy awaria, są kategoriami posta.
- Zrobione w incident.io, nie w Statuspage: OpenAI, Docker, Notion, FACEIT, Plex, Perplexity, ElevenLabs, Supabase, Tailscale. Ich `summary.json` nie ma `incidents`, dopóki nie ma żadnej awarii; `/api/v2/incidents.json` ma ostatnie 25, razem z rozwiązanymi. XFeeder czyta oba rodzaje i oba pliki.
- Feed Atom takiej strony ma jeden wpis na awarię, wysyłany, gdy się pojawi; to, że ją naprawiono, jest edycją tego samego wpisu.

## Bez źródła

| Usługa | Co się okazało |
|---|---|
| Cursor | od 26.12.2026 jego strona prowadzi na status.x.ai, którego robots.txt wyklucza `/api/`, a sama strona odmawia programom (403) |
| Steam | Valve nie ma strony statusu. steamstat.us mierzy samo i pisze, że jego dane nie są dla innych |
| Rockstar Games, Ubisoft, EA | ich strony albo pliki stąd nie odpowiadały: niesprawdzone |
| Roblox, Unity, itch.io, Modrinth, CurseForge, Nexus Mods, Hugging Face, Spotify, WhatsApp, Telegram, Signal | inny rodzaj strony albo żaden |
