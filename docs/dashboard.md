# Dashboard

**English** · [Polski](dashboard.pl.md)

`xfeeder dashboard` is a web page for a running XFeeder: what it sent, which sites it follows
and where to, and for those who want it, logs, diagnostics and every setting. It is part of the
same binary, uses no JavaScript and needs nothing else installed. It is made for a phone first;
[why it looks as it does](dashboard-design.md).

## Starting it

```sh
./xfeeder dashboard --data-dir /path/to/folder   # folder with config.json, .env, cache.json
# http://127.0.0.1:3000/
```

On a server, run it as the systemd service `xfeeder-dashboard` (see
[Deployment](deployment.md#dashboard)); it starts, stops and restarts together with the
worker.

The dashboard and the worker are separate processes. The dashboard never sends posts
itself and never writes the worker's history files (`cache.json`, `sent.json`): it edits
`config.json` and `.env`, reads the worker's telemetry, and passes requests such as
"check now" to the worker through small files (see [Requests to the worker](#requests-to-the-worker)).

## Access and security

| Situation | What to do |
|---|---|
| Your own computer | Open `http://127.0.0.1:3000/`. No password is needed on `127.0.0.1`. |
| A server | Keep it on `127.0.0.1` and open an SSH tunnel: `SSH_KEY=~/.ssh/key scripts/dashboard-tunnel.sh user@server`. Any local port works: `scripts/dashboard-tunnel.sh user@server 8080`. |
| Reachable from a network | Set `XFEEDER_DASHBOARD_PASSWORD`, `XFEEDER_DASHBOARD_HOST=0.0.0.0` and, behind a reverse proxy with HTTPS, `XFEEDER_DASHBOARD_PUBLIC_ORIGIN=https://feeds.example.com`. |
| A path of a site that you have, like `https://example.com/xfeeder/dashboard/` | See [below a path](#below-a-path-of-a-site). |

- Without a password the dashboard refuses to listen on anything other than a loopback
  address.
- Requests are accepted only for the expected host name (on loopback: `127.0.0.1`,
  `localhost`, `[::1]` with any port) and form posts only from the same origin.
- The login cookie is `HttpOnly`, `SameSite=Strict` (and `Secure` over HTTPS) and lasts
  `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` (12 h).
- Ten passwords can be tried in a minute. A browser that has logged in before has ten of its
  own, so strangers who guess do not keep you out. It is known by the cookie
  `xfeeder_known`, for 180 days or until the password changes; that one alone logs nobody in.
- Pages are plain HTML with a strict Content-Security-Policy (`default-src 'none'`): no
  scripts are loaded or run. Search engines are told to leave them out (`X-Robots-Tag: noindex`).
- Secret values from `.env` are never shown; only whether they are set. Webhook URLs,
  tokens and cookie values are removed from logs, activity and diagnostics.

| Variable | Default | What it does |
|---|---|---|
| `XFEEDER_DASHBOARD_HOST` | `127.0.0.1` | Address to listen on. |
| `XFEEDER_DASHBOARD_PORT` | `3000` | Port. |
| `XFEEDER_DASHBOARD_PASSWORD` | – | Password; required for a non-loopback address. |
| `XFEEDER_DASHBOARD_PUBLIC_ORIGIN` | – | Public `https://…` address behind a reverse proxy. |
| `XFEEDER_DASHBOARD_BASE_PATH` | – | The path of that address below which the dashboard is, like `/xfeeder/dashboard`. |
| `XFEEDER_DASHBOARD_WORKER_CONTROL` | `on` | `off` hides Start/Stop/Restart and refuses them, for a worker that runs as its own service or container (Docker). A second worker on the same `cache.json` is refused anyway: the worker holds a lock on `cache.json.lock`. |
| `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` | `12` | How long a login lasts. |
| `XFEEDER_DASHBOARD_LAYOUT` | – | `classic`: only the pages of the [Developer section](#developer-section), at the addresses and with the menu that they had before there were others. |
| `XFEEDER_SERVICE_UNIT` | `xfeeder` | systemd unit whose journal the **Logs** page reads. |
| `XFEEDER_UPDATES` | – | `off`: no [updates](deployment.md#updating) from the dashboard. `docker`, as in the images: the page says how a new image is got. |

These can be set in the environment, in the systemd unit or in `.env`. The `.env` editor
in the dashboard hides and protects the `XFEEDER_DASHBOARD_*` and `XFEEDER_UPDATE*` lines.

### Below a path of a site

The dashboard can share an address with other pages, here with nginx at
`https://example.com/xfeeder/dashboard/`. It stays on `127.0.0.1`:

```sh
XFEEDER_DASHBOARD_PASSWORD=CHOOSE_A_STRONG_PASSWORD
XFEEDER_DASHBOARD_PUBLIC_ORIGIN=https://example.com
XFEEDER_DASHBOARD_BASE_PATH=/xfeeder/dashboard
```

```nginx
location /xfeeder/dashboard/ {
    proxy_pass http://127.0.0.1:3000;
    proxy_set_header Host $host;
}
```

All its links, forms and redirects have the path then, and the rest of the site is not sent the
login cookie. The path may also be taken off by the proxy (`proxy_pass http://127.0.0.1:3000/;`),
and through an SSH tunnel the dashboard opens without it as before.

## Language

The pages are in the language of the browser, English or Polish. **Settings** changes it
(remembered in the `xf_lang` cookie). Feed content, log lines and file contents are shown
as they are.

## Pages

Four places are in the menu, at the bottom of a phone and on the left of a wide screen. From
1200 pixels on, what is one press away on a phone stands beside it: the list of channels next to
the one that is open, the last posts next to the state, from 1800 pixels also what the open
channel sent. What can be pressed has a grey shape, all else is text. After a change there is **Undo**, which
gives back the `config.json` from before it (`config.json.bak`), as long as nothing else was
changed since.

### Start

One line says how it goes: all is well, something to repair, or off (with a button that turns
it on, when the dashboard controls the worker; whether one runs is known by its lock of
`cache.json`). Below it, what was sent today, **Add a site**,
what to repair, and the last posts. To repair is only what needs somebody:

- a channel whose webhook Discord does not know any more, or that has none: **Give a new
  address**;
- a site that has not answered for a day, with the reason in words, or one with nothing to
  follow: **Try now** or **Remove site**.

### Adding a site

Paste the address of a site, a game, a channel on YouTube or Twitch, a repository (`https://`
may be left out, and `@name` is a channel on YouTube). XFeeder looks there once and shows the
last entries; then choose the channel. The worker looks at a new site at once, not at the next
check of its channel, and **Send the newest entry at once** posts that one, to see that it
works, whatever `FirstRunSend` is (in quiet hours, and with `DigestAt`, with the next message; the
page says when that is).

A calendar (`.ics`, `webcal://`, the page of a public Google calendar) shows what comes next in it
and asks when the post should come: when an event begins, an hour or a day before, or when a new one
is added. [Other times](calendars.md#when-the-post-comes) go behind the address.

**No address? Choose** has a few that work as they are: free games, Minecraft, Fortnite, sales on
Steam, a picture of the day and others, some of them different in Polish.

**Another channel on Discord** asks for the address of a webhook, with the three steps on
Discord that lead to it, and for a name. The address goes to `.env` as `DISCORD_WEBHOOK_1`, `_2`
and so on; `config.json` has only that name. An empty installation begins with this page.

### Channels

All channels with a switch (`Enabled`), how many sites each has and when it posted last. The
page of a channel has its sites, a cross that removes one, and nine settings:

| On the page | In `config.json` |
|---|---|
| Without a sound | `Silent` |
| Whole articles | `FullText` |
| Who to ping | `Ping`: nobody, everybody who is online, everybody or one role; for every post or for some words. Several rules, single people, discounts and prices are left to the full form. Only with a webhook. |
| Quiet at night | `QuietHours`, with `Collect` when it is new |
| Only with these words, Never with these words | `Filters.Include`, `Filters.Exclude`. Patterns and rules for single fields are left to the full form. |
| One message a day | `DigestAt` |
| How often to look | `TimeChecker` |
| Where it sends | `Webhook`: a new address, also when the old one is gone |

### Posts

The last hundred posts by day, and a search in the titles and channels of the last 2,000. On a
wide screen the channels are beside them: a press shows the posts of one
(`/posts?channel=NAME`).

### Settings

For all channels (`ChannelDefaults`): without a sound, whole articles, quiet at night; a
reminder three hours before a free game ends (`Settings.GiveawayEnds`); the language of the
posts (`Settings.Language`). For this browser: its language, and **Developer mode**, which puts
the section below into the menu (the `xf_developer` cookie; it hides pages, it does not lock
them).

**Update** says which version runs, what is new, and has one button for it. New versions come from
**Main**, the finished releases, or from **Beta**, the newest code, which is compiled on the server
(`Settings.UpdateBranch`). While it works the page shows how far it is; it may be closed meanwhile.
The worker and the dashboard go on as the new version by themselves, and a version that does not run
here goes back by itself; **Back to …** does it by hand. Who opens the page asks GitHub what there
is, and who opens the settings at most once a day. All of it, and what Beta needs:
[deployment.md](deployment.md#updating).

## Developer section

All that the dashboard had before: nothing of it is needed from day to day. Its pages:

### Overview

- **Worker control**: whether the worker is running. A worker started from the
  dashboard can be started, stopped and restarted here; a worker run by systemd shows the
  `systemctl` command instead. With `XFEEDER_DASHBOARD_WORKER_CONTROL=off` (Docker) there are no
  buttons, only a note.
- Counters since the worker started: checks, posts, errors, durations.
- **Posts per day** (last 30 days) and **posts per channel** (last 7 days) charts.
- **Recent posts** with links to the Discord messages, and **Recent problems**.
- **Feeds with problems**: feeds that fail, are blocked or answer slowly, with what the
  worker does with each: retried at the next check, paused until a time (after 3 failures in
  a row the wait doubles, up to 6 h), or disabled (`Settings.DisableAfterFailures`).
- **Steam builds (steampics://)**, only with such sources: the state (live mode, every few
  minutes, or an error; with or without SteamCMD), how many games are read with the Steam
  account, games Steam shows no depots for (no builds or branches for them), Steam's last answer
  and error, a failed login's anonymous pause, and live mode's connection, last poll, Steam change
  number and the checks it started. Updated after every answer, in live mode at least every
  `MinIntervalMinutes`.

### Full settings of channels

The list of channels in the order of `config.json`, with the destination (webhook name
and Discord channel, checked by a read-only request; a deleted webhook is shown as a
warning), the real check interval and the feeds.

- **Edit**: all channel settings in one form (`Label`, destination, feeds, interval,
  `Filters`, `FirstRunSend`, one message at set times (`DigestAt`), silent posts, picture and text
  from the article page, quiet hours); the rest as JSON under **Other settings**. Saving a channel of a list group pins its current history
  key (`CacheKey`), so editing it does not post old entries again.
- **Duplicate** and **Delete** (with a confirmation page).
- **OPML** (under the list): **Export OPML** downloads every channel's feeds as one OPML
  2.0 file, a folder per channel, the addresses as written in `config.json`. **Add feeds**
  takes pasted OPML text (from another reader, nested folders too, up to 2 MB) and adds its
  feeds to the chosen channel: feeds the channel already has and addresses that are not
  http(s), `rsshub://` or `steampics://` are skipped, and the history key is pinned as when
  the channel is saved, so nothing old is posted because of the new list.
- Clicking a channel opens its **channel page**:
  - destination, interval, posts in the last 7 days, number of remembered entries,
    webhook check;
  - a posts-per-day chart, the feeds table and recent posts;
  - for a channel that posts at set times (`DigestAt`) or collects in its quiet hours: what
    waits for the next message, and when that is;
  - **Check now**: the worker checks all feeds of the channel on its next tick (at most
    30 s);
  - **Pause** / **Resume** (`Enabled` in the config): a paused channel is not checked, but by
    Check now. Resumed, it posts what its feeds still list and it has not posted yet.
  - **Delivery history**: the entries the channel remembers as already posted, with
    titles. **Forget** removes one of them, so it **will be posted again** on the next
    check if the feed still contains it.

### Feed page

Opened from a feed link: where the feed is used, its real interval (also with
`AdaptivePolling`), health, whether the browser (Scrapling) or a solver is used, the last
saved entries, and hints. When a channel that has the feed has filters: which of the saved
entries they leave out, and why. For a web page also which feed is read for it, or that none was
found. **Test now** downloads the feed once and shows the entries as
XFeeder reads them; it sends and saves nothing. A paused or disabled feed has **Fetch
again**: the worker clears the pause or the disabled mark and fetches the feed from its next
check (at most 30 s).

### Rebuild posts

Posts sent to Discord (from `sent.json`), newest first, with filters by channel and by
text. **Rebuild** edits a sent message so it uses the current layout (the same as
`xfeeder rerender` for one post); nothing new is sent.

### Activity

Events of the worker in readable form (checks, sends, errors, Scrapling decisions), with
filters by channel, feed and text. Clicking a channel or feed name filters by it.

### Logs

The last 200–5000 lines of the worker's systemd journal (`journalctl -u xfeeder`),
newest first, with an "only warnings and errors" filter and a search box. Secrets are
removed before display. The dashboard user needs read access to the journal (member of
the `adm` or `systemd-journal` group); `sudo` is not used. Set `XFEEDER_SERVICE_UNIT` if
the unit has another name.

### Diagnostics

- **System**: version and git commit, worker PID and uptime, memory of the worker and
  the dashboard, GitHub API limit (remaining / limit, reset time), sizes of the data files.
- **Recorder**: whether `Settings.Diagnostics` is on, and the latest report
  (`diagnostics/summary-*.md`: delay from publication to Discord, slowest feeds, hints).
- **Files**: the diagnostics files on disk.

### Full settings

- **General**: `Logs`, `DebugExpert`, `MaxConcurrentChannels`, `MaxConcurrentFeeds`, `FirstRunSend`.
- **Diagnostics recorder**, **Adaptive polling**, **Steam + SteamDB in one post**
  (`SteamMerge`), **Posts and feeds** (`Language`, `SteamLanguage`, `GiveawayEnds`, `TidyPosts`,
  `PostSubject`, `DropBrokenImages`, `PostVideos`, `FindFeeds`, `QuickRecovery`, `RoundTimes`,
  `HonestUserAgent`, `MovedEntries`, `SkipOldEntries`, `OncePerChannel`, `GiveawayStarts`,
  `OnTime`, `SendJournal`, `RetryUnconfirmed`, `SkipCrashingFeeds`), **Cloudflare**
  (`Scrapling.ReuseClearance`) and **Telegram** (defaults for all channels). Each one writes the setting described in the
  [configuration guide](configuration.md), so switching it off restores the earlier
  behaviour.
- **Network**: limits and timeouts of the `network` section.
- **Secrets (.env)**: which variables used by `config.json` are set; set or replace a
  value without seeing the old one.
- **Saved Cloudflare clearances**: sites with a cookie in `clearance.json`, with expiry;
  **Forget** deletes one (the worker notices the change on its own).

### Files

- **.env** editor: all non-reserved lines. The previous file is kept as `.env.bak`.
- **config.json** editor: the whole file, checked before saving. The previous file is kept
  as `config.json.bak`.

## How saving works

- Every form carries the revision of the file it was made from. When the file was
  changed in the meantime (by hand or in another tab), saving is refused ("The configuration
  changed on disk since this page was opened"); reload and try again.
- The file is written atomically with mode `0600`; the previous version is kept as
  `.bak`.
- The worker reloads `config.json` and `.env` on its own, usually within seconds; no
  restart is needed (except for `Settings.Diagnostics`).

## Requests to the worker

**Check now**, **Forget** and a new site change the state of the running worker, which keeps
`cache.json` in memory. So the dashboard writes one small JSON file per request into
`requests/` next to `config.json` (folder `0700`, files `0600`). On every scheduler tick
(30 s) the worker reads them, applies them and deletes the files.

- **Check now** makes the channel due immediately.
- **Forget** removes one id from the channel's history and saves `cache.json`. When the
  channel is running at that moment, the request waits for the next tick.
- **A new site** is checked at once in every channel that has it; with **Send the newest entry
  at once** its newest entry is posted. The file is written before `config.json` and waits up to
  ten minutes for a channel with the site.
- With `--dry-run` requests are applied in memory only.
- Invalid or oversized files are deleted; at most 100 requests are handled per tick.

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `403 Untrusted Host` | The address in the browser does not match. Use `127.0.0.1` or `localhost`, or set `XFEEDER_DASHBOARD_PUBLIC_ORIGIN` behind a proxy, which must pass the name on (`proxy_set_header Host $host;`). |
| Behind a proxy the page has no colours, or its links lead to other pages of the site | It is below a path that it does not know: set [`XFEEDER_DASHBOARD_BASE_PATH`](#below-a-path-of-a-site). |
| The dashboard does not start with a non-loopback host | Set `XFEEDER_DASHBOARD_PASSWORD`. |
| `Address already in use` | Another dashboard is running on the port, e.g. the systemd service. Use it, or set another `XFEEDER_DASHBOARD_PORT`. |
| Logs page: "Cannot run journalctl" or no lines | Add the dashboard user to the `adm` or `systemd-journal` group, or set `XFEEDER_SERVICE_UNIT`. |
| "changed on disk since this page was opened" when saving | The file changed after the page was opened. Reload the page. |
| Check now / Forget does nothing | The worker is not running, or runs with another data folder. Files left in `requests/` are picked up when it starts. |
| Webhook shown as missing | The webhook was deleted in Discord: create a new one and put its URL in `.env`. |
