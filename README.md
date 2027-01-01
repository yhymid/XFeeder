<div align="center">

# XFeeder

**English** · [Polski](README.pl.md)

**News, game updates, commits and videos delivered to Discord and Telegram the moment they are found.**

</div>

XFeeder is one program that runs on your server. Every channel in `config.json` lists
feeds (RSS, Atom, JSON Feed, YouTube, GitHub, Steam) and where to post them (a Discord
webhook, a Telegram chat). XFeeder checks each feed at its interval, keeps what passes the
channel's filters, posts entries it has not posted before, and remembers them on disk, so
nothing comes twice after a restart. Changes to `config.json` and `.env` apply without a
restart; the web dashboard shows and edits the same settings.

<div align="center">

![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange?logo=rust)
![Version](https://img.shields.io/badge/version-3.2-blue)
![License](https://img.shields.io/badge/license-MIT-green)

</div>

<table>
  <tr>
    <td align="center"><img src="docs/showcase/blogs-v2.jpg" width="260" height="411" alt="News blog entries in Discord"><br><sub>Blogs</sub></td>
    <td align="center"><img src="docs/showcase/github-commits-v2.jpg" width="260" height="411" alt="GitHub commit feed in Discord"><br><sub>GitHub commits</sub></td>
    <td align="center"><img src="docs/showcase/valve-tracker-v2.jpg" width="260" height="411" alt="Valve / Counter-Strike 2 updates in Discord"><br><sub>Valve tracker</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/showcase/facepunch-tracker-v2.jpg" width="260" height="411" alt="Facepunch s&amp;box updates in Discord"><br><sub>Facepunch tracker</sub></td>
    <td align="center"><img src="docs/showcase/steam-v2.jpg" width="260" height="411" alt="Steam announcements in Discord"><br><sub>Steam news</sub></td>
    <td align="center"><img src="docs/showcase/youtube-v2.jpg" width="260" height="411" alt="YouTube uploads in Discord"><br><sub>YouTube</sub></td>
  </tr>
</table>

## Why XFeeder

- **One small binary.** Written in Rust: no Node.js, nothing to install next to it. Docker images are optional ([docs/docker.md](docs/docker.md)).
- **Light.** About 35 MB of memory and 1.5 % CPU with 10 channels and 32 feeds.
- **Does not post twice.** What was sent is remembered for each destination, through crashes and
  restarts; a post that nobody confirmed counts as sent, unless you want it again
  (`RetryUnconfirmed`). A new feed does not flood the channel with old entries.
- **Gets through Cloudflare.** Sites that block bots are fetched with a real browser
  (Scrapling) or FlareSolverr, and only when they actually block.
- **Looks good in Discord.** Cards with image, author and date (Components V2), in a channel,
  in a thread or each as a post of its own in a forum; Telegram with photos as well.
- **You decide what is posted, and when.** Per-channel filters (words or regex, maximum age,
  highest price) and check intervals; an alert when any of your feeds names a word; a post for
  each entry at once, silent ones at night, or one message a day with everything new.
- **No restarts.** Changes to `config.json` and `.env` apply on their own.
- **Shows what is slow.** 24/7 diagnostics measure the delay from publication to Discord and
  suggest what to change.
- **Web dashboard** for a phone and a computer: connect Discord, paste the address of a site, done.
  Black, light, no JavaScript; logs, charts, diagnostics and every setting are behind one switch.
- **Updates itself** when you press the button: to the newest release, or to the newest code,
  compiled on your server. A version that does not run there goes back by itself
  ([docs/deployment.md](docs/deployment.md#updating)).

<p align="center">
  <img src="docs/showcase/dashboard-computer.png" width="600" height="375" alt="The dashboard on a computer: the channels next to the one that is open">
  <img src="docs/showcase/dashboard-phone.png" width="173" height="375" alt="The dashboard on a phone: all is well, and what was sent lately">
</p>

**Sources:** the address of a page is mostly enough, the feed behind it is found: a site, its
category or tag, a YouTube or Telegram channel, a game on Steam. Read are RSS, Atom, JSON Feed,
YouTube, GitHub (commits, issues, pull requests, releases, branches), Steam (news, builds, sales,
Workshop items), the news and patch notes of some fifty games, drivers, free games (Epic, Steam,
GOG, Game Pass), Steam's sales, who is live on Twitch, new versions from Arch Linux, the AUR, Flathub,
npm, PyPI, crates.io, Google Play and others, new models on Hugging Face, outages of games and
services, weather warnings, prices and ads, and Discord channels. The whole list is in
[docs/configuration.md](docs/configuration.md#which-addresses-work-as-a-feed).
**Destinations:** Discord webhooks (channels, threads and forums), Telegram (chats, channels,
topics), Slack, Mattermost, notifications on a phone (ntfy, Gotify), and any address that takes JSON.

## Quick Install

The easiest way: download `XFeeder.zip` from [Releases](https://github.com/yhymid/XFeeder/releases/latest),
unzip it and follow `Instruction.md` inside (a ready-to-run Linux x86_64 binary). From source:

```sh
cargo build --release
cp target/release/xfeeder .
cp config.json.example config.json
cp .env.example .env                  # webhook URLs and tokens go here
./xfeeder --check-config              # validate
./xfeeder --dry-run --once            # test run: fetch everything, post nothing
./xfeeder                             # run
```

Or without editing a file: `./xfeeder dashboard`, then open `http://127.0.0.1:3000/`. It asks for
the webhook and the first site, and turns the worker on.

The smallest working `config.json`:

```json
{
  "channels": {
    "news": {
      "Webhook": "${DISCORD_WEBHOOK}",
      "RSS": ["https://example.com/feed.xml"]
    }
  }
}
```

Upgrading from 2.x: keep `config.json`, `.env` and `cache.json` and start `xfeeder` in the
same folder; nothing is posted again. From 3.2 and older: put the new program in the place of the old
one, once; after that **Settings → Update** in the dashboard does it.

## Docker Install

```sh
git clone https://github.com/yhymid/XFeeder && cd XFeeder
mkdir -p data
cp config.json.example data/config.json   # then edit it
cp .env.example data/.env                 # webhooks, tokens
sudo chown -R 65532:65532 data            # the images run as UID 65532
echo 'XFEEDER_IMAGE=ghcr.io/yhymid/xfeeder:latest' > .env
docker compose pull && docker compose up -d
```

To build it yourself, leave the `.env` out and take `docker compose build` in the place of `pull`.

Three images: `slim` (~17 MB), `scrapling` (with a browser for Cloudflare sites) and `full`
(with SteamCMD, for `steampics://` with a Steam account). Details: [docs/docker.md](docs/docker.md).

## Cloudflare Bypass

Every feed is first fetched with a plain request. Only when a site answers with a block or a
challenge page ("Just a moment…") does XFeeder open a real browser through
[Scrapling](scrapling/README.md), or ask FlareSolverr, and it can reuse the cookie it got for
plain requests. Measured in production: boop.pl takes about 26 s through the browser and
8–11 ms with the reused cookie. It passes Cloudflare's automatic check, not a CAPTCHA that
needs a person. How it works: [docs/architecture.md](docs/architecture.md#how-sites-behind-cloudflare-are-fetched);
setup step by step: [configuration guide, level 3](docs/configuration.md#level-3-hard-sites-that-block-bots-cloudflare).

## No Duplicate Feeds

Each entry gets an identity: a key from the source, else its link without tracking
parameters, else its guid, else a hash of its content. Identities of confirmed sends are
saved per channel and destination right after each send, so a restart, a crash, an edited
post or a link with `?utm_source=` does not post anything again. A new feed posts none of
its old entries, or only the newest `FirstRunSend`. Examples and limits:
[docs/architecture.md](docs/architecture.md#how-never-posts-twice-works).

## Documentation

| | |
|---|---|
| [Configuration guide](docs/configuration.md) | Easy → medium → hard (Cloudflare) setup, and every setting explained |
| [JSON lists](docs/json-lists.md) | Any API as a feed, with examples to copy: launches into space, prices on GOG, anti-cheats on Linux, exchange rates, the air |
| [Pages without a feed](docs/pages.md) | News, blogs and patch notes of sites that have no feed: the address of the page is enough |
| [Prices, ads, flats, events](docs/prices.md) | Pages without a feed: a post when a product gets cheaper or is there again, and for each new ad, with addresses to copy |
| [Calendars](docs/calendars.md) | Matches, races, concerts, meetings, days off from any `.ics`: a post when an event begins, an hour before, or when it is announced |
| [Dashboard](docs/dashboard.md) | Every page of the web dashboard, access over SSH, security; [why it looks as it does](docs/dashboard-design.md) |
| [Docker](docs/docker.md) | The three images, data folder, dashboard and Steam builds in Docker |
| [Deployment](docs/deployment.md) | Building on a server and running under systemd ([unit files](deploy/systemd)) |
| [Scrapling](scrapling/README.md) | Installing the browser for sites that block bots |
| [Architecture](docs/architecture.md) | How the code is organised, how duplicates are prevented, how Cloudflare sites are fetched |
| [3.1 research audit](docs/RESEARCH_3_1_ARCHITECTURE.md) | Architecture, delivery reliability, SSRF, Discord/Telegram limits, Scrapling and benchmark recommendations |
| [Roadmap](docs/roadmap.md) | What was taken from similar projects and what may come next |
| [Beta source audit](docs/BETA_SOURCE_AUDIT_2026-12.md) | Static review of Beta: confirmed bugs, security gaps, uncertainties and remediation priorities |
| [Rust notes](docs/rust-notes/README.md) | What others learned about services written in Rust, and what was measured here: memory, CPU, async, delivery, HTTP, dates, dependencies, testing |
| [Changelog](CHANGELOG.md) | What changed, with measurements |

## License

[MIT](LICENSE)
