# Is it down? Status pages

[← Index](README.md) · [Polski](status.pl.md)

Outages and maintenance of games, consoles, stores and the services around them. Checked **2026-12-25** with plain public GET requests, no key and no login.

XFeeder reads all of them since Beta 6e9fa84 (`service_status.rs`): a post when something breaks (🔴, 🟠), when maintenance is planned (🔧, with its times) and when it is over (🟢, with how long it took).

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

- **These pages say what is wrong now, and nothing when it is over.** A problem that is solved is gone from the list, so a reader has to keep the last list and compare.
- Five minutes between two checks are polite: the files are small, and all but Xbox's and OpenAI's answer `304 Not Modified`.
- The first check of a page only notes its state.

## Games and consoles

| Service | Address | In Polish | What it lists |
|---|---|---|---|
| Riot Games | `https://status.riotgames.com/<game>?region=<region>` | ✅ | maintenance and incidents, each with its updates in up to 27 languages |
| PlayStation Network | `https://status.playstation.com/data/statuses/region/SCEE.json#PL` | ✅ | by country: accounts, games and social, store, video, PlayStation Direct, each with its parts |
| Xbox | `https://support.xbox.com/pl-PL/xbox-live-status` | ✅ | 108 things people do ("Sign in", "Create profiles"), in 11 groups |
| Nintendo | `https://www.nintendo.co.jp/netinfo/en_US/status.json` | ❌ | notices written by hand, planned maintenance |

**Riot's games and regions**

| Game | In the address | Regions |
|---|---|---|
| League of Legends | `lol` | `eun1`, `euw1`, `na1`, `br1`, `la1`, `la2`, `oc1`, `kr1`, `jp1`, `tr1`, `me1`, `ru1`, `sg2`, `tw2`, `vn2`, `pbe` |
| Teamfight Tactics | `tft` | the same, but `kr`, `ru`, `pbe1` |
| VALORANT | `valorant` | `eu`, `na`, `ap`, `br`, `kr`, `latam`, `pbe` |
| Legends of Runeterra | `lor` | `europe`, `americas`, `apac` |
| Wild Rift | `wildrift` | `eu`, `na`, `br`, `latam`, `mei`, `sea`, `jp`, `kr`, `ru` |
| 2XKO | `2xko` | `eu`, `am`, `apac` |

The page loads `https://<host>.secure.dyn.riotcdn.net/channels/public/x/status/<region>.json`; the hosts are `lol`, `teamfighttactics`, `valorant`, `bacon` (Runeterra), `wildrift` and `lion` (2XKO). `&locale=pl_PL` asks XFeeder for a language of its own; else it is that of the posts. Riot leaves small things in the list for months: on the day of this check Valorant's servers in Dubai and Bahrain, since March.

**PlayStation**: `SCEE` is Europe with the Middle East, Africa, India and Oceania, `SCEA` the Americas, `SCEJA` Asia. After `#` the country (`#PL`); without it a problem of any country counts. The texts are in the country's language.

**Xbox**: the page loads `https://xnotify.xboxlive.com/servicestatusv6/<COUNTRY>/<language>`; JSON when it is asked for with `Accept: application/json`, else XML.

## Pages made with Statuspage

Thousands of services use Atlassian's Statuspage, and each such page has the same documented API: `/api/v2/summary.json` (incidents that are not resolved, planned maintenance, all parts), and `/history.atom` with one entry for each incident. 34 of 74 services tried have it; others who imitate it (incident.io, instatus) sometimes do, too: put `/api/v2/summary.json` behind the address of the page and look.

### Games and stores

| Service | Address |
|---|---|
| Epic Games: Fortnite, Rocket League, Fall Guys, the store | `https://status.epicgames.com/api/v2/summary.json` |
| NVIDIA GeForce NOW | `https://status.geforcenow.com/api/v2/summary.json` |
| FACEIT | `https://www.faceitstatus.com/api/v2/summary.json` |
| PlayFab (the servers behind many games) | `https://status.playfab.com/api/v2/summary.json` |
| Twitch | `https://status.twitch.com/api/v2/summary.json` |

### Chats and communities

| Service | Address |
|---|---|
| Discord | `https://discordstatus.com/api/v2/summary.json` |
| Reddit | `https://www.redditstatus.com/api/v2/summary.json` |
| Patreon | `https://status.patreon.com/api/v2/summary.json` |
| Zoom | `https://status.zoom.us/api/v2/summary.json` |

### AI

| Service | Address |
|---|---|
| OpenAI, ChatGPT | `https://status.openai.com/api/v2/summary.json` |
| Claude | `https://status.claude.com/api/v2/summary.json` |
| Perplexity | `https://status.perplexity.com/api/v2/summary.json` |
| Mistral AI | `https://status.mistral.ai/api/v2/summary.json` |
| ElevenLabs | `https://status.elevenlabs.io/api/v2/summary.json` |

### Code and servers

| Service | Address |
|---|---|
| GitHub | `https://www.githubstatus.com/api/v2/summary.json` |
| Cloudflare | `https://www.cloudflarestatus.com/api/v2/summary.json` |
| npm | `https://status.npmjs.org/api/v2/summary.json` |
| crates.io, docs.rs, the Rust project | `https://status.crates.io/api/v2/summary.json` |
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

### At home and at work

| Service | Address |
|---|---|
| Plex | `https://status.plex.tv/api/v2/summary.json` |
| Proton | `https://status.proton.me/api/v2/summary.json` |
| 1Password | `https://status.1password.com/api/v2/summary.json` |
| Notion | `https://www.notion-status.com/api/v2/summary.json` |
| Figma | `https://status.figma.com/api/v2/summary.json` |

- `#incidents` at the end leaves planned maintenance out. Cloudflare works on one of its data centres nearly every day.
- One part only: `"Filters": { "Include": ["Fortnite"], "Fields": ["title", "categories"] }`. The parts an incident is about are the categories of the post.
- Made with incident.io, not with Statuspage: OpenAI, Docker, Notion, FACEIT, Plex, Perplexity, ElevenLabs, Supabase, Tailscale. Their `summary.json` has no `incidents` while there are none; `/api/v2/incidents.json` has the last 25, solved ones included. XFeeder reads both kinds and both files.
- The Atom feed of such a page has one entry for an incident, posted when it appears; that it was solved is an edit of the same entry.

## Without a source

| Service | What was found |
|---|---|
| Cursor | since 2026-12-26 its page leads to status.x.ai, whose robots.txt excludes `/api/`, and the page itself refuses programs (403) |
| Steam | no status page by Valve. steamstat.us measures by itself and says that its data are not for others |
| Rockstar Games, Ubisoft, EA | their pages or files did not answer from here: not checked |
| Roblox, Unity, itch.io, Modrinth, CurseForge, Nexus Mods, Hugging Face, Spotify, WhatsApp, Telegram, Signal | another kind of page, or none |
