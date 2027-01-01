# Changelog

Releases are cut by hand when enough has changed. Each release on GitHub uses the matching
section below as its description; of a section that is too long for GitHub it takes what stands
above the first `###` heading.

## Unreleased

**XFeeder updates itself** when you press a button in the dashboard: **Settings → Update**. You
choose where new versions come from. **Main** is the finished release: a program of some megabytes,
checked against its checksum, there in seconds. **Beta** is the newest code that has passed its
tests, compiled on your server in some minutes, with Rust's compiler fetched for it if there is none.
Worker and dashboard go on as the new version by themselves, without a console and a new login.

### Added

- **Updates from the dashboard** (`Settings.UpdateBranch`, `"Main"` or `"Beta"`), and the same as a
  command: `xfeeder update`, `xfeeder update back`. Nothing is updated without one of them.
  - The page says what is new, how far an update is, and, when something is missing for it (a compiler
    for C, memory, room on the disk), what to do about it before the button is pressed.
  - The new program has to start on this computer and to take the `config.json` that there is, or
    nothing changes. It is put into `updates/`, not over the installed one, so neither `sudo` nor a
    change of the systemd units is needed; the installed one hands over to it. After two minutes it is
    installed, where XFeeder may write there.
  - Both go on as the same processes. In the tests 63 requests came to the dashboard while it
    changed, and none was turned away; the longest waited 0.05 s. What was being posted is finished
    before.
  - A version that ends three times within two minutes is given up, and what ran before is back. **Back
    to …** does it by hand, and a program that somebody installs by hand wins over all of it.
  - Compiling took two minutes on two cores, 50 s the next time, and 1.3 GB of memory. Where 2.5 GB
    are free it may take three minutes and 1.7 GB, for a program that read 530 feeds in 1.6 s; the
    one made with less memory took 2.2 s, that of a release 2.4 s. It has the lowest priority, and
    the system ends it, never the worker, if memory runs out.
  - `XFEEDER_UPDATES=off` turns it off; the Docker images say how a new image is got instead.
  - XFeeder 3.2 and older have to be replaced by hand once.

- **Calendars** (`.ics`, `webcal://`, the page of a public Google calendar): matches, races, a league's
  schedule, concerts, meetings, days off. Put the address in `RSS`, and every event is a post when it
  begins; with `#before=1h` at the end an hour before (`30m`, `1d`, several with commas), with `#new`
  when it comes into the calendar. The worker wakes up for it, so the post comes within a second or two
  of the time and not at the next check.
  - Series with all their rules ("the last Friday of every second month"), days that are left out or
    moved, times in any zone by its name or by the file's own rules. 4,470 random rules give the same
    days as another implementation, and so do the 2,896 events that six real calendars have in 2027.
  - An event whose name changes (a match that gets its score) is not posted again.
  - In the dashboard the address goes into **Add a site**: the page shows the next events and asks when the
    post should come: when an event begins, an hour or a day before, or when somebody adds one.
  - Ready choices there: matches of a league, ski jumping, rocket launches, full moons and eclipses.
  - The page of a site's events leads to its calendar (The Events Calendar for WordPress, a `webcal://`
    link, one of Google's in a frame), and not to the site's blog. What led to a feed before still does.
  - [docs/calendars.md](docs/calendars.md) says where to find the address in Google Calendar, Outlook,
    iCloud, Meetup and elsewhere.

- **Posts on time** (`Settings.OnTime`, on): where a source says when something begins, the worker looks
  at it in that second and not at the next check: the next game that Epic gives away, a free weekend, a
  sale or a fest on Steam, a game of your wishlist that comes out. In December two of Epic's games came
  five and seven minutes late; now it is a second. A mystery game is asked for every minute until Epic
  says what it is.

- **Different people for different things in one channel**: `Ping` takes a list of rules, each with
  its own roles, words, feeds and text, so one role hears of Epic and another of GOG. New in a rule
  are `Exclude`, `MinDiscount` ("only from 90% off") and `MaxPrice`; an entry that names no discount
  or price does not ping for one. A digest mentions by each rule once. What was written before means
  what it meant.

- **Who gets a ping, in the dashboard**: the page of a channel asks who Discord should notify of a new
  post: nobody, everybody who is online, everybody, or one role; and for which words, if not for all.

- **Long posts that unfold** (`FoldText` of a channel, off; in the dashboard "Fold long texts"): the
  beginning of a text is in view, and "Read more" shows the rest in the same Discord message. So a
  channel of patch notes or long articles can be looked through, and still be read there. Discord has
  had that part of a message since 18 December 2026, and a plain webhook may send it. The text is
  parted where a paragraph ends, a heading goes with its text, and the headings of the rest stand
  under "Read more". Of 7,718 posts of 530 feeds 44% fold: 480 characters in view at the median, up
  to 3,500 in all. `true`, or so many characters.

- **Podcasts that play in Discord** (`AudioPlayer` of a channel, off): the post of an episode, or of an
  article read aloud, has Discord's own player under its text, on a computer and on a phone. Discord
  makes one for the address of a sound file since 23 November 2026, in a classic message only, so such
  a post has no frame, picture or button. Tried with episodes of four publishers, also behind the
  redirects that count listeners. Without the option the button "Listen (52 min)" stays.

- `xfeeder preview --channel NAME --saved --json --payload`: the posts that a channel makes of what the
  worker has saved, as Discord gets them, without asking any site. Good for trying `FoldText`, a
  `Template` or `Replace` on hundreds of posts.

- **When there is a chance to see the aurora**: NOAA's alerts of magnetic storms as posts in plain words
  (`https://services.swpc.noaa.gov/products/alerts.json#kp=6`): a storm is possible on a day, is coming
  or has begun, how strong it is, and how far south an aurora can be expected, in Polish posts where in
  Poland. Everything else on that list is left out.

- **More to choose from without an address** ("No address? Choose" in the dashboard): the aurora, phones
  (in English), Discord's own news, films, series and anime, sport.

- **Pictures that a feed marks as adult are blurred until somebody presses them**
  (`Settings.HideAdultPictures`, on): Mastodon says it of every post its author calls sensitive,
  DeviantArt of mature works, PeerTube of its films. Discord and Telegram have spoilers for that; on
  Slack and Mattermost the post goes out without the picture. Such an entry has the category
  `Sensitive`, so `Filters` can leave it out. (`false` = shown like any other, as before.)

- **A tighter fence for the systemd services**, if you want it:
  `deploy/systemd/hardening.conf.example` leaves the worker and the dashboard nothing but their own
  directory and the network. systemd's own rating goes from 8.8 to 1.5 (lower is better).

### Changed

- What begins and ends on one day says that day once: "February 12, 2027 20:30 – 22:30" (events,
  maintenance, warnings, offers). `Settings.TidyPosts: false` writes both dates in full.

- **Paragraphs of an article have an empty line between them** (`Settings.ParagraphGaps`, on). One right
  under the other they were a wall of text on a phone, as a look at the posts of 400 sites showed.
  Lists, headings with their text, the notes of a patch, quotes and code stay together. The posts get 3%
  higher by it; with the new `FoldText` they are a fifth lower than before. (`false` = as before.)

- **Feeds of one site that does not answer no longer hold up their own channel.** They are asked one
  after the other, and while they waited for their turn they took the four places that a channel
  has. Behind five feeds of a server that takes requests and never answers, the other eight were
  posted after 93 s, and now after 3. The check of a channel with three sites of ten feeds each, one
  site after the other, takes 3.4 s instead of 8.1. No site gets more requests than before.
  (`OvertakeSlow: false` = as before.)

- **A program that you compile yourself, or that an update from Beta compiles, needs a third less
  memory.** It has the allocator of your system (glibc), which kept what the release gives back. The
  worker with 668 feeds and pages, a tenth of them with news: 121 MB before, 76 MB now, for 4 % more
  CPU time. The release (musl) is as it was: 65 MB, and 40 % more CPU time than either. glibc's own
  variables (`MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_`) have the last
  word: `MALLOC_ARENA_MAX=8 MALLOC_MMAP_THRESHOLD_=33554432` is about as before.

- The dashboard tells search engines to leave it out (`X-Robots-Tag: noindex`), for those who have it
  on a public address.

- The Python environment of the browser worker (Scrapling) has the 23 packages that XFeeder needs
  instead of 75, so the Docker images with a browser lose 77 MB, and no web server, notebook or other
  tool of Scrapling's is installed with it. Each file of the list has its checksum now, and pip takes
  no other one. An environment that exists goes on working.

### Fixed

- The script that comes along when somebody copies a product's table from Amazon into a deal is left out
  ("4,2 (1 456) var dpAcr…; P.when('A').execute(…"), and "5:1 -&gt; 5:7" has an arrow.
- The dashboard said "not looked at yet" for ever of a source that has nothing now: nobody is live, no
  warning is in force, no new build of a game. It says that it works, or when its last post was. Of a
  calendar it says what comes next, and calls it by its name ("Ekstraklasa", not "ics.fixtur.es").
- Deals do not end with headings of pictures that the post does not have ("Preisverlauf", mydealz).
- `FullText` leaves out the things to buy under an article on something else ("Worth checking out on
  Amazon"), notes on affiliate links, readers' comments in the middle of an article and "Header image
  by …" (9to5Mac, 9to5Google, Electrek, Bikepacking).
- **The dashboard after its program was replaced by hand.** When a new program was moved over the old
  one while the dashboard ran, **Test** on a feed did nothing until the next restart, and the page with
  the diagnostics said "installed –": the system calls such a program "xfeeder (deleted)", and a path of
  that name leads nowhere. Both find the running program now.
- `FullText` leaves out a page's list of facts about itself (length, date, views: media.ccc.de).
- Deals of the Pepper sites whose authors pasted the description twice have it once.
- `FullText` reads articles in lines of a `<div>` also where the page has a list beside them
  (MyAnimeList: the whole news in place of 500 characters).
- A word that runs into a link, or out of one, is parted from it ("what time it is" + "that").
- The last lines of an article that lead to the site's lists and forum are left out ("Related
  Roundup:", "Tag:", "Discuss this article in our forums", MacRumors).
- `FullText` took the page that checks for bots for an article ("something about your browser made us
  think you were a bot", isap.sejm.gov.pl). The entry keeps the text of its feed.
- The sign in front of a game's name is one that shows on a dark theme (👾, not the dark grey 🎮).
- `FullText` gives a scientific paper its abstract (arXiv, journals), not the tools of its page.
- Deals of Slickdeals link their shop ("→ amazon.com"); 69 posts had
  "amazon.com/Amazon-Gro...to_dp_puis (slickdeals.net/…)".
- "Read also: [Another article](…)" between two paragraphs is left out also where the feed has the
  whole text, and so is the `https://t.co/…` of a picture at the end of a post from X in an article.
- **Lines that broke where they should not.** Discord on a computer begins a new line for a link with
  many words, so a sentence with one fell into three pieces: such a link is on its first words, and
  the others follow as text. Addresses over 50 characters show their site and last part, a price does
  not break after its thousands, and an address in a title is left out.
- The line with a beginning and an end ("In force", "Sale", "Maintenance") says "in 3 days" for the
  one that comes next only. With both it broke in the middle of a bracket.
- Deals of the Pepper sites without what their authors copied along: "Customer Reviews" at the end (9%
  of 671 deals), "About this item" and the title once more as the first line (7%).
- A list or some commands in a post at Hacker News were one paragraph: its authors type them with line
  breaks, which the site and XFeeder took for spaces. They are lines, and "> " is a quote.
- `OgImage` does not give every post of a site the same picture. What two other pages of a site have
  named already is the sign of the site (the eye of seclists.org, 43 posts), and entries that are
  places in one page (OpenAI's changelog, 30 posts) have none of their own. (`TidyPosts: false` = as
  before.)
- Three leftovers in the text of articles: the question of a player that asks about cookies first
  (GamingOnLinux; its video is a link now), videos about something else between the paragraphs
  (dobreprogramy.pl, benchmark.pl: "WIDEO" and a title) and the end of a broken picture tag
  (`wp-image-471309″ />`, mlecznepodroze.pl).
- `Replace` takes a link away with its words. Where a pattern took out all the words of one,
  `[](https://…)` stood in the post.
- A post of an episode that is edited (`xfeeder rerender`) keeps its "Listen" button: the sound file was
  missing in what `sent.json` keeps of a post.

- **A stranger who guesses passwords does not keep you out of the dashboard**: ten tries a minute
  were for everybody together, so ten wrong ones from anywhere were enough for "Too many tries. Wait
  a minute." on a dashboard that the internet can reach. A browser that has logged in before has ten
  of its own now; a cookie of half a year tells it, which holds after a restart and ends with the
  password. For all others nothing changes.

- A `Ping` whose only pattern could not be read pinged for every post. It pings for none, and the
  start and `--check-config` say why, as before.

- Three things that could only grow have an end: `steam_pics.json` lets go of a game that no channel
  has had for 30 days, `steam_pics.changes.jsonl` is put aside before it passes 20 MB, and a day's
  diagnostics count 5,000 kinds of warnings, each on its own.

- Two channels with the same feed that are checked at the same moment ask for it once. The second one
  waits for the answer to the first, also when that is an error: 30 feeds in two channels were 60
  requests and are 30, and a feed that never answers was asked six times in such a round and is asked
  three times. Before, when a site gave two states of a feed at once, the older one could be saved
  last. (`ShareFeeds: false` = each channel for itself.)

## 3.2 - Midnight Update (2026-12-31)

XFeeder has a new face: a black dashboard that needs no manual, on a phone and on a computer. Behind
it the release follows far more places, makes more of what a feed gives, and posts nothing twice when
a site, `config.json` or the machine misbehaves.

**Start.** Download `XFeeder.zip`, unzip it and run `./XFeeder dashboard`: Linux x86_64, nothing else to
install. `Instruction.md` in it says the rest, `Instruction.pl.md` in Polish.

**A dashboard for everybody.** `xfeeder dashboard`, connect Discord, paste the address of a site or
choose a ready one (free games, Minecraft, Fortnite, sales on Steam), done: no file to edit, an undo
for every change, and what is broken has the button that mends it. In the language of the browser,
English or Polish. Everything technical is behind one switch. It can also stand below a path of a
site that you have, like `https://example.com/xfeeder/dashboard/` (`XFEEDER_DASHBOARD_BASE_PATH`).
[Why it looks as it does](https://github.com/yhymid/XFeeder/blob/main/docs/dashboard-design.md).

**More to follow.** Free games (Epic, Steam, GOG, GamerPower), news and patch notes of games without
a feed (Riot, Blizzard, HoYoverse, Rockstar, EA, Ubisoft, Fortnite and others), NVIDIA and AMD
drivers, the changelogs of AI services, public Telegram channels, Bluesky, new versions from npm,
Flathub, the AUR and other registries, Steam Workshop. From Steam also giveaways and free weekends,
discounts, wishlists, new games of a studio, achievements, and builds without SteamCMD. Outages of
games and services, and warnings of weather. For most sites the address of a page is enough: XFeeder
finds the feed, and reads the page itself when there is none.

**Better posts.** Videos that play, larger pictures, texts without menus, buttons and repeated
titles, whole articles for feeds that give an excerpt (`FullText`), posts in forum channels, in
Polish (`Settings.Language`), under a name and a picture for each channel (`Username`, `AvatarUrl`),
quiet hours, digests, templates. Slack, Mattermost and any JSON webhook as destinations.

**Lighter.** 668 saved feeds and pages in 34 channels, checked every minute for seven minutes from the
first start on, a tenth of them with news each time: 61 MB of memory instead of 288, and 15 s of CPU
instead of 51 (31 December, 3.1 and 3.2 side by side). 100 feeds write a fifth to the disk.

**What changes without a setting.** Each of these is on, and `false` in `Settings` is as in 3.1:
`TidyPosts`, `FindFeeds`, `OncePerChannel`, `MovedEntries`, `SkipOldEntries`, `SendJournal`,
`SkipCrashingFeeds`, `QuickRecovery`, `HonestUserAgent`, `DropBrokenImages`, `PostVideos`,
`PostSubject`, `ForumPosts`, `CompactFeeds`, `PageLists`, `RoundTimes`, `OvertakeSlow`, `ShareFeeds`.
Four feeds of a channel are read at once (`MaxConcurrentFeeds: 1` as before), a post that nobody
confirmed counts as sent (`RetryUnconfirmed: true` as before), and at most 10,000 entries of a feed
are read (`network.maxFeedEntries: 0` as before). The dashboard has new pages
(`XFEEDER_DASHBOARD_LAYOUT=classic`: the old ones).

**Updating from 3.1.** Replace the binary and restart; `config.json`, `.env`, `cache.json` and the
feed state are read as they are. Tried with 445 RSS and Atom feeds on the same files: nothing was
posted again after the update, nor after going back to 3.1, and every new entry was posted once. For
the way back, a systemd unit with `Type=notify` needs `Type=simple` again.

### Added

- **A dashboard for everybody.** Four places, Start, Channels, Posts and Settings, made for a phone
  and for somebody who has never seen a `config.json`: one line says how it goes, what is broken
  stands below it with the button that mends it, a site is added by pasting its address, and every
  change has an **Undo**. Discord is connected in three steps, also in an empty folder, and the worker
  is turned on from there. Black, no scripts, no pictures, in the language of the browser. All that
  was there before is in the **Developer** section, which a switch in Settings shows: `/` is
  `/dev/overview` now, and `/channels`, `/posts` and `/settings` are below `/dev/` too; the JSON API
  has not changed. `XFEEDER_DASHBOARD_LAYOUT=classic` = as before (19 pages compared in both
  languages: the same). What people say of such pages and what follows from it:
  [docs/dashboard-design.md](docs/dashboard-design.md). With ten channels the first page has 207 words
  instead of 385 and is made in 9 ms instead of 45, with 445 sites in 42 ms instead of 249; a channel
  asks eight things, one on a page, instead of 34 in one form. Whether a worker runs is also known by
  its lock, and `config.json.network-runtime.json` says which destinations are gone (`refused`).
- **The dashboard on a computer: two pages at once.** From 1200 pixels on, what is one press away on a
  phone stands beside it: the list of channels next to the one that is open, also while something of
  it is being set; the last posts next to the state, and there the box for a new address; the posts as
  a table (what, where, when) with the channels next to it (`/posts?channel=NAME`); from 1800 pixels
  also what the open channel sent. Smaller things to press for a mouse. The pages of a phone are as
  they were, and a phone is not sent what only a wide screen shows (known by the word "Mobi" in its
  name). What people with computers say of pages made for phones is in
  [docs/dashboard-design.md](docs/dashboard-design.md).
- **The dashboard below a path of a site**: `XFEEDER_DASHBOARD_BASE_PATH=/xfeeder/dashboard` is for
  `https://example.com/xfeeder/dashboard/`, next to the other pages of that site. Links, forms,
  redirects and what a phone keeps for its home screen have the path, and the rest of the site is not
  sent the login cookie. The proxy may pass the path on or take it off, and without the setting
  everything is as it was. With nginx:
  [docs/dashboard.md](docs/dashboard.md#below-a-path-of-a-site).
- **Something to follow without an address**: the page that asks for one has a list to choose from,
  free games, Minecraft, Fortnite, GTA Online, sales on Steam, a picture of the day and others,
  partly different in English and Polish. Each was tried on 31.12.2026.
- **A site that was just added is looked at at once.** The dashboard tells the worker, which does not
  wait for the next check of the channel (up to `TimeChecker` minutes), and posts the newest entry of
  the site when that is wanted, whatever `FirstRunSend` is. Until now there was nothing to see before
  the site wrote something. With `"TimeChecker": 30` the post was there 21 seconds after the press. A
  request of its own in `requests/` (`added`), written before `config.json` is; it waits up to ten
  minutes for a channel with the feed. What a channel knows already is not posted again for it.
- **Try a channel's filters on what is already there**: `xfeeder preview --channel NAME --saved` takes
  the entries that the worker has saved of its feeds and says how many pass, of how many feeds and of
  the last week, why the others do not, and lists the newest with the words that were found. Nobody
  is asked: 19,167 entries of 946 feeds take a second or two.
- **Where the word stands** (`Filters.ShowMatch`): a post of a channel that looks for words begins
  with the line of its text that has them, "🔎 Works with laptops, **Steam Deck**, ROG Ally", when the
  title does not. A long article is cut long before the word that brought it. `xfeeder preview
  --channel NAME` shows the same line under every entry that passes, with or without the setting.
- **An alert when any of your feeds names a word, and lists over other channels.** The `RSS` of a
  channel can name channels: `xfeeder://channel/News` is what the channel `News` follows (by its name
  or `Label`), `xfeeder://channels` what all others do. With `Filters` such a channel posts whatever
  names a game or a person, wherever it is published; with `DigestAt` it lists the day; it can have
  the same feeds for another server. A feed added to `News` is in it too. Its feeds are not asked
  again: it looks at what the other channel has read, within seconds of something new. Its history is
  its own and does not depend on what the others follow. `xfeeder --check-config` names a channel
  that is not there.
- **A feed of several channels is asked once** (`Settings.ShareFeeds`, on; `false` = as before). Each
  channel checked its feeds on its own, so one that stands in the channel of its articles and in the
  one with the daily list was asked twice, often within two minutes. What the check of one channel has
  read in the last two minutes (at most a quarter of `TimeChecker`) now does for the others, as after
  an answer "not modified", and a channel that only collects makes do with half of its `TimeChecker`.
  When one channel finds something new, the others with that feed look at once (`AdaptivePolling`),
  so an entry comes to all of them together. "Check now" in the dashboard always asks. Measured with
  12 feeds in two channels and a daily digest: 61 requests in 25 minutes instead of 183, and the
  posts came as soon after publication as before (169 seconds on average).
- **Filters by price and discount** (`Filters.MaxPrice`, `Filters.MinDiscount`, also in the
  dashboard's form): `"Filters": { "MaxPrice": 50, "MinDiscount": 60 }` leaves out what says that it
  costs more than 50, in its own currency, or is less than 60% off. Read from what the sources know
  (sales and giveaways of Steam, Epic and GOG, watched prices), the first line of a deal on Pepper,
  mydealz, hotukdeals and Dealabs, and titles ("$52.30 + Free S&H", "za 49,99 zł (70 zł taniej)",
  "-85%"); "£25 off", "42,85€/l" and "$142 million" are no prices. What names none passes. Of 415
  saved deals of six sites 391 name a price, and 40 a discount: with `FullText` the page of a deal is
  asked before the post, and one that does not fit then is not posted. `xfeeder preview --channel
  NAME` and the dashboard say why: `costs more than 50 (99.99)`.
- **Filters for single feeds of a channel** (`Filters.Feeds`): a text from the address of a feed and
  further filters for it, `"Feeds": { "pepper.pl": { "MaxPrice": 100 } }`. Until now a feed that
  needed a filter of its own needed a channel of its own. `xfeeder --check-config` names a text that
  is in no address.
- **A filter for several fields at once**: an item of `Include` or `Exclude` (also of `Ping.Include`)
  can be an object with a pattern, or a list of them, for each field, and fits when all of its fields
  do: `"Exclude": [{ "categories": "deals", "title": "/iphone|ipad/" }]`. A plain pattern is looked
  for in all `Fields`, so an author and a word of the title could not be asked for together. A rule
  with a mistake (an unknown field, a wrong regular expression) is left out whole, with a warning.
- **An offer that ended before its post says so**: "⌛ **Ended**" with the time, instead of "Free now ·
  until" with a time that has passed, and a button "Open" instead of "Claim" (`TidyPosts: false` =
  as before). It happens after quiet hours, a stop of the worker, or when the page of a deal says
  that it has expired. `Filters.SkipExpired: true` leaves such entries out.
- **A deal that has not begun says when it does.** Many are shared days before ("ab dem 11.01.2027",
  "Tylko w poniedziałek 4.01"), and their posts said "On sale now · until 16 January". Now it is
  "🏷️ **Sale** · from 11 January 2027 08:00 until 16 January 2027 20:00 · 1,29€", from the page of
  the deal (`FullText`; `TidyPosts: false` = as before). Eight such posts in one day of the live run.
- **Your own corrections of what posts show** (channel `Replace`, also in `ChannelDefaults`): what a
  site writes into every entry goes, or gets other words, in the title, the text or both:
  `"Replace": ["czytaj całość w gsmManiaK.pl", { "Find": "/^Thumb Score: .*$/", "In": "text" }]`. A
  text letter by letter or a regular expression, `With` for other words, `$1` for a group; a line
  that has nothing else goes with it. For posts, digests and templates of every destination;
  `Filters`, the history and the comparison with other feeds see what the site wrote, so a new rule
  posts nothing again. `xfeeder preview --channel NAME` names under each entry what the rules found.
- **A site that does not answer holds up its own channel and no other** (`Settings.OvertakeSlow`, on;
  `false` = as before). One channel is checked at a time (`MaxConcurrentChannels: 1`), so a channel
  with 20 feeds of a site that takes requests and never answers kept all others waiting: in ten
  minutes the one after it was not checked once, and none of its 30 new entries was posted. Now a
  channel that takes longer than ten seconds no longer counts, up to three of them, and those entries
  are posted after 35 seconds (median, with `TimeChecker: 1`), as if nothing was wrong. And a site
  that failed twice in a row through all three attempts gets one for each further address until it
  answers again: 154 requests instead of 450 for 50 feeds that get HTTP 503. Seen in the live run on
  26 December 2026: YouTube refused its feeds for hours, and channels were checked up to 81 seconds
  late. A solver (`Solver`) still gets one page at a time, or as many as `MaxConcurrentChannels`
  says: its browsers need memory.
- **A reminder before a giveaway ends** (`Settings.GiveawayEnds`, not set by default): `3` posts a
  free game once more three hours before its end, as "⏰ Last hours · until …". Once for each game,
  also when two sources of the channel have it, and not for one that is found in its last hours.
- **Sooner, with as many checks: right after the full and half hours** (`Settings.RoundTimes`, on;
  `false` = as before). Sites plan their articles for 6:00 or 14:30: 24% of 7,695 entries of 438 feeds
  had such a time, 28% one of five minutes, and most feeds show them within a minute. When half of a
  feed's newest entries have a round time, its checks fall 45 to 65 seconds behind those times
  instead of anywhere between them. Counted on the saved dates of 196 feeds, with the delays that the
  live run saw: an entry of a full or half hour is found after 3.7 minutes instead of 17 (median,
  `TimeChecker: 30`), after 1.6 instead of 5 with `AdaptivePolling`; 0.1 to 0.4% more checks. And
  tried with ten workers started a minute apart, on a feed with an entry every five minutes and
  `TimeChecker: 5`: each entry was posted 47 to 64 seconds after its time, and without the setting 3
  to 243 (59 and 128 on average). With `AdaptivePolling` all feeds of a channel are due at the same
  moment then, and are read in one check.
- **What a channel's filters leave out, and why** (`xfeeder preview --channel NAME`): reads the
  channel's feeds, or the addresses given, and says of every entry `✓` or `✗` with the reason: "no
  Include fits", "left out by Exclude /\bused\b/", "older than 48 h". Nothing is sent. The page of a
  feed in the dashboard says it of the saved entries, for every channel that has the feed. Until now
  a filter could only be tried by waiting for the next posts.
- **Notifications on a phone, and other services** (`JsonWebhook` as `{ "Webhook", "Body",
  "Headers" }`): the JSON that ntfy, Gotify, Microsoft Teams, Google Chat, Rocket.Chat and others
  want, with `{title}`, `{text}`, `{link}`, `{image}` and more in it. What an entry does not have is
  left out with its key, and what a feed says pings nobody there either (`@all`, `<users/all>`). The
  address alone sends the plain entry as before, and a channel that gets a `Body` keeps its history.
  Examples to copy are in the configuration guide (2.5); tried with a server that shows what comes,
  not with the services themselves.
- **What is offered, and until when, for Slack, Mattermost and other services too.** Discord and
  Telegram have a line for it, "🎁 Free now · until 26 December 2026 17:00"; the others got a free
  game without its end and a deal without its price. Slack and Mattermost have it under the text now,
  in plain words and by the clock of the machine (`TidyPosts: false` = as before). A `Body` of your
  own takes it with `{offer}`, the plain JSON has the values under `offer`, and `xfeeder preview`
  shows the line.
- **One message a day, or a week, with everything new** (`DigestAt`, not set by default;
  `src/digest_at.rs`): `"DigestAt": "18:00"`, `["08:00", "18:00"]` or `"Fri 18:00"` for a channel or
  in `ChannelDefaults`. The feeds are checked as always, nothing is posted in between, and at that
  time Discord and Telegram get one list: "🗂️ 35 new posts", feeds with several entries under their
  name in the order of the channel, then the rest, each title linked and with its site (or the game,
  the repository, the channel on YouTube). Behind it stands what is offered and until when: "Free
  now · until 28 December 2026 15:00", "Early Access · 44,09 zł", the day of an event. All of them,
  in several messages when it is long. The first one of the live run listed 56 entries of 55 feeds in
  three messages. When XFeeder was off at that time, the list comes after its start. "Check now" and
  `--once` send it at once. A run with three feeds, three times, a restart and one time missed: 30 of
  30 entries, none twice, two lists on the second and the missed one at the start. Also in the form
  of the dashboard.
- **Quiet hours that miss nothing** (`QuietHours.Collect`, off by default; `src/held.rs`): a channel
  is not checked in its quiet hours, and a feed that keeps only its last entries has dropped some by
  the morning. Of 758 feeds of the live run 17 went back less than eight hours, most of them lists of
  deals: mydealz 0.8 hours, hotukdeals 1.2, dealabs 1.9, Pepper 3.0, Slickdeals 3.4, instalki.pl 5.0,
  APKMirror 6.3. With `"Collect": true` the feeds are checked as always, nothing is posted, and what
  they had waits for the end of the window: all of it is posted then, each entry once, or with
  `"Digest": true` in one list. It is saved with the feeds' entries. A feed of three entries with a
  new one every 25 seconds, quiet hours of five minutes and a restart in them: 3 of the 12 entries
  were posted before, all 12 now, none twice. What is a state and no news (giveaways, warnings in
  force, prices, who is live) is asked for at the end only, as before. Also in the form of the
  dashboard.
- **Nothing is missed while Discord cannot be reached** by a channel that collects (`DigestAt`,
  `QuietHours.Collect`): what could not be sent is kept, and the feeds are checked at their interval
  while the channel waits longer and longer for its webhook. A webhook that failed for 83 seconds at
  the time of the digest cost 12 of 35 entries of such a run before; now all are in the next one,
  none twice, also after four minutes. And a digest that failed more than five times is tried first
  again, before its entries one by one: they failed as well, so it was not the digest. When Telegram
  is down and Discord is not, or the other way round, only the one that failed is tried again, and
  the other has its next message at the next set time (it got what came in one by one meanwhile).
- **Warnings in one message say where they are in force.** An office may warn each district on its
  own: "🗂️ 48 new warnings · Slovak Hydrometeorological Institute" (`DigestFrom`) was 48 times
  "Moderate icing warning". It is one line now for those that differ in nothing but the place:
  "🟡 Moderate icing warning · Bytča, Čadca, Kysucké Nové Mesto, … · 27 December 06:00 – 22:00".
- The page of a channel in the dashboard says what waits for its next message, and when that is.
- A digest in several messages mentions once (`Ping`), in the first one with an entry that would.
- A weekly digest lists what was fresh when it came in: `Filters.MaxAgeHours` and `RepostGuard` look
  at the age an entry had then, not at the one it has on Friday.
- What waits for the next digest or for the end of quiet hours goes with a channel that is renamed or
  gets another feed, as its history does, and so does the time of its last digest.
- **When somebody goes live on Twitch** (`src/twitch.rs`): put `https://www.twitch.tv/gamesdonequick`,
  the page of the channel, in `RSS`. "🔴 GamesDoneQuick is live: GDQ Hotfix Yule Log", with the
  category (a game), a still and the time of the start, once for each broadcast; one that breaks and
  is back within half an hour is the same. No account and no key: the page says it for search
  engines. Tried on 26 December 2026 with three channels that were live and two that were not. A
  check is 90 KB. Now and then (4 of 26 times) Twitch gives the page without those words; it is asked
  for once more after two seconds then.
- **What GOG gives away on its front page** (`src/gog.rs`). The address of GOG's free games asked its
  catalog, where such a game keeps its price: Memoria was free from 25 December 2026 on and the list
  was empty, as it has been for every giveaway. It comes from the front page now (two small requests
  more, 3 KB), with its end, the normal price, a picture, the systems it runs on and the rating.
  `https://www.gog.com/#giveaway` asks for it alone. A game that is given away again after 30 days
  is posted again. `#catalog` behind the old address = the catalog alone, as before.
- **A free game that was announced is posted again when it is free** (`Settings.GiveawayStarts`, on by
  default). Epic says days before what comes next, and the post on that (`Upcoming`, "⏳
  Upcoming · from …") was the only one: nothing came when the game could be claimed. DEATHLOOP was
  posted at 16:05 on 25 December 2026 and was free from 17:00, GamerPower's entry on it was left out
  as the same. Now it comes with "🎁 Free now · until …" and `Claim`, from the store or GamerPower,
  whichever has it first, and so does a free weekend on Steam that has begun. A game that was free
  before the update is not posted late, and "Mystery Game 11 - Holiday Sale 2026" is not posted
  before it has a name. `false` = one post, as before.
- **What is wrong, as posts** (`xfeeder://problems` in the `RSS` of a channel; `src/trouble.rs`). A
  worker that nobody watches said such things only in its log and on the dashboard. One post each
  for: a feed that has not answered for a day (`?hours=6` for another time), with the reason in
  words, and one when it answers again; an address that leads to no feed; a feed that answers, but
  has had nothing new for 45 days and for eight times as long as it used to; a channel whose
  webhook, thread or chat is gone, and that posts arrive again; a `config.json` that cannot be read
  while the last one goes on, and what in it does nothing; a feed at which XFeeder itself stopped.
  A YouTube channel and a Steam game are called by their name, not by the number in the address.
  Nothing is asked of anybody for it. After a restart, what was told is not told again.
- A post about a price that has not been lower since XFeeder looks at it has the category
  `Lowest price`: with `"Include": ["Lowest price"]` a channel gets only those.
- `XFEEDER_THREADS=1`: one thread for the work instead of two, for 3 MB less memory (278 saved feeds,
  seven minutes: 37 -> 34 MB, the same CPU). Without it, two as before.
- **Pages of news without a feed, by their links** (part of `Settings.PageLists`, on by default;
  `src/page_links.rs`, [docs/pages.md](docs/pages.md)). Put `https://www.anthropic.com/news`,
  `https://arcraiders.com/news` or `https://www.projektpulsar.pl/` in `RSS`, and nothing else:
  when a page names no feed, none is found and it says nothing for search engines, XFeeder reads the
  list of links that it consists of. The list is found by its form: many links between the same
  tags, each with a text as long as a title. No selectors, which break with the next design. A post
  has the title, the day ("16 grudnia 2026, 13:52 |", "4 days ago", "Dec 21", `/2026/12/16/`;
  whether 11/12/2026 is in December, the other blocks of the page tell), the picture and the first
  lines of its block. What the block does not say, the article's own page does, asked once right
  before the post: the day, a picture, its description, a title that was cut. A time that is still
  to come loses whole hours: focus.pl and chip.pl call the time in Warsaw UTC. An old article that a
  site shows again without a day is known by that and not posted (395 of 602 saved articles say when
  they came out). `FullText` works as with a feed. The address is the entry, and
  what was on the page once, has a day of more than a week ago or comes in at the end of a long page
  is no news. Measured on saved pages of December 2026: a list on 58 of 60 pages of a section, a tag
  or an author (of the other two one has a single article, one is drawn by a script) and on 10 of 12
  pages of news without a feed (two are drawn by a script); on 26 front pages of sites with a feed
  391 of the 424 articles of the feed that the page shows. 23 pages of 10.4 MB are read in 74 ms.
  Eight visits to a page in four channels, with articles added, one deleted, another page for once
  in between and a new design: every new article was posted once, and nothing else. `#links` behind
  an address reads the links also where the page names a feed, which is then not asked for. An
  address that says it is a feed (`/feed.xml`) is not read so, and neither is a source that had a
  feed. `false` = such pages give nothing, as before.
- **When Steam has a sale** (`src/steam_calendar.rs`):
  `https://partner.steamgames.com/doc/marketing/upcoming_events`, the calendar that Valve keeps for
  developers. "🏷️ Steam Winter Sale 2026 · On sale now · until 4 January 2027, 19:00" when it begins,
  and so for the fests for one kind of games; the four sales in the whole store and Next Fest are
  posts also when their days are known, change, or are called off. Some thirty events a year, all
  from ten in the morning in Seattle, summer time or not. The categories (`Sale`, `Next Fest`,
  `Fest`, `Started`, `Announced`, `Cancelled`) say what to filter.
- **Prices, ads, flats and events of pages without a feed** (`Settings.PageLists`, on by default;
  `src/page_list.rs`, `src/price.rs`, [docs/prices.md](docs/prices.md)). Many pages say what they
  show a second time, for search engines (schema.org). The page of a product is a post when the
  price changes, when it is sold out or there again: "📉 Lexar NM790 2TB: 1,599 zł", "Before: 1,743
  zł (−8%)", "The lowest price since 3 November 2026". A page with a list gives a post for each new
  thing, with the price, the place and the picture. After `#` in the address: `max=1500`, `min=200`,
  `prices`, `list`. Tried on 25 December 2026: 16 of 22 shops have such data (Skąpiec, Morele,
  ProLine, Sferis, Xbox, PlayStation Store, GOG, Nintendo, IKEA, allkeyshop and all of Shopify) and
  16 of 51 lists (OLX, Allegro Lokalnie, Gratka, Domiporta, eBilet, Eventbrite, Meetup). A list of
  addresses alone takes its names from the links of the page, and an hour without a zone is said as
  it is at the place. A page of 4 MB is read in 7 ms. Ten visits to a page of a product and one of
  ads, each in several channels: every change was posted once, an ad that moved up from the next
  page not at all, two ads of one title both. A price that goes there and back all day (allkeyshop:
  €12.39, €12.77, €12.39) comes again only when it stays for six hours, and a change of less than
  1 % since the last post is none (`#step=5` behind the address: less than 5 %); "sold out" and
  "available again" come twice a day, then only when it stays so for an hour. A page that names a
  feed, or led to one before, is read as before. `false` = as before.
- **New versions of apps from Google Play** (`src/registries.rs`): the address of the app's page is
  enough, `https://play.google.com/store/apps/details?id=com.discord`. A post has the version, what is
  new, the icon and the developer, in the language of the posts unless the address has `hl=`. The
  store has no API, so the data that its page is drawn with are read, in both forms it writes them
  in. Apps with another version for every device (Chrome, Telegram, Google Maps) come with the day
  of the update. Tried with 17 apps: 14 with a version, 3 with the day. What testers get the store
  shows to an account in the test and to nobody else; a beta with a page of its own works (Chrome
  Beta, Firefox Beta, Edge Canary, Brave Nightly). 200 KB for a check, 4 to 6 ms to read (debug
  build).
- **Betas and alphas of Android apps, from where they come first.** Discord's three channels
  (`https://tracker.vendetta.rocks/tracker/index`), Chrome on every system
  (`https://chromiumdash.appspot.com/releases?platform=Android`), a program's page at Uptodown
  (`https://instagram.en.uptodown.com/android`), and APKMirror's feed with the name and the developer
  apart and without the sentence that says it all again. Their categories are `Pre-release`, `Alpha`
  and `Beta`, for `Filters`. Measured on 25 December 2026 with 61 apps that had the same version in
  both places: APKMirror had it 48 hours after Google Play (median; a quarter within 3 hours, a
  quarter after 129 or more). Chrome's own list was 7 and 15 minutes before Google Play. Discord,
  WhatsApp and Instagram were not among 240 entries of APKMirror's feed. Discord's tracker had seven
  versions 5 to 63 hours before APKMirror (by the history of a program that asks it all the time).
  What a page says for search engines is read by `src/ld.rs`.
- **Apps of Samsung's Galaxy Store**, many of them nowhere else:
  `https://galaxystore.samsung.com/detail/com.samsung.android.goodlock`. Its API answers XFeeder's usual
  `Accept` with XML, so it is asked for JSON alone. It tells the day of a version, not the hour.
- What is new in an app, from the App Store, Google Play and the Galaxy Store: a line typed with "* "
  or "- " is an item even when it is the only one, the version is not said again under the title, and
  the notes of older versions below are left out (Good Lock's store page keeps those of a year).
- An address on store.steampowered.com that gets `l=polish` or loses it keeps its history: the entries
  are the same ones. Tried with four feeds: nothing was posted again.
- **A post about a YouTube video says whose it is and when it came out.** It had the title, the
  address and the picture: with fifty channels in one place nothing told them apart. Now "👤 arhn.eu
  • 🕒 25 December 2026 16:00" is under the picture as in all other posts, and the title is bold and
  as it is written ("*" and "_" formatted it). `TidyPosts: false` = as before.
- **Any JSON API as a feed** (`Settings.JsonLists`, off without the setting; `src/json_list.rs`): where
  the title, the link, the text, the picture and the rest are in the answer of an API that has names
  of its own, as ways (`mission.description`, `tags.name`) or texts with ways in them
  (`{title}: {price.final}`). `watch` is a value that changes, a price, a state, a date: when it is
  another than at the last check the entry comes again with what it was ("**Before:** 100 zł"). An
  empty list is an answer. Thirteen steps on a server of its own (new, cheaper, dearer, cheaper again,
  a price gone for once, a game gone and back): each change once, none twice. When the setting is
  added for a source that was followed before, changed or taken away, what the list has then counts
  as seen.
- **APIs whose address is enough**, or that of the page people see: the rating of a game on ProtonDB
  (`https://www.protondb.com/app/1245620`, a post when it changes), 1,167 games with an anti-cheat and
  whether they run on Linux (`https://areweanticheatyet.com/`), a word on Hacker News
  (`https://hn.algolia.com/?query=rust`), launches into space, currencies and gold of the Polish
  central bank, the air at a station in Poland. [docs/json-lists.md](docs/json-lists.md) has them all
  and says how to read any other, with prices on GOG as an example. Tried on 25.12.2026.
- **Warnings of weather, rivers and other dangers as a source** (`src/alarms.rs`): for Poland the
  lists of IMGW by county or voivodeship (`…/api/data/warningsmeteo#krakowski`, `…/warningshydro`) and
  the regional warning system (RSO: also roads, drinking water, air, attacks from the air), for the
  rest of Europe MeteoAlarm by country and region. "🟡 Gęsta mgła – 1. stopień", with what is to
  come, how likely, where, and from when until when in the reader's own time. Until now these lists
  gave nothing to read: IMGW's has names of its own for title and text and numbers for the counties
  (now by name, from the list of the statistical office, all 380), MeteoAlarm's has an entry for each
  of 208 counties with the same fog. `#…,level=2` = only from the second level on; a slip in the name
  of a region is told by `--check-config`. When nothing is in force IMGW answers 404, which counts as
  an empty list, or the first warning after it would have been taken for the first check and not
  posted. Checked on 25.12.2026 on the warnings of the day (IMGW 2, RSO 86, Germany 5) and in 13
  steps with a proxy that played the institute: each warning once, also one that looked like the last.
- **Outages and maintenance as a source** (`src/service_status.rs`): "are the servers down?" A post
  when something breaks, when maintenance is planned (with its times) and when it is over, with how
  long it took: "🔴 Discord: Message delays", "🟢 Discord: Message delays – fixed · It took 2 h
  14 min." Every page made with Statuspage by its documented API (Epic Games, Discord, GitHub,
  Cloudflare, OpenAI, Claude, Twitch, GeForce NOW, FACEIT, PlayFab, npm, Docker, … 34 of 74 services
  tried have one), Riot by game and region, PlayStation by country, Xbox and Nintendo from the files
  that their own pages load; Riot, PlayStation and Xbox also in Polish. No key, no login. The pages
  list only what is wrong now, so XFeeder compares each list with its last one; what breaks at once
  is one post. Checked on 25.12.2026 on the open incidents of Riot, Cloudflare and PlayStation, and
  from quiet to broken and back on a server of its own: each change once, none twice.
- **YouTube videos that play in their Discord post** (channel `YouTubePlayer: true`, off by default,
  also in `ChannelDefaults` and the dashboard's form). Discord makes a player only for a link in a
  classic message, and none in the newer kind all other posts are; so such a post is title, channel,
  time and link, and the player comes a second later. Tried on a real webhook with a video and a
  Short: an embed of the type `video` each, 1280×720 and 405×720. `xfeeder rerender` keeps a message
  in the layout it was sent in.
- **All of Steam in one language** (`Settings.SteamLanguage`: `"polish"`, `"german"`, …; off by
  default). Studios translate their news on Steam, and the feed of a game gives them when it is asked
  for: of 203 games 49 had some of their ten newest in Polish, 25 at least half, among them all of
  Counter-Strike 2, Dota 2, Deadlock, Team Fortress 2 and GTA V. The others come in English as before.
  One line does it for all games and groups, without a change of their addresses. All 203 feeds have
  the same entries, links and dates in both languages: switched on and off on one history, nothing was
  posted again. Also on the settings page of the dashboard.
- **Game Pass posts say what a game is about and who made it**, from Microsoft's catalog, which has it
  in Polish as well (`language=pl-pl` in the address; without `language` it is that of the posts).
  Asked once per product (440 KB for 20). `gamepass.json` is written only when something changed.
  `TidyPosts: false` = the text as before.
- **Steam in Polish** (`Settings.Language: "pl"`). XFeeder's own words were Polish, the store's were
  not: now it is asked for the names and descriptions of games in Polish, too ("Wiedźmin 4", "Nie
  ogłoszono"), for new games, wishlists, giveaways, discounts, charts and achievements. The page of a
  game in `RSS` leads to its news in Polish: Valve, CD PROJEKT RED and Rockstar translate theirs, all
  notes of Counter-Strike 2, Dota 2 and Deadlock among them. The same entries: 14 games had the same
  links, ids and dates in both languages. A feed's own address stays as it is and can get
  `/?l=polish`; `l=english` = English.
- What XFeeder says of a repository from GitHub's API is Polish with `Settings.Language: "pl"`: "Nowa
  gałąź", "Nowy tag", "Wydanie … projektu", "Zgłoszenie #6 w …". A post on a new branch or tag no
  longer says its title twice; below it is the commit, as a link.
- **`FullText: true` reads the articles of feeds that only have summaries**: antyweb.pl,
  dobreprogramy.pl, komputerswiat.pl, benchmark.pl, ithardware.pl, cyberdefence24.pl, space24.pl,
  fly4free.pl, thehackernews.com, therecord.media, asahilinux.org and others give two or three
  sentences on each article, 77 of the 526 saved feeds. Texts under 200 characters were read before;
  a summary of 300 looked like all there is. It is known by the feed: at least five texts, none of
  1,000 characters, none with a link, a heading or a list. Many sites write their summary for lists
  only and do not repeat it, so it stays above the article then. Of the 108 newest articles of 37 such
  sites 101 are whole now, before only the 51 whose text was that short or cut off by the feed. (The
  pages of purepc.pl and kopalniawiedzy.pl need a browser.) One request for each new entry, as for
  others. `"short"` or `TidyPosts: false` = as before.
- **Pages of a sitemap are called as they call themselves** (`src/og_image.rs`). A sitemap has only
  addresses, so xAI's news were "Partnernetworkannouncement" and "Grok 4 7". For a post the name is now
  taken from the page: "Introducing the SpaceX Super Intelligence Partner Network", "Introducing Grok
  4.7". One request for each new entry of a sitemap without titles of its own; the same request gives
  `OgImage` its picture. A name without a word of the address (a site that calls all pages the same) is
  not taken; then "grok-4-7" is "Grok 4.7". The entry's identity is its address, as before.
  `TidyPosts: false` = as before.
- **Path of Exile 2: patch notes and news from its own forum** (`src/poe2.rs`). With the full release
  in December 2026 they moved from www.pathofexile.com to a site that is a program without a feed:
  the old address has had none since, while the new one had five hotfixes from 23 to 25 December.
  `https://pathofexile2.com/community/patch-notes` and `https://pathofexile2.com/community/announcement`
  (the news) are enough. With the whole text, pictures, videos and the parts that the page has
  folded up.
- **Whole patch notes for more games** (`FullText`, `src/whole.rs`). The lists of news of game
  publishers have a title and a sentence. For Minecraft (Java and Bedrock), AION 2 and Wuthering
  Waves the text now comes from the file that the game's page or launcher reads: 26.70 of Minecraft
  Bedrock has 84 KB of changes, its post had 255 characters that ended within a word. Threads of
  Path of Exile's forum give their first post. An entry of Blizzard, Riot, EA, Ubisoft, Epic or AMD
  gets the text of its page also when its summary is long (the hotfixes of World of Warcraft, the
  fixed and known issues of AMD's drivers).
- **Deals with all that their page says** (`FullText`, `src/deal.rs`): the feeds of pepper.pl,
  mydealz.de, hotukdeals.com, dealabs.com, chollometro.com, preisjaeger.at and nl.pepper.com stop
  after 130 characters. Now a post has the whole text and what a reader looks for: the code, the
  price with the next best one and the discount against it, until when, what the delivery costs, and
  whether it is over already. "**eBay** · Code: `FIDUCHARBROIL`", "Sale −61% · until 31 December ·
  109,99€ ~~279,99€~~". From the data that the page has for its own scripts. Of 23 pages read on
  25.12.2026, 7 had a next best price, 6 an end, 5 a code. One page for each deal, only in a channel
  with `FullText`. `TidyPosts: false` = as before.
- **Posts in Polish** (`Settings.Language`: `"pl"`, `"en"` = as before): "Otwórz", "Odbierz",
  "Posłuchaj (52 min)", "Promocja −90% · do …", "Za darmo", "Data premiery", "15 nowych commitów",
  "Bestsellery Steama, 15–21 grudnia 2026", "Film na YouTube". XFeeder's own words only: texts of
  feeds, categories and the posts on builds stay as they are. On Discord, Telegram and in the
  dashboard's settings.
- **A name and a picture of its own for a channel's posts on Discord** (channel `Username`,
  `AvatarUrl`): channels that write through one webhook can be told apart, and with `{site}` each
  post comes from its site, with the site's icon. Tried on a real webhook: Discord refuses the whole
  post for a name with "discord" or "clyde" in it or for a wrong address; XFeeder leaves such a name
  out, and a post that is refused for its sender goes out again without it.
- **The wishlist of a Steam account as a source** (`src/steam_wishlist.rs`): the address of its page,
  `https://store.steampowered.com/wishlist/id/<name>/?cc=pl&l=polish`. A post when a game on it costs
  less, is given away, gets a release day or another one, and when it is out; `#sales=50` only
  discounts from 50 %, `#new` only days and releases. Most wishlists are for friends only: the
  address of the "Share" button is enough, and one that Steam does not show says what to do. What
  the owner knows makes no post (a game added with its discount in sight or after its release), and
  the discount a game comes out with is in the post on its release. The page's filters count. From
  a documented part of Steam's Web API (`IWishlistService/GetWishlistSortedFiltered`), without a key:
  on 25.12.2026 a list of 44 games gave 28 discounts and 10 games to come in 0.9 s, 193 KB unpacked.
  The token of a shared address is hidden in the logs.
- **The videos of an article are in its text** (`FullText`): "Watch the trailer:" had nothing under
  it, and a post about a video did not lead to it. Players of YouTube and Vimeo and files with
  controls are links where they stand; 27 of 388 saved articles have one. Not those beside the
  article, moving pictures, the video that every article of a site has, "polecane wideo". Players
  that a script loads (`data-src`, `<lite-youtube>`) count in feeds, too: Simon Willison's videos,
  konsolowe.info and Tom's Hardware have the link and the still, which 11 of their entries lacked.
  Also the numbers that end with a dash, 1 in 64. `TidyPosts: false` = no links, as before.
- **`xfeeder preview` says which switches help a feed**: "only the beginning of the text: 48/50
  entries (FullText takes the articles)", "little text: 29/30 entries", "few images (OgImage takes
  those of the pages)". `--pages` shows the entries as a channel with both posts them: the picture
  and the text of their pages, with its length. "Test now" on a feed's page of the dashboard lists the
  same hints.
  Its `text` line is now the text of the post; it was the feed's bare one, with names and values of a
  list glued together ("Time2026-12-19 21:36:22 UTC2026-…") that the post has in lines.
- **Podcasts can be listened to from the post**: an entry with a sound file has a button next to
  "Open", "Listen (52 min)", on Telegram a link. The file was nowhere in the post before. The length
  is the feed's (`itunes:duration`). Also for articles read aloud (Substack). 116 entries of 6 of
  526 feeds. `PostVideos: false` = as before.
- **New achievements of a game on Steam as a source** (`src/achievements.rs`): the address of the
  page with them, `https://steamcommunity.com/stats/1245620/achievements?l=polish`. A game gets them
  with an update or an add-on, now and then before one is announced. One post for all that are new,
  with their names, what they are for (behind a spoiler where the game hides it) and the picture of
  the first. Steam lists what there is and not since when, so XFeeder compares with its last list; a
  name that goes missing for a check is not new when it is back. No key or account.
- **Many new entries at once as one message** (channel `"DigestFrom": 4`, off by default, also in
  `ChannelDefaults` and the dashboard's form): a check that finds four or more new entries of one
  feed sends one message with their linked titles instead of a post for each. Its first line says
  what came and from where: "🗂️ 15 new commits · yhymid/XFeeder · Beta", "11 new games · Xbox",
  "6 new videos · …", "8 free games · GamerPower", "12 new ads · olx.pl", "5 new deals · pepper.pl".
  For lists that change all at once (Game Pass, a studio's add-ons), sites that
  publish a whole day at noon and the first check after XFeeder was off. Each entry is recorded as sent; a
  message that Discord refuses becomes the usual posts at the same check.
- **The log says when all entries of a feed lost something**: "none of its 30 entries has a date
  now, and most of the last ones had. The site may have changed its format". Once, when it happens.
  Two changelogs were read wrongly for some days in December (see "Fixed"), and nothing said so.
- **What changed in each build of CS2, Dota 2 and Deadlock, in words**: comments on commits as a
  source (`https://api.github.com/repos/OWNER/REPO/comments`). SteamDB's trackers of the files of
  Valve's games post one for every new build, written by an AI from the whole difference: values of
  heroes and items, new features, strings, maps. Its first sentence is the title. GitHub lists
  comments the oldest first, so XFeeder asks how many there are, then for the last page. Also a
  repository's events (`…/events`) without pushes and stars. **Not tried on GitHub's API itself**:
  it cannot be reached where this was written; made after its documentation and after the
  prompts in `SteamTracking/GameTracking`, which say what a comment looks like.
- **New games of a studio, new add-ons of a game, the big announcements** from Steam's store
  (`src/steam_new.rs`), which has no feed for any of them. The page of a developer, a publisher or a
  series is a source now (`https://store.steampowered.com/developer/FromSoftware`), so are a game's
  page and three lists of the store's search with `#new` at the end: what players put on their
  wishlist now (The Witcher 4, BioShock and Persona 6 on 24.12.2026), what they want most, and which new
  games sell best. One post when the page appears, one when the game gets a day or another one, one
  when it is out, with day, price, studio and the rating for the Steam Deck. Of the new games that
  sell best, a list of twenty, the lower half counts only for three days after a release: older ones
  come in there because another one left (10 of 12 posts of the live run on 25 December). Lists can
  be narrowed to a tag or to what is verified on the Deck. Steam's own query answers without a key, 1–10 KB a
  check; its filters and orders were found in the store's scripts and definitions that SteamDB
  collects. Tried on Steam: six studios, two games, three lists.
- **The week's most played games on Steam** as a source, the store's page
  `https://store.steampowered.com/charts/mostplayed`: one post a week with the first ten, how many
  played at once and where each was the week before. 7 KB a check.
- **Names and commands in a sentence are code in a post, too**: `cargo update`, `--locked`, `Vec<T>`.
  An article's `<code>` (and `<kbd>`, `<samp>`, `<tt>`) was a word like any other, and `mod_storage`
  had to be escaped. Only where Discord shows no backticks: not next to a letter (`Vec`s), at most 80
  characters, and an address in it stays one that can be clicked. 1,089 of 13,307 posts of the saved
  feeds have 8,273 of them. `TidyPosts: false` = as before.
- **Issues and releases of GitHub's API look as on GitHub** (`src/markdown.rs`): headings, nested
  lists, check boxes, tables, quotes, code, links and pictures, `#123` and `:tada:`. They came as they
  were written, with `\[text\](address)`. The picture of a post is one from the text, the author's
  face only without one. `TidyPosts: false` = as before.
- **What Steam shows its players, the week's best sellers, versions of Valve's games** (three new
  sources without a key or an account, `src/steam_lists.rs`, found in SteamDB's lists of Steam's
  API). The messages of the window that Steam's client opens at its start, with their pictures in the
  reader's language; the ten best sellers of the week in a country or the world, from the page of
  the store's chart, one post a week with prices, discounts and movements; and the version that the
  servers of Deadlock, Dota 2, TF2, CS2 or L4D2 ask for, which goes up when an update is out, also
  for a game whose builds Steam hides. Tried on Steam and on Discord on 23.12.2026.
- **The deals on the front page of Steam's store** (`IStoreMarketingService/GetItemsToFeature` with
  `#sales`): the daily deals and the best-selling discounts that Valve shows there, as the same
  entries as other sales, each game once. Tried on Steam: ten discounts. The daily deals were empty
  during the winter sale, so their list is read only as Steam's own definitions describe it.
- **Hidden Steam games without an account** (`Settings.SteamPics.Tokens`, `xfeeder steam-tokens`,
  `src/steam_tokens.rs`). Steam shows builds and branches of some games (Deadlock, Risk of Rain 2)
  only to owners, so SteamCMD had to be signed in with an account on the server. An owner's Steam
  client asks with the game's access token, a number that is the same for all owners, and SteamDB
  asks with it, too. The new command prints it from the client's files (`appinfo.vdf`, and the 256
  files the client uses since December 2026), and with it XFeeder asks anonymously. Of 3,422 apps
  that changed within some hours, Steam hid 1,989. The log now names the hidden games of the
  config, and says when Steam no longer takes a token. Tried on Steam with wrong tokens only: they
  do no harm.
- **What changed in a Steam game, in words** (`Settings.SteamPics.Details`, off by default). A
  changelist named Steam's keys ("Changed: review_percentage"). Now it can say what SteamDB's
  History page does: "Reviews: 86% → 85%", "Systems: Windows → Windows, macOS", "Rating: Very
  Positive → Mostly Positive", names, release state and date, Steam Deck, languages, genres,
  features, DLC, depots, developers and which pictures. It stands in the post of the build that
  came with it, or with `Changelists` in one of its own. Looked through with the changes of 296
  games in 40 minutes: of the 108 where Steam showed something, 41 were builds, 43 new pictures and
  16 a new share of good reviews.
- **Every free weekend and giveaway on Steam** (`steampics://free`, `src/steam_free.rs`). A free
  weekend was found only for games in a list (`IStoreBrowseService`), giveaways by the store's list.
  To Steam both are packages with a start and an end, which SteamDB reads, too, and which change
  when their time comes. XFeeder now asks Steam which packages changed and gets the game's name,
  picture and usual price from the store. The entries are those of the store's own lists, so a
  channel with both posts an offer once; `?cc=pl` leaves out what that country does not get. In the
  packages of September to December 2026 there were about 25 giveaways and 35 free weekends. Tried
  on Steam with the four giveaways of 23.12.2026: same games, ends and prices as in the store.
- **Steam builds without SteamCMD** (`Settings.SteamPics.Direct`). `steampics://` sources needed
  SteamCMD, a 300 MB program of which one run for ten games takes about 9 s, and in Docker the
  `full` image. Now XFeeder asks Steam itself, over the connection live mode has, as SteamDB
  does. Tried on Steam with 60 games: the first check of all of them took 1.9 s, sign-in included,
  the next question 0.7 s; 400 games took 2.3 s. In live mode the same connection reads the info
  of a game that changed and its channel is checked at once: 15 builds that came on 23 December,
  while 400 busy games were followed, were posted 7 to 17 s after Steam had set them live. What did
  not change is not asked for. SteamCMD stays in use where it is
  installed until `Direct` is `true`; when it fails, Steam is asked directly. Both give the same
  names and values, so switching posts nothing. `false` = only SteamCMD, as before.
- **Steam's live mode is in every build** (`Settings.SteamPics.Live`, still off by default). It asks
  Steam every ~10 s which games changed and needed a build of its own, with a library for all of
  Steam's network. XFeeder now has a connection of its own to Steam (`src/steam_net.rs`: a WebSocket
  through the usual HTTP client, so also through the `Proxy`, and the few of Steam's messages that
  it takes), made after SteamKit, which SteamDB uses. 95 of the 337 packages in `Cargo.lock` are
  gone with the library, among them the two with known defects, and no new one came. Tried on Steam:
  signed in after 0.7-1.1 s, each question answered after 0.2 s. `--features live-pics` still builds
  and changes nothing.
- **Videos play in the post** (`Settings.PostVideos`, on by default; `false` = the still, as before).
  Discord's gallery takes a video by its address, so an entry whose main thing is one has it where
  its still was: videos of Bluesky and Mastodon, a `<video>` in an entry without a picture of its
  own, enclosures of type `video/…` up to 250 MB. Tried on Discord: 31 of 36 videos from 27 feeds
  and 9 of 9 from Bluesky play, up to 249 MB; five sites do not let Discord have them, and there the
  still takes the video's place a few seconds after the post. An article with a picture keeps it.
- **Posts in forum channels** (`Settings.ForumPosts`, on by default; `false` = refused as before). A
  webhook of a forum or media channel opens a thread with every post and Discord takes none without
  a name (`220001`), so XFeeder could only write into a thread that was there already (`Thread`).
  Now such a post goes out again with the entry's title as the name, and that webhook's next ones
  at once: each entry is a post of its own in the forum, with the channel's `ForumTags`. Later
  edits find it in its thread. A digest is one post, too. Checked against Discord's documentation
  and a local stand-in for Discord, not on a real forum.
- `Telegram.ApiUrl`: another address of Telegram's Bot API, for a server of your own or a relay where
  `api.telegram.org` is blocked. Without it nothing changes.
- **systemd starts a worker that hangs again** (`Type=notify` and `WatchdogSec=5min`, now in
  `deploy/systemd/xfeeder.service.example`; a unit with `Type=simple` works as before). The worker
  says when it has started and then that it gets on. It stops saying so when no thread runs any more,
  when the scheduler stands still for ten minutes, or when channels are being checked and for half an
  hour nothing has happened: no request, no answer, no post. `systemctl status xfeeder` shows a line
  with the channels being checked and the feeds and posts since the start. Without a new dependency.
- **A feed that makes XFeeder itself stop no longer stops the others** (`Settings.SkipCrashingFeeds`,
  on by default; `false` = as before). An error in the program that a feed causes, a panic, ends it.
  Started again by systemd or Docker it read the same feed and ended again: one feed, and nothing
  was posted any more. The message did not say which one it was, either. Now the log names the feed,
  `cache.stopped.json` keeps its address, and the next start leaves it alone for 6 hours, then for
  12, then for a day, which its page in the dashboard shows and can end. Tried with a program built
  to stop at one title: 4 feeds, one of them bad, all entries of the others posted, none twice; with
  `false` the feeds after the bad one never got their turn. (Catching panics instead would add
  1.4 MB to the 13.7 MB of the program.)
- **`xfeeder health`** says in a line whether the worker of a `config.json` gets on (exit code 0 or
  1): for monitors and for Docker, whose images had no health check, since `slim` has no shell. Now
  they ask once a minute and `docker ps` shows the worker as `healthy` or not.
- **New versions from registries that have no feed** (`src/registries.rs`): Flathub, the AUR, Arch's
  own packages, npm, Firefox add-ons, the App Store, Open VSX, Modrinth and endoflife.date (some 400
  products from the Linux kernel to PostgreSQL), and the new models of a Hugging Face account. The
  address of the page is enough: `https://archlinux.org/packages/extra/x86_64/mesa/` posts
  "mesa 1:26.3.3-1" when it comes. One small request to the registry's own API (0.1-10 KB), under
  XFeeder's own name; several AUR packages or App Store apps share one. The line under the post says
  which registry it is, since Discord, say, is in four of them. What was only built again,
  pre-releases, a mod's loader and game version and quantized models have categories for `Filters`.
- **Updates of Steam Workshop items** (`src/workshop.rs`): the address of a mod's page is enough,
  `https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077`. Steam has no feed for them, so
  the page of change notes is read: "Harmony updated" with the author's notes, if there are any, and
  the game's name.
- **A post says which game or repository it is about** (`Settings.PostSubject`, on by default; `false`
  = as before, with a switch on the dashboard). "Store Update 2.11.0" or "2.10.1.1 hotfix" from
  `store.steampowered.com` could be any of two hundred games: Steam's feeds have only the game's
  number, even as their own title. The line under a Steam post now has the game's name
  (`🎮 ARC Raiders • 🕒 …`) in place of the site's, that of a commit or a release the repository next
  to its author (`👤 yhymid • 📦 yhymid/XFeeder · Beta`: a commit with the branch whose feed it came
  from), unless the title says it; also for GitLab, Codeberg and other forges and for PyPI, whose
  titles are only a version. A game's name is asked for once,
  right before the first post about it (3 KB), and found in `sent.json` after a restart. Also in
  digests, on Telegram, Slack and Mattermost, for `JsonWebhook` (`subject`), in templates
  (`{subject}`) and when a post is edited later.
- **A site's address is enough** (`Settings.FindFeeds`, on by default; `false` = as before). People
  put `https://example.com/` where the feed's address belongs, and unless the page named its feed
  in the `<head>`, the channel stayed silent with "No data from feed" in the log. Now:
  - a page that names no feed and shows no entries is searched: links that look like a feed's
    address or are called RSS, the blog a front page links to, the usual addresses (`/feed/` of
    WordPress, `/rss.xml`, …); at most 14 requests, each answer has to be a feed with entries.
    Where the page itself is refused (403) the usual addresses are still tried. Of the front
    pages of 252 sites 175 led to a feed, now 237; most of the rest refuse every request;
  - what was found is remembered with the feed's own `ETag`/`Last-Modified` (`cache.feeds.json`)
    and read without the page, which is asked again once a day or when the feed is gone, and is
    not needed on a day it fails. The second check of 100 front pages took 200 answers and
    53.9 MB, now 100 answers (72 of them 304) and 3.9 MB, and half the CPU. A YouTube `@name` page
    (2.5 MB) is asked once, not at every start: with `--once` from cron that was every run;
  - nothing suitable found: the log says so once a week, with the feeds the site does have
    (several lists of seclists.org), and the dashboard lists the page among the feeds with
    problems. A search that a stop cut short or that got no answer at all is made up for at the
    next check. Pages with their own parser, `HtmlLists` or `HtmlFallback` are never searched.
  `xfeeder preview` and the feed's page in the dashboard show which feed is read.
- **The page of a category, a tag or a forum's section leads to the section's feed** (part of
  `Settings.FindFeeds`; `false` = as before). WordPress and Discourse name the whole site's feed
  first and the section's after it, and the first was taken: `https://example.com/category/linux/`
  posted everything. Now the feed whose address is the page's wins. Of 60 such pages 18 led to the
  whole site instead of their own feed. A single post's page names a feed of its comments in the
  same way: known by WordPress's marks and by its title, and left out (106 articles: none taken).
  While a section's feed fails, the whole site's does not stand in for it. The page is asked again
  once a day; then its history goes on under the new address, and what the section's feed has from
  before the last known entry counts as seen.
- **The page of a package, a Steam game or a tag leads to its own feed** (`src/pages.rs`, part of
  `Settings.FindFeeds`). `https://pypi.org/project/ruff/` gave the new versions of all packages, the
  feed PyPI names on every page; a game's store page, crates.io, Stack Overflow, Kickstarter or a
  group of Pepper.pl gave nothing. Their feeds follow from the address, so the page is not asked for
  at all: one request instead of two or more. PyPI, crates.io, RubyGems, NuGet, Packagist, Steam
  (games and groups), GitHub releases, tags and commits, the same and the issues of GitLab on any
  site (gitlab.com, GNOME, KDE, Debian), Stack Exchange, dev.to tags, arXiv lists,
  the Pepper sites, Kickstarter, Filmweb, Royal Road, Webtoons, Letterboxd and MyAnimeList; Apple
  Podcasts and SoundCloud pages have the feed's address in their data. All were checked on
  23.12.2026. A page that led to another feed until now starts anew with its own: what the feed
  lists then counts as seen. The title of a version on PyPI has the package's name ("ruff 0.17.8",
  not "0.17.8"), that of a crate only name and version.
- **A channel can be paused**: `"Enabled": false`, or **Pause** on its page in the dashboard. Nothing is
  fetched or posted; "Check now" still checks it once. The history stays, so when it goes on it posts
  what its feeds still list and it has not posted yet. Until now a channel had to be taken out of the
  config for that. (A channel that had `"Enabled": false` all along, which nothing read, now stops.)
- **The config is checked for slips** that load without an error and then do nothing, in the log at
  the start and after a change, by `--check-config` and on the dashboard's overview (there also in
  Polish):
  - a channel that stands twice under one name, usually after copying it: JSON keeps the last, and
    the first one's feeds went silent;
  - `"webhook"`, `"TimeCheker"`, `Settings.TimeChecker`: a name nobody reads, with the one that was
    meant or the place where it belongs. Names that resemble nothing are left alone, they can be
    notes;
  - `"DropBrokenImages": "false"`: a text, which counts as on;
  - `${HOOK}` that is not in `.env`, `$HOOK`, and `${TOKEN}` inside a longer text;
  - a webhook without `https://` or without its token, a feed's address without `https://`;
  - an address of a site that has no feeds (X, Instagram, Facebook, Threads, TikTok, LinkedIn,
    Twitch, Spotify, Reddit since November 2026) or of a Discord channel. For X it names the
    `rsshub://` address. `xfeeder preview` and the dashboard's test of a feed say it too.

  A save in the dashboard stops only at warnings the config did not have before.
- **Public Telegram channels as a source**: `https://t.me/durov` in `RSS`, no account, no bot. The
  page Telegram shows to a browser is read (120 KB, about 4 ms): the newest 20 posts with their
  text, pictures (albums too), video thumbnails, link cards, files and polls. The first line that
  says something is the title; a post that is only an address gets the title of its link card. Text
  under a spoiler stays hidden, categories mark forwarded posts, replies, videos, files and polls for
  `Filters`, `?q=%23tag` reads only posts with a hashtag. A post that the page does not show ("Please
  open Telegram to view this post", 2 of 20 at Dota 2) says so and has the category `Telegram only`.
  New views and reactions alone do not make the page count as changed. Tried with 25 channels.
- **Discounts of the games you choose** (Steam, GOG): `#sales` at the end of an address that XFeeder
  reads for free games also gives discounts, `#sales=50` those from 50 %. One Steam game is its store
  page: `https://store.steampowered.com/app/1245620/ELDEN_RING/?cc=pl#sales`. One post per sale with
  the price of your country, the regular one and the end: "ELDEN RING −35%: 161,85 zł". Where Steam
  hides the percent in the EU because the game was as cheap in the last 30 days, the post says so.
  Category `Sale`; without `#sales` nothing changes.
- **The feeds of a channel are read four at a time** (`Settings.MaxConcurrentFeeds`, 1–16; `1` = one
  after another, as before). New entries still go out one feed at a time and in the order of the
  config, while the next feeds are read; only a feed that takes longer than 3 s is overtaken. Feeds
  of one site take turns, so nothing changes for the site, and a channel starts one browser at a
  time. Checking 666 sources in 20 channels, two channels at a time, one first round each:

  | | one by one | four at a time |
  |---|---|---|
  | all channels | 160 s | 81 s |
  | 69 feeds of 64 sites | 82 s | 20 s |
  | 73 feeds of 70 sites | 39 s | 14 s |
  | 70 feeds of 65 sites | 28 s | 10 s |
  | 203 feeds of one site | 37 s | 33 s |

  A server that does not answer held up all feeds behind it: their posts went out after 47 s, now
  after 3 s. With 524 local feeds the memory at the peak grew by 6 MB (79 → 85, 58 → 65 after a
  restart), at rest and in CPU time nothing changed.
- **An entry in two feeds of a channel is posted once** (`Settings.OncePerChannel`, on by default;
  `false` = once per feed, as before). A site's feed and its section's, Pepper's "hot" and one of its
  groups, Hacker News and hnrss, a planet and the blogs it collects: the history is kept per feed, so
  each posted its copy. Also the commits of two branches, once one is merged into the other. Now the
  second copy counts as sent when address and title are the same, also after a restart, a crash or
  a new name for the channel.
  Among 12,949 entries of 532 saved feeds 293 were in two of them, all with the same title.
  A digest (`QuietHours.Digest`) lists such an entry once, too, and what it listed is remembered:
  a third feed that brings the entry later has nothing new.
- **A free game that a store and GamerPower list is posted once** (part of `Settings.OncePerChannel`).
  The two have other addresses and titles: "Vampire Party" from Steam came again 45 minutes later as
  "Vampire Party (Steam) Giveaway". Now the store (Epic, Steam, GOG) and the game's name tell, for 30
  days; the first of the two is posted. An add-on may be named with or without its game ("The Holiday
  Express", "Train Simulator Classic: The Holiday Express"). Keys that a site hands out are another
  offer, and other stores' giveaways come as before. GamerPower's add-ons have the category `DLC`,
  too, like those of the stores.
- **A site that changes its addresses no longer gets its feed posted again** (`Settings.MovedEntries`,
  on by default; `false` = as before). An entry is known by its link, so https, a new domain, other
  permalinks or one corrected slug made old entries look new (Mesa's 494 releases on 25.11.2026).
  The new list is now compared with the last one: an entry at an unknown address is the one that is
  gone when title, date and text are the same, or when only `http`/`https`, `www.`, a last slash,
  encoding or tracking differ, or when guid, title and date are the same (this also in a list of one
  or two entries). Its new address joins the history, the log says how many there were.
  With every site of a 461-feed corpus moved to another domain, 9,279 of 9,685 entries are known
  again (most of the rest never went by their link); with the same feeds rolling through shorter
  windows, none of 319,769 new entries was taken for an old one. On 23.12.2026 it caught
  naukawpolsce.pl, which answers now and then as scienceinpoland.pl. 0.1 ms per feed whose list
  changed. `RepostGuard` stays for what this does not recognise.
- **A feed that gets longer no longer posts its old entries** (`Settings.SkipOldEntries`, on by
  default; `false` = as before). When a site raised its feed from 10 to 100 entries, or imported an
  archive, everything behind the old end was posted, five entries a check. Three or more entries
  older than all the feed had before, in a list that got longer by as many, now count as seen; one
  or two with an old date are still posted. Not for YouTube playlists that somebody puts together
  and the stores' free games. In 489 feeds compared after 12 hours it had nothing to do.
- **An old version of a feed posts nothing** (`Settings.SkipOldEntries`, too). On 25.12.2026
  thisiscolossal.com answered with its feed of February, `Last-Modified: 16 Feb 2026`, from a cache
  in front of the site, and ten articles of that month went out as news. In a feed with its newest
  entries first, a list of nothing but older ones than before now counts as seen, and so does an
  entry older than a week that comes in at the end because a newer one was deleted. Lists with
  another order (Hacker News, sites that show old articles again) and running offers are left alone.
  Tried with the two real versions: 10 posts before, none now, and the next new article is posted.
  Of 253 feeds compared after two and a half days it touches this one and no other.
- **Sites that refuse a browser's name are asked as XFeeder** (`Settings.HonestUserAgent`, on by
  default, `false` = as before). XFeeder asks as `Chrome/120`; some sites see that it is none, or
  find the version too old, and let feed readers in all the same. After HTTP 403, 405, 406, 418
  or 520 the request goes out once more as `XFeeder/3.1.0 (+https://github.com/yhymid/XFeeder)`;
  a site that answers gets that name from then on, one that refuses both is asked twice again
  after a day. Of 290 sites on 23.12.2026 eleven answered only the own name (Bleeping Computer,
  Schneier on Security, OMG! Ubuntu, SpaceNews, Rest of World, Humble Bundle's blog and the other
  blogs on WordPress.com, Daniel Lemire, Programista, Konsolowe.info, the osu! changelog) and one
  only the browser's (amd.com). One request more at a site's first check, none later. Also for
  pictures, article pages and page lists; a `User-Agent` in `RequestHeaders` is kept. The
  dashboard has a switch.
- **Post texts without what only leads around the article** (`Settings.TidyPosts`, on by default,
  `false` = as before, with a switch on the dashboard):
  - last lines like "The post X first appeared on Y" and its translations ("Artykuł X pochodzi z
    serwisu Y."), "[Read full story](…)", "[Comments](…)", and first lines with the post's own
    address. They are known by where their links lead, not by their words; a line that says more,
    leads elsewhere or is the only one stays. On Telegram a last line that only names the post;
  - first lines that are only the post's date and time ("December 22, 2026", "04:25 PM"), which
    Discord shows by itself, how long the article takes to read ("3 min read" on nasa.gov) or its
    author ("By Jane Doe · 5 min read"), when the post has the same one below. A text that says
    nothing else is left out: naukawpolsce.pl's "3 minuty", the word "Comments" under a question
    of Hacker News' own feed;
  - the title once more, as the first line or the first sentence ("Mesa 26.3.3 is released. This is a
    bug fix release."): 535 posts of 15 of 526 feeds. One with a link in it gives the heading that
    link, and a sentence that goes on after the title stays;
  - links with nothing to read. A picture that leads to its large version printed that address
    into the post (3,920 such links in 39 of 529 feeds), a share button its own;
  - a heading's `¶`, footnote numbers ("Python1", and "a factor of 1000" with its footnote 2 read
    "10002") and "Your browser does not support the video tag";
  - captions of pictures that do not stand there in a post ("Booster 23 during its catch. (Credit:
    …)", 2,230 of them in 57 of the feeds), and the lines of a wiki that only name one ("Gerald
    Ford", with a link to `File:Gerald_Ford.jpg`). One under a quote or a table, one that sells
    something and the captions of a post that has little else stay;
  - menus, buttons and drawings: the table of contents before every article of android.com.pl, the
    navigation of NASA's blogs, "Wrap text", "Copy to clipboard" (fly.io), "Pokaż wideo", the
    letters of a diagram one by one. A button in a sentence and one with a link stay;
  - a last line of tags ("Tags: [music](…) · [TV](…)"), a button's "×" in a list, and
    `<figure><img src="…` as text, where a feed escaped it twice (Cursor's changelog);
  - what a site says in all its posts: "Welcome to Import AI, a newsletter about AI research. …",
    "Ten tekst pojawił się na Gry-Wideo.pl i został napisany przez …", a line of links to its
    accounts. It is a first or last sentence, or line of links, that three entries of the feed have
    and a third of all; no list of words. Headings, items of a list, short greetings and what is
    said about advertising stay, and an entry that says nothing else keeps it (172 texts of 28
    feeds; 0.08 ms per feed).

  And texts that say the same more shortly: an embedded YouTube or Vimeo player is a line with a
  link to the video; "[…]" and "[...] [Read on »](…)" at the end of a shortened text are "…"; links
  through Steam's "you are leaving" page (2,052 in the Steam feeds) lead straight to the site, as
  "https://drops.thefunpimps.com/" instead of `…/linkfilter/?u=https%3A%2F%2F…`; an address longer
  than 80 characters inside a line shows its site and its last part
  ("instant-gaming.com/…/21801-kup-castlevania…"), the link stays whole. A post that is only a
  picture says what its author wrote there for the mouse: xkcd's second joke.

  The four lines that hnrss.org has for every post ("Article URL: …", "Comments URL: …",
  "Points: 205", "# Comments: 125") are one, `▲ 205 · [💬 125](…)`, before the text. With
  `FullText` they no longer count as text of the post's own, so the article comes after them, and
  the way to the comments stays above it (as for Hacker News' and Lobsters' own feeds, whose text
  is a link "Comments"). Slack and Mattermost get their short text with the same rules as Telegram.

  Lists and tables that made a post two screens high: six or more items in a row of at most 40
  characters share a line ("Deadpool · Venom · Morbius"; sentences keep theirs), and a table of up
  to eight short columns has a line per row. Those with more than four were a list with every cell
  on a line of its own: Intel's driver table 70 lines, now 15. 84 of 11,970 saved posts changed and
  take a fifth less room on a phone, the longest 36 rows instead of 66.

  Commit messages and mails (seclists.org) have a line break every 72 characters, which took two
  rows each on a phone, a full one and a bit of the next: their paragraphs are one line again. Lines
  that the author ended earlier stay, as do lists, quotes and code (`src/wrapped.rs`).

  And ends: a shortened text no longer stops at a line that only announces what was cut off ("This
  update includes:", "LESS BORDERS, MORE LANDS", an interviewer's question, a lone "02"; bold
  headings went before), as 143 of 3,616 shortened texts did, and a feed that is cut inside a tag
  no longer ends in "…</str..." (mydealz).

  Lists that a forum left in brackets (`[LIST][*]One[*]Two`, `[list=1]`, Slickdeals) are lists. The shop's
  address after a deal's link is only its name, "[Amazon](…) [amazon.com]" instead of a second
  link "slickdeals.net/…".

  A link whose text is an address: when it leads elsewhere, the real address was shown instead,
  against "[https://bank.example](https://evil.example)". It still is the link, but what the text
  said stands before it: "sport.woot.com/offers/1-o… ([slickdeals.net/…](…))", the shop of a deal
  behind the forum's own counter. Names with dots in them ("llama.cpp", "1.6.beta",
  `anthropic.messages.create`) were taken for sites and replaced by the address; they are the text
  of their link again. And a text with `https://` in it, such as a long address that the page cut,
  goes without it: Discord makes no link of it and showed the brackets.

  The space that an editor put inside a link's end (`<a>głosować </a>tradycyjnie`) parts it from
  the next word again (57 posts read "[głosować](…)tradycyjnie"). A large first letter in a
  paragraph of its own joins its word (every text of nfsec.pl began "W⏎ykryto poważną lukę"), and
  a line of three stars or dashes between two parts is no text (five or more were none before).
  An apostrophe that a feed escaped twice is one again ("Killzone&apos;a" on gry-online.pl).

  Of 13,309 entries in 529 saved feeds 2,918 texts of 144 sites changed, and no identity.
- Larger pictures from more sites, asked for before a post goes out as for the others: Pepper,
  hotukdeals and mydealz 150 -> 1024 px, WP.pl's dobreprogramy and benchmark.pl 308 -> 1280,
  ITHardware 195 -> 925, Wikimedia 120 -> 960, Slickdeals 300 -> 600, Google 528 -> 1440, and
  thumbnails `name-150x150.jpg` in any `/uploads/` or `/images/`. Checked in a real Discord post.
  Pictures that sites made with Next.js send through themselves (`/_next/image?url=…`, Humble
  Bundle) are taken from where they are.
- Steam's pictures of games are twice as large (920×430 instead of 460×215) in posts of builds,
  sales, free games and new games: 73 of 90 popular games have one, and 460 pixels are few on a
  phone. The others keep theirs.
- A post without a picture shows the still of the YouTube video in it (41 of those entries).
- Dashboard: the channel form has fields for what needed JSON before, `Silent`, `OgImage` and
  `FullText` (on, off or as in `ChannelDefaults`) and the quiet hours with what happens in them;
  a value the fields cannot show stays in "Other settings" as it is. Settings has switches for
  `DropBrokenImages`, `QuickRecovery` and `RetryUnconfirmed`. In English and Polish.
- Silent posts, off by default: channel `Silent: true` posts without a notification (no push, no
  sound) on Discord and Telegram, `QuietHours.Silent: true` does so only in the quiet hours, and
  the channel is then checked as usual instead of waiting for their end. Also in
  `ChannelDefaults`; the history key does not change.
- No broken pictures in posts (`Settings.DropBrokenImages`, on by default, `false` = as before).
  Discord loads the pictures of a post itself and some sites refuse it. XFeeder now asks a few
  seconds later which pictures it has and takes the missing ones out of the post (one request, an
  edit only when there is something to take out). Of 624 pictures from 293 feeds Discord could
  not load 4 on 22.12.2026: all of blender.org's and a TIFF; amd.com's and, for a while, those of
  gry-wideo.pl came on top in live posts. SVG, ICO, TIFF, BMP, HEIC, JPEG 2000 and PSD files, which
  Discord never shows, are no longer taken for an entry's picture; the next one is.
- `docs/rust-notes`: thirteen notes (English and Polish) on what others learned about services written
  in Rust, from the Rust forums, blogs and release notes, and what was measured here: memory, CPU,
  async, delivery, running as a service, HTTP and TLS, dates, the text of an article, hostile
  input, dependencies, testing, new Rust versions and what feeds do in 2026.
- CI checks the dependencies for known vulnerabilities and yanked versions (cargo-deny, RustSec
  database; `deny.toml`) when they change and every Monday. `cargo update` leaves out versions
  younger than a week (`.cargo/config.toml`, Cargo 1.100).
- More ways to write a date are read (`src/dates.rs`), in feeds, JSON and `Settings.HtmlLists`: a
  one-digit hour (`6 Dec 2026 9:05:00 GMT`), no zone, `2:30 pm`, `Sept`, the year last
  (`Wed Dec 16 14:30:00 +0000 2026`), `GMT+1` and 20 more zone names, `16.12.2026 14:30`,
  `16-Dec-2026`, `20261216T143000Z`, Unix times as text or in micro- and nanoseconds, and months
  by name in Polish, German, French, Spanish, Italian and Portuguese (`środa, 16 grudnia 2026 r.
  o godz. 14:30`). Such entries had no date, or in a page list the time of the check. Nothing is
  guessed: `05/06/2026` stays undated, `12/16/2026` is read. On 314 saved feeds and pages (6,415
  entries) the formats read before give the same dates, identities and posts, but for the
  "no date" values below.
- Message templates (channel `Template`, also in `ChannelDefaults`; `src/template.rs`): the text
  of a channel's feed posts in its own words, for Discord (`Discord`) and Telegram (`Telegram`),
  with `{title}`, `{text}`, `{link}`, `{author}`, `{site}`, `{date}`, `{categories}` and `{offer}`,
  each escaped for its destination. A line whose placeholders are all empty is left out. The
  image, buttons and Steam/SteamDB line stay; YouTube, Discord-message and Steam PICS posts keep
  their layouts; an empty result or a Telegram text over 4096 falls back to the usual layout.
  `xfeeder rerender` applies the current template. Without `Template` nothing changes. Not
  checked on a real Discord or Telegram chat (payloads checked in tests).
- Quiet hours digest (`QuietHours.Digest`, off by default): the first check after the quiet
  window gathers the new entries of all the channel's feeds and sends Discord and Telegram one
  message listing them (title linked to the entry, author or site; oldest first, at most 50; a
  long list in several messages of at most 3800 / 4096 units) instead of a post for each. Every
  confirmed digest message records its entries in their feeds' history in one write before the
  next message; whatever it did not take (a single entry, Slack, Mattermost and JSON webhooks, a
  message that was refused, entries past 50) then goes the usual way. While Discord or Telegram
  is down or asks to wait, the digest stays due for up to five more checks instead of becoming a
  row of single posts in the morning. Tested end to end against a
  local feed and webhook: 3 new entries in 2 feeds became 1 post, the next checks posted
  nothing, and 1 new entry after a quiet night got its usual post.
- YouTube page addresses as feeds (`src/youtube.rs`): `/channel/UC…` is its feed, its tabs
  `/videos`, `/shorts` and `/streams` the playlist feeds `UULF…` (videos without Shorts),
  `UUSH…` and `UULV…`, and `/playlist?list=…` the playlist's feed, without fetching the page.
  An `@name`, `/c/…` or `/user/…` page is fetched once: its feed link lies far past the
  `<head>` that feed discovery reads, so such pages gave no entries before. The feed's address
  keys the history, as for any discovered feed. Live 19.12.2026 (`xfeeder preview --bench 3`):

  ```
  address                                   entries  Shorts  first check            later checks
  /@YouTube                                      15      12  2 requests, 2527 KB    1 request, 31-42 ms
  /@YouTube/videos                               15       0  2 requests            1 request
  /channel/UC…/shorts                            15      15  1 request, 16 KB       1 request
  /playlist?list=UULF…                           15       0  1 request             1 request
  ```
- YouTube Shorts get the category `Shorts` (the channel feed links them as `/shorts/<id>`), so
  `"Filters": { "Exclude": ["/^Shorts$/"], "Fields": ["categories"] }` leaves them out. Live
  19.12.2026, YouTube's own channel feed: 12 of 15 entries are Shorts.
- NC game boards as a source (`src/plaync.rs`), for AION 2, whose site is a JavaScript app: the
  boards' own list API (`api-global-community.plaync.com/<service>/board/<board>/article/search/moreArticle`).
  Announcements (`notice_en`) and patch notes (`update_en`), other languages by the board's
  suffix. The article link comes from the board's pattern (`{lang}-{country}` filled in as the
  announcement boards of that language write it); the summary gets its cut entity dropped,
  run-together sentences spaced and "…" when the list cut it. Live 19.12.2026: announcements
  18 entries, patch notes 12, one request each, parse under 1 ms.
- Telegram albums (`Telegram.MediaGroups`, off by default, needs `SendPhoto`): an entry with
  several pictures (the Discord gallery's: the other images of a Bluesky post, a Discord
  message's image attachments; at most 10) goes as one `sendMediaGroup`, the text being the
  caption of the first picture, when the text fits a caption (1024). When Telegram refuses a
  picture, the usual one-photo message is sent instead. Not checked against Telegram itself
  (needs a bot token and a chat); the payload follows the Bot API page of 19.12.2026.
- Dashboard: the Telegram defaults in Settings have switches for `LongPosts` and
  `MediaGroups`. A save writes them only once switched on, so other configs stay as they are.
- Long Telegram posts (`Telegram.LongPosts`, off by default): Telegram gets the post text
  Discord shows (`contentText`) converted to Telegram HTML (links, bold, inline code, fenced code
  as `<pre>`, quotes as `<blockquote>`, Discord's backslash escapes removed) instead of the
  short plain text, split between blocks into messages of at most 4096 units, about one a
  second. Only when that text is longer than the usual message shows (title and snippet, 50
  characters of slack): shorter posts stay one usual message with their photo. The first
  message previews the article link, not the first link in the text. The entry counts as sent
  with the first message; a later part that fails is logged, never sent again. Checked on four
  saved live articles (through `FullText`): 1-2 messages each, every message under 4096 with
  its tags closed. Live feeds, entries that become long posts:

  ```
  feed                        entries  with contentText  long posts  messages
  Bluesky (bsky.app)               30                26           0         0
  WordPress REST (wordpress.org)   10                10          10        15
  blog.rust-lang.org (Atom)        10                10          10        14
  Steam news (CS2)                 10                10           8         8
  Ars Technica (RSS)               15                15          15        15
  The Verge (Atom)                 10                10          10        11
  Phoronix (RSS)                   15                15           2         2
  ```
- Full text for entries with little text (`src/full_text.rs`, channel or `ChannelDefaults`
  `FullText: true`, off by default): an entry with under 200 characters of text gets its
  article page's text as the post body (`contentText`) and short text: the page's `<article>`
  (or `main`, or the usual article-body classes), else the block with the most paragraph text;
  headings, paragraphs, lists, quotes and code with their links, page chrome (nav, aside,
  footer, scripts) left out. Public addresses only, the first 1 MB, 10 s, remembered for an
  hour (at most 300 pages); never fetched in a dry run. Checked on five saved live pages
  (WordPress news, Lost Ark, War Thunder changelog, League of Legends patch notes, Artificial
  Analysis): each gave the article text.
- WordPress sites through the REST API (`src/wordpress.rs`): `/wp-json/wp/v2/posts` (or
  `?rest_route=/wp/v2/posts`), best with `_embed`: title without entities, excerpt, article
  text, featured image, author and categories. Before, the generic JSON parser posted such an
  answer with `[object Object]` as the title and no text; the link stays the entry's identity,
  as it was, so a feed that already used the URL posts nothing again. Live on 19.12.2026
  (wordpress.org news): 3 entries with author and image.
- OPML on the dashboard's Channels page (`src/opml.rs`): **Export OPML**
  (`GET /channels/opml`, every channel's feeds, a folder per channel, as written in
  `config.json`) and **Add feeds** (`POST /channels/import-opml`: pasted OPML text, nested
  folders too, up to 2 MB, added to one channel). Feeds the channel has and addresses that are
  not http(s), `rsshub://` or `steampics://` are skipped; the channel goes through the same
  save as the channel form, so a list channel's history key is pinned and nothing old is
  posted. Polish texts included.
- Quiet hours (`src/quiet.rs`, channel or `ChannelDefaults` `QuietHours`:
  `{ "From": "23:00", "To": "07:00" }`, optional `"UtcOffset": "+01:00"`; off unless set): the
  queue does not check the channel in that window (local time, or the offset), so nothing is
  posted; the first check after it sends what came in. "Check now" in the dashboard and
  `--once` check anyway. Checked with a dry run: of two channels on one local feed, only the one
  without quiet hours was fetched. Digest mode (one summary for the window) is not done yet.
- Ubisoft game news (`src/ubisoft_news.rs`): `https://www.ubisoft.com/<locale>/game/…/news-updates`
  from the server-rendered `window.__PRELOADED_STATE__` (`Updates.highlight` and
  `Updates.feed.items`), dates in JavaScript's `Date` text. Live on 19.12.2026: Rainbow Six
  Siege 7 entries, The Division 2 7 entries.
- EA game news (`src/ea_news.rs`): `https://www.ea.com/games/<franchise>/<game>/news` (also
  `?type=game-updates`, `patch-notes`, …) from the page's `__NEXT_DATA__` (`initialNewsData`:
  the featured article and the newest 13). Links are the page plus the slug (checked: 200, a
  wrong slug 404); type as category, developer as author. Live on 19.12.2026: Apex Legends
  game updates 14 entries, EA SPORTS FC 27 news 14 entries.
- Fall Guys news (`src/epic_news.rs`): `https://www.fallguys.com/news?lang=en-US` holds its 20
  newest posts in `__NEXT_DATA__` (`newsList`: title, path, date and time, card image, author).
  Live on 19.12.2026: 20 entries, all with an image. Also found: Rocket League's `news.data`
  answers HTTP 403 to clients that are not a browser, so it needs Scrapling (documented).
- Legends of Runeterra news (`src/runeterra.rs`): the article list the news page loads,
  `https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10` (the page is a
  JavaScript app with no data in its HTML; the request was found by loading the page in headless
  Chrome). Links go to `/<locale><url>/`, or to the external post an article only points to;
  categories are the category and tags, YouTube videos also `Video`. Live on 19.12.2026:
  10 entries, parser `parseRuneterra`.
- Bluesky as a source (`src/bluesky.rs`): the public API's `getAuthorFeed`, `getFeed` and
  `getListFeed` (`https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=…&filter=posts_no_replies`),
  no sign-in. A post's first line is its title; links (facets) are written out, the first image
  (else the video's or the link card's picture) is the image, the other images of the post (up
  to four in all, `images`) join it in one Discord gallery, and a link card or quoted post goes
  under the text. A repost is its own entry (`bluesky:<repost uri>`, the time of the repost, the
  reposter in the author line). Categories `Repost`, `Reply`, `Quote`, `Pinned`, `Video` and
  `Sensitive` (a moderation label: no image) for `Filters`. Accounts labelled
  `!no-unauthenticated` are skipped and left out of quotes. Checked against the live answer of
  18.12.2026 (`xfeeder preview` on a local copy: 3 entries, parser `parseBluesky`).
- Slack, Mattermost and JSON webhooks as channel destinations (`src/hooks.rs`): channel
  `Slack` and `Mattermost` (a webhook URL or `{ "Webhook", "Username", "IconUrl" }`) post one
  attachment per entry; `JsonWebhook` POSTs the entry as plain JSON (`title`, `link`, `date`,
  `author`, `summary`, `image`, `categories`, `feed`, `channel`). Each target has its own
  history bucket (`::slack`, `::mattermost`, `::json`), so adding one to a channel marks the
  existing entries as seen; the channel's cache key does not change. Feed text cannot ping
  anyone: a zero-width space goes after an `@` that starts a word and inside Slack's
  `<!channel>`/`<@U…>` (Mattermost notifies for `@all` in attachment text); Slack text is
  entity-escaped. A webhook that is gone (403/404/410, `no_service`, `channel_is_archived`, …)
  is skipped for the rest of the run; 429 waits for `Retry-After` (at most 30 s, twice). Logs
  hide the secret part of Slack, Mattermost (`/hooks/<id>`), n8n and Home Assistant
  (`/webhook/…`) addresses; the dashboard shows the host only.
- `rsshub://<route>` feed URLs (`src/rsshub.rs`), fetched from `Settings.RssHub` (your RSSHub
  instance, an http(s) address without a query): only the download and the parsers see
  `<RssHub>/<route>`; history, snapshot, dashboard and logs keep the `rsshub://` address, so a
  new instance posts nothing again. No default instance (rsshub.app answered the cloud browser
  with a Cloudflare challenge on 18.12.2026); without one the feed fails with that reason,
  said once. Accepted in `config.json`, the channel form, the feed page and `xfeeder preview`.

- `Settings.ImageProxy` (off unless set): a post's image goes through a relay, for sites whose
  images Discord or Telegram cannot load. A prefix with `{url}` gets the image address
  percent-encoded there (images.weserv.nl), one without has it appended as it is
  (rsstt-img-relay); `Settings.ImageProxyHosts` limits it to some hosts and their subdomains;
  a channel can set its own `ImageProxy` (`false` = none) and hosts (`src/image_proxy.rs`).
  Applied after the image check, so XFeeder never asks the relay itself; an image already
  through the relay, or not http(s), is left alone.

- Channel `OgImage` (off by default, also in `ChannelDefaults`): an entry without an image gets
  the one its article page names for link previews (`og:image:secure_url`, `og:image`,
  `og:image:url`, `twitter:image`), read from the page's `<head>` only and resolved against the
  link (`src/og_image.rs`). The link comes from feed content, so the request is limited to public
  addresses (a test checks that a local address is never connected to); it asks for the first
  256 KB, waits 8 s at most, and the answer is remembered for 6 hours per link (5,000 links),
  so one article sent to several channels is fetched once. Not in a dry run.

- `Settings.DisableAfterFailures` (off unless set): after that many failed checks in a row a
  feed is disabled and no longer fetched (the existing pause from the 3rd failure, doubling to
  6 h, keeps running until then); the log says so once. The dashboard shows each failing feed's
  state (retried at the next check, paused until a time, disabled) and the feed page has
  **Fetch again**, a request the worker applies on its next tick (`requests::Request::Enable`):
  it clears the pause and the disabled mark. Without the setting a disabled mark is ignored and
  the next success clears it. Nothing is removed from `config.json`.
- Steam free weekends of chosen games: an `IStoreBrowseService/GetItems` URL with the appids to
  watch (example in the configuration docs) gives one post per free weekend, read from the
  item's `free_weekend` (`start_time`, `end_time`, `text`; field names from Steam's own protobuf
  definitions, since no free weekend was live to check): `Upcoming` with `Free weekend` before
  it starts, else `Free weekend`, "🎁 Free weekend · until …", an `Open` button and no price
  struck through, since the game stays paid. Identified by the app and the start, so the next
  free weekend of the same game is posted again. Not `Free now`: giveaway channels filtered on
  it do not get them. Discovery of free weekends store-wide is not included.
- A feed that answers only through permanent redirects (301/308) is reported once in the log
  with its new address ("… has moved permanently to …: put the new address in config.json"),
  since every check pays a request per hop and old addresses tend to stop working (seen with
  WordPress `/rss` → `/feed/`, Mesa dropping `www.`). A chain with a temporary redirect is not
  reported.
- Xbox Game Pass lists (`catalog.gamepass.com/sigls/v2?id=…`): Recently added, Coming to Game
  Pass, Leaving soon and EA Play Games. A list has only product ids; names and pictures come
  from Microsoft's catalog (20 per request, kept in `gamepass.json`, so each product is looked
  up once). One entry per product with its store link, the list and `Game Pass` as categories
  and `Add-on` for DLC; dated when first seen; identified by list and product.
- Pages without a feed as lists of cards (`Settings.HtmlLists`): for URLs that start with a
  configured prefix, CSS selectors pick the cards (`itemSelector`) and in each one the title,
  link (or the card's own `href`), date (`datetime` or the text), picture and, optionally, the
  post text. The link is the entry's identity. Only HTML answers to plain downloads; selectors
  that find nothing leave the page to the other parsers. Off unless configured.
- Sitemaps as feeds (`parseSitemap`): a `<urlset>` sitemap gives one entry per page (link
  `loc`, date `lastmod`, title from a Google News `news:title` or the page's name, image from
  `image:loc`), the newest 50 by date. For sites without a feed, e.g. xAI's news
  (`x.ai/sitemap.xml` with a filter on `link`). Tried after every other parser, so feeds are
  read as before.
- Overwatch patch notes as a source (`src/overwatch.rs`):
  `overwatch.blizzard.com/<lang>/news/patch-notes/…`. One entry per patch block (day, `<h3>`
  title, notes, "Top of post" anchor), id `overwatch:<day>:<title>` since two patches of one day
  share the anchor.
- OpenAI's help-center release notes as a source (`src/helpcenter.rs`): ChatGPT and model release
  notes on `help.openai.com/<lang>/articles/<id>-…release-notes`. One entry per `<h2>` note under
  a day's `<h1>`, dated by the day, id `help.openai.com:<article>:<day>:<title>`; the newest 30.
- Markdown changelogs as a source (`src/md_changelog.rs`): the OpenAI API
  (`developers.openai.com/api/docs/changelog.md`), the Gemini API
  (`aistudio.google.com/docs/changelog.md`) and the xAI API
  (`docs.x.ai/developers/release-notes.md`, now redirected to docs.grok.com). Headings are split
  outside code fences; one entry per item with an id made from its date and first words / section
  id and title / title.
- Fortnite and Rocket League news as a source (`src/epic_news.rs`): the news pages are React
  Router apps without RSS whose data twin (`www.fortnite.com/news.data?lang=en-US`, tag pages
  `/news/tag/<tag>.data`, `www.rocketleague.com/news.data?lang=en`) answers in the turbo-stream
  encoding (a flat array of values referenced by index). Only the news route is decoded (the
  answer is 80-200 KB, most of it translations and redirects). A post is the title, the article
  link, the day and the card image, with Fortnite's tags as categories; identified by the CMS id
  (`fortnite:<originId>`) or the slug (`rocketleague:<slug>`); sorted by date. Checked live on
  18.12.2026 (Fall Guys' site answers 404 for `.data`). In Polish with `?lang=pl`: the day is read
  in seven languages ("17 gru 2026", "17. Dez. 2026").
- Rockstar Newswire as a source (`src/rockstar.rs`): the GraphQL API behind
  `www.rockstargames.com/newswire` answers a GET with the query in the URL
  (`graph.rockstargames.com/?query={posts(…tagId:702){results{…}}}`), so one feed URL per game
  tag: 666 Grand Theft Auto VI, 702 GTA Online, 736 Red Dead Online, 591 Grand Theft Auto V,
  40 Red Dead Redemption. A post is its title, article link and tags; `created` ("12/10/26,
  3:00 PM") is read as UTC (the posts move from 2:00 PM to 3:00 PM when the US clocks go back,
  one New York hour in UTC), posts are sorted by date (a pinned post comes first) and identified
  by `rockstar:<id_hash>`. Checked live on 18.12.2026. GTA Online, GTA V and Red Dead
  Redemption 2 had no official source in the URL index before (Steam mirrors only).
  With `locale:"pl_pl"` or another of its twelve languages the titles are in that language, the
  links lead to the same part of the site, and the dates are read the way each language writes them
  ("10.12.2026, 15:00", "26. 12. 10. 오후 3:00"); before, only English lists had dates.
- Wuthering Waves news as a source (`src/kuro.rs`): Kuro's article list
  (`hw-media-cdn-mingchao.kurogame.com/…/json/G152/<lang>/ArticleMenu.json`), the whole archive
  in `sortingMark` order; the 30 newest articles by `startTime` (UTC+8) are read, as title and
  link (`kuro:G152:<articleId>`, the article page on the official site), with `Patch notes` /
  `Maintenance` / `News` from the title.
- Steam news events of type 31 (a free trial, a "Play for Free" weekend of the game) get the
  category `Free trial` besides `News` and `event_type:31`, so a channel can pick or drop them;
  a channel that includes `News` keeps getting them.
- osu! changelog as a source (`src/osu.rs`): `osu.ppy.sh/home/changelog?stream=<stream>`. The
  page carries osu-web's index JSON in `<script id="json-index">`; it is read from there, or
  from the whole answer when `Accept: application/json` is set. One entry per build
  (`osu:<stream>:<id>`) with its changes by category.
- `Settings.RequestHeaders`: per-URL request headers, by URL prefix (the longest match wins):
  `User-Agent`, `Accept` and `Accept-Language` only, for sites that answer differently than to
  XFeeder's browser User-Agent and RSS-first Accept (osu!'s changelog gives JSON only for
  `Accept: application/json`; some sites refuse a browser User-Agent). Other names (cookies,
  credentials), empty values and values with line breaks are ignored with a config warning that
  never shows a value. Plain downloads only; without the setting nothing changes.
- Unity editor releases as a source (`src/unity.rs`):
  `services.api.unity.com/unity/editor/release/v1/releases?…&stream=<LTS|SUPPORTED|BETA|ALPHA|TECH>`
  (the archive page needs JavaScript). One entry per version (`unity:<version>`), linked to
  `unity.com/releases/editor/whats-new/<version>` (`/beta/`, `/alpha/` for those streams), with
  the stream and `Recommended` as categories and the release notes linked.
- HoYoverse news as a source (`src/hoyoverse.rs`): Genshin Impact, Honkai: Star Rail and
  Zenless Zone Zero (app key `3e9196a4b9274bd7`, channels 295/296/297, links to
  `zenless.hoyoverse.com/<lang>/news/<id>`, checked live on 18.12.2026) from
  the content API behind their news pages
  (`sg-public-api-static.hoyoverse.com/content_v2_user/app/<key>/getContentList`), one channel
  per URL. Posts are sorted by date (the API lists pinned posts first), `dtStartTime` is read as
  UTC+8, the link is the post on the official site, the image the banner from `sExt` (all three of its
  shapes), and posts are identified by `hoyo:<app key>:<iInfoId>`.
- AMD drivers as a source (`src/amd.rs`): a product's page on
  `www.amd.com/…/support/downloads/drivers.html/…` (Radeon "AMD Software: Adrenalin Edition",
  Radeon Software for Linux, chipset drivers; also `previous-drivers.html`). AMD has no driver API
  or RSS. The page is read as a sequence of text blocks and links, and a package is found by its
  "Revision Number" label, its size and date by their shape, so a change of classes does not break
  it. One entry per package and version (`amd:<name>:<version>`): Windows 10 and 11 listings and
  the per-distribution Linux listings are merged, with the systems as categories.
- NVIDIA drivers as a source (`src/nvidia.rs`): GeForce Game Ready, Studio and Linux x64 from
  the service behind NVIDIA's driver pages
  (`gfwsl.geforce.com/…/AjaxDriverService.php?func=DriverManualLookup&…`; NVIDIA has no driver
  RSS, and `XFree86/Linux-x86_64/latest.txt` lags behind). Text fields are percent-decoded, the
  title carries the version (Linux: `DisplayVersion`, the full one), the post has the release
  notes and a download link, and drivers are identified by their id (`nvidia:<id>`). An answer
  with `"Success" : "0"` is an empty feed, not an unknown format.
- Blizzard news as a source (`src/blizzard.rs`): World of Warcraft, Diablo II: Resurrected,
  Diablo III, Diablo IV, Diablo Immortal, StarCraft II, Heroes of the Storm and Overwatch news
  from `news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=<id>` (Blizzard has
  no RSS). Articles are identified by `newsId` (`blizzard:<id>`), so edits are not posted
  again; articles of another game than the one asked for are dropped (the Diablo III feed
  mixes in Diablo IV). Shape checked against the live API on 17.12.2026.
- `Settings.RepostGuard` (off by default): when a known feed suddenly lists many entries
  that all look new because its links or ids changed (25.11.2026: Mesa's release links
  moved to another host and 494 old releases were posted again), the pending entries older
  than `MaxAgeHours` (48) are recorded as seen instead of posted, with a warning. It acts
  when at least `MinEntries` (10) entries and `Share` (80) % of the feed are pending at once.
  Reproduced with a 30-release feed whose links all moved after the first check: without the
  guard all 30 were sent again, with it none (`30 of 30 entries ... look new at once ... 30
  older than 48 h recorded as seen`).
- Free games as sources (`src/free_games.rs`): Epic Games (free now and upcoming), Steam
  (free to keep), GOG (100 % off) from the stores' own backends, and
  [GamerPower](https://www.gamerpower.com/api-read) for other stores (itch.io, GOG giveaways,
  Steam keys, Ubisoft, EA, Prime Gaming, …). Only games that are free and normally paid are
  posted. A post shows "🎁 Free now · until …" (Discord timestamps, Telegram `<tg-time>`), the
  normal price struck through and a `Claim` button (`Open` for an offer that has not started).
  Add-ons get the category `DLC` (Epic `ADD_ON`/`DLC`, Steam app type 4, GOG `dlc`). See the
  sources table in docs/configuration.md.
- Riot news pages as sources (`src/riot.rs`): League of Legends, TFT and Valorant patch notes
  (`https://www.leagueoflegends.com/en-us/news/tags/patch-notes/`), read from the page data
  because Riot has no RSS. Cards that are YouTube videos (TFT lists them among the patch
  notes) get the category `Video`, so `Filters` can keep only the articles.
- `Proxy.Content` (off by default): article pages (`FullText`, `OgImage`), image checks and the
  feed that a page names go through the proxy too. They were always asked directly, although the
  documentation spoke of all requests: a machine that hides behind a proxy showed its address to
  every site an entry leads to, and where only the proxy gets out they did not work. Each name is
  looked up on this machine first, redirects too, and only public addresses are asked for.

### Changed

- More than 50 new entries of a feed at once are one list too (`DigestFrom`). A message with 50 of them
  went out, then as many single posts as `RequestSend` says, and a list again at the next check: seen
  in the live run with 81 weather warnings for Slovakia. Now all come as one list, in as many
  messages as it takes, 200 in one check and the rest with the next.
- The first check of a channel with many feeds takes less. It records what each feed lists as seen,
  and wrote the histories of all channels to the disk after every one of them: 300 new feeds next to
  a `cache.json` of 2.8 MB wrote 1,441 MB in 13 seconds. As long as nothing is posted, they are now
  saved every five seconds and at the end of the check: 17 MB in 2 seconds.
- Posts of several channels through one webhook keep to its limit together (`Settings.DiscordPacing`).
  Each looked at what the last answer had left, and those already on their way were not counted: five
  channels with 30 new entries each and one webhook that takes five posts in two seconds had 76 of
  them refused (HTTP 429, and sent again) with `MaxConcurrentChannels: 5`, and none now. They take as
  long as before, 65 seconds.
- The link to the discussion of a story on Hacker News is a button next to "Open" ("Comments", with
  their number when there are some; "Komentarze" in Polish posts), and on Telegram one of the links
  at the end. It was the first line of the text, before the article. (`TidyPosts: false` = as before.)
- **The addresses of links no longer take the place of text.** `PostText.Length` (1500 characters)
  counted them too, so a post full of links ended early: Wikipedia's anniversaries after three of
  them. What a reader sees counts now, up to 3500 characters with the addresses. Of 11,346 entries of
  the saved feeds 2,433 show more, half of them by 163 characters or more, one in ten by 643, and 170
  are whole. (`TidyPosts: false` = as before.)
- **A quarter less memory, same output.** What a worker keeps for good is, beside the feeds' entries,
  mostly its patterns: about 200 are compiled once and then hold tables of their own for each of the
  two threads that use them. Those that only looked for the tags of a page, the numbers in a line or
  one of a few words are code now (`src/tag.rs`), and four that looked for the same beginnings of a
  challenge page are one. Static build, 278 of the saved feeds and pages in 14 channels checked every
  minute for seven minutes, a tenth of them with news each time:

  ```text
                                     before    after
  memory at the end (RSS)             49 MB    37 MB
  peak                                57 MB    45 MB
  kept by patterns, one thread      14.3 MB   6.7 MB   (526 feeds and 106 articles read once)
  heads of 717 pages                  4.2 s    1.1 s   (feeds they name, pictures, own address)
  ```

  The texts of 26,476 entries of the saved feeds and of 453 articles are the same byte for byte.
- **10 MB less memory with `Settings.Diagnostics`.** The queue of its writer had all of its 50,000
  places from the start (5.9 MB of memory for a handful of records); it grows with what waits now.
  And when each entry was seen first is remembered by a number instead of its feed and its address:
  4.0 MB for the 750 sources of the live run, now 0.4 MB.
- **Half the work for the texts of feeds, same output.** Reading all 526 saved feeds and making the
  posts of their 13,322 entries, instructions counted by callgrind; every text is the same byte for
  byte:

  ```text
  before                                                        43.31 G   4.67 s
  a wrapped text and a table of contents are given up at the
    first line that shows there is none; spaces, line breaks
    and lengths are looked for many bytes at a time             40.88 G
  only the beginning of a long text is read                     27.11 G
  links, elements, lists and the lines of a post by hand        22.08 G   2.39 s
  with this version's rules for tables, formulas, typed lists,
    captions and sentences without a space between them         22.83 G
  with its rules for articles, lists, boxes and titles           23.24 G
  tags looked for 32 bytes at a time (`memchr`, which `regex`
    has in the build anyway), end tags of BBCode without a
    copy of the text                                            22.69 G
  ```

  A summary shows 500 characters and a post 4,000, but feeds with whole articles have many times
  that, and all entries of a feed are read again when one of them is new. Now the HTML is read up to
  a place where the text before it is the same with or without the rest (`src/beginning.rs`): 10 of
  68 MB for the summaries, 32 of 71 MB for the posts. Where an element is not closed or closed out of
  order, all of it is read as before. Compared with reading everything on 5.5 million random texts
  and on 97,000 saved feeds broken at random; the only difference is by design: whether captions are
  a small part of a text is judged by what is read. The code by hand was compared with the patterns
  it replaces in 59 million calls on random texts, without a difference.

- **`FullText: true` also reads the articles of feeds that give excerpts** (`src/excerpt.rs`). Until
  now only entries with under 200 characters got the text of their page. The usual excerpt of
  WordPress has 55 words and "[…]", which is more, so the switch did nothing for the feeds that need
  it most: chip.pl, focus.pl, ITHardware, devstyle, Sekurak, Techno Tim, Quanta Magazine and others,
  856 entries of 38 of the 526 saved feeds. What the feed gave tells where the article begins on its
  page: labels and notices above it go ("Tags:", "Introduction"), and a first paragraph that the page
  keeps elsewhere is found (chip.pl and focus.pl have it in the header; it was missing). A page
  without the excerpt in it (a wall, another article) or with no more than that is not taken. Tried
  on 46 articles of 23 sites. One request for each new entry of such feeds.
  `"FullText": "short"` = as before.
- **A link to a page without an article has some words, too** (`FullText: true`, `src/about.rs`).
  Hacker News links to games, programs and maps; 25 of 81 such posts of the live run were a title
  only. An entry without text of its own now gets what the page says about itself (`description`,
  `og:description`): "Walk along 5.3 km of the Berlin Wall as it was in June 1984 …". Only when it has
  a word of the title that is not the site's name, since many sites have one text for all of their
  pages, and a word that the title has not ("… - Page 1" under a topic of a forum). Items of the
  Internet Archive have theirs instead of the buttons around their files.
  `"FullText": "short"` = as before.
- **Half the memory with many feeds** (`Settings.CompactFeeds`, on by default; `false` = the entries as
  text, as before). The feeds' saved entries (`cache.feeds.json`) were in memory as text, twice while
  the file was written, and as a tree of values and a text while it was read. The running worker now
  keeps them deflated, a third of their size; the file, plain JSON as before, is read and written
  feed by feed. 524 real feeds with 25 MB of entries, static build:

  ```text
                              before    after
  running                      57 MB    34 MB
  the same after a restart     55 MB    27 MB
  peak while writing           81 MB    55 MB
  peak at a start              85 MB    39 MB
  a page of the dashboard     119 MB    18 MB   (its own process; 134 -> 53 ms)
  ```

  A start takes 0.35 s more CPU for all of these feeds, a changed feed 0.4 ms. `--once` keeps the
  text (same CPU as before). `flate2` is named in `Cargo.toml` for it; reqwest had it in already.
- **A fifth of the disk writes.** A worker with 100 feeds, checked every minute, one new entry a
  minute, wrote 9.3 MB a minute (13 GB a day), now 1.9 MB:
  - the feeds' state (`cache.feeds.json`, 6 MB here) is written whole, so a large file now waits
    longer: a minute per megabyte, at most 15 for new entries and 3 for a feed that fails or is
    back, and not at all after "Check now" and "Fetch again" in the dashboard. A crash in between
    costs downloads, never a post; a normal stop writes it. `Settings.FeedsSaveMinutes` sets the
    time, `1` = as before;
  - the last 2,000 events for the dashboard (300 KB) were written every two seconds while something
    happened. They are now written once a minute, what comes after them in the small file next to
    it, and the dashboard reads both, as fresh as before (`Settings.SkipUnchangedTelemetry: false` =
    as before). Neither waits for the disk any more: after a crash they are worth nothing.
- `--once` checks as many channels at a time as `Settings.MaxConcurrentChannels` says; it went
  one by one whatever the setting. With the default (1) nothing changes. For cron jobs: 321
  channels with a feed each, two posts a feed, took 476 s one by one and 75 s with 6.
- Writing the state files costs a fraction of the CPU, same bytes. `cache.json` is written after
  every send and went through the JSON serializer id by id; now an id with nothing to escape is
  copied whole. `cache.feeds.json` was parsed again as a whole for every write (its entries are
  kept as text); now the text is copied. Tests compare the bytes with serde_json's. Making the
  text of the file, 206,000 ids in `cache.json` and the entries of 293 feeds, median of 15:

  ```text
  cache.json        12.4 MB   10.9 ms -> 2.7 ms
  cache.feeds.json  10.4 MB    9.8 ms -> 0.9 ms
  ```

- Five crates fewer (342 -> 337): axum without its JSON and query extractors, reqwest without
  `stream` and `charset`, which nothing used. serde_json is built without `raw_value`, the
  feature behind RUSTSEC-2026-0650.
- The record of sent posts (`sent.json`, for later edits) is written every 5 s at most and at the
  end, not after every post: up to 2,000 posts, serialised and synced to disk each time. In
  memory each post is one text instead of a tree of values. A feed whose entries share a link, and
  SteamMerge, copied all of them for every look; now only the posts looked for. With
  2,000 posts remembered (4.3 MB) that was 5.3 ms of CPU and 6.7 ms of waiting per post, and the
  idle worker takes 13.5 MB instead of 17.4 MB.
- TLS sessions of 256 servers are kept between checks, not of 32. With feeds on more servers than
  that rustls dropped each session before its server was asked again, so every check verified
  every certificate anew. 293 feeds on 56 servers: 110 of 112 connections were full handshakes,
  now none of 114; 6 % less CPU for a check without news, 0.1 to 0.7 MB more memory. Of the real
  servers 43 of 54 resume a session. `rustls` and `rustls-platform-verifier` are named in
  `Cargo.toml` for it; both were compiled in already.
- The feed store (`cache.feeds.json`) is no longer written every minute when nothing new came. Steam
  dates its news feeds anew at every request, and the new `Last-Modified` alone had the whole file
  written again: 10.4 MB a minute with 293 feeds. New entries and feed health are saved within a
  minute, as before; dates and keys alone after 15 minutes or at the end. Losing them in a crash
  costs a download or a parse.
- A web page is told from a challenge page at first sight: enough text, no title or heading that
  begins like a challenge's and none of their elements. Only a doubtful one is parsed for it, as
  before. 47 saved pages: 0.1 to 0.9 ms each instead of 1 to 8 ms; on 22,598 damaged variants of
  50 pages the two disagree 6 times, each time about a script tag written inside an attribute.
- A check that brings nothing new costs a fraction of the CPU (`Settings.SkipUnchangedBody`, on as
  before; `false` = always parse and compare). An unchanged answer was only recognised byte for
  byte, and that is rare: of 293 live feeds asked twice within 200 s (22.12.2026) 238 had other
  bytes and 1 had news. Every Steam news feed names the time it was generated and takes turns
  between image hosts, so each check parsed all of them again. Now the key of an answer leaves out
  what no entry is made of (`src/essence.rs`): 218 of the 238 are recognised, none wrongly (their
  entries were parsed and compared), for 17 ms instead of 2,043 ms. A recognised answer is not
  checked for a block page or a feed link, and a feed with nothing left to send is not compared
  with the history again until its entries, the config or the history change. A page that did
  change is checked for a block once, not three times. The same 293 feeds as a running worker,
  both answers in turns over TLS, static binary: 1.9 s of CPU for a check of all of them before,
  0.4 s now, and 40.7 MB of memory (RSS) before, 35.9 MB now.

- A feed that was down for some hours is noticed sooner once it is back (`Settings.QuickRecovery`,
  on by default, `false` = as before). YouTube's channel feeds answer 404 or 500 for hours at
  night, as readers report since spring 2026, and the doubling pause kept them waiting long
  after they were back. The pause is at most a quarter of how long the feed has been failing (30 min at least),
  and the first feed of a host that is back ends the pauses of those that failed with it. A
  channel checked every 30 min, one feed, by how long the feed was down:

  ```text
  down for     fetched after it is back (mean, worst)     tries
  1–3 h          22 ->  22 min,   59 ->  59 min         5.4 ->  5.4
  3–6 h          71 ->  36 min,  174 ->  89 min         8.1 ->  8.3
  6–12 h        157 ->  60 min,  324 -> 143 min         9.7 -> 11.1
  30 days                                               128 ->  131
  ```

- Whole-pass measurement of this release against 3.1.0 (main ae46130): one `--once --dry-run`
  pass (first check: fetch and parse, nothing sent) over 125 live feeds in 11 channels (50 Steam
  store RSS, the rest publishers, AI, drivers, free games and tools from the URL catalogue),
  from a cloud machine, two runs each in alternating order:

  ```
  build            wall      CPU (user+sys)   peak RSS
  3.1.0 (main)     45.2 s    1.12 s           36.9 MB
  3.1.0 (main)     41.7 s    1.14 s           36.1 MB
  Beta             43.5 s    0.86 s           30.7 MB
  Beta             41.1 s    0.86 s           30.4 MB
  ```

  CPU -24 %, peak memory -16 %; the wall time is the network's.
- `Settings.HtmlLists`: when the text of the `dateSelector` match is no date ("Last updated: 3
  days ago"), its `data-date` attribute is read. Call of Duty's patch notes page keeps the date
  of its newest card there: those 3 cards had the check time as their date, now 2026-12-02 and
  2026-11-05 (38 entries, parse 5 ms).
- `__NEXT_DATA__` (Riot, EA, Fall Guys) is found by plain search instead of a regex with a
  capture, which crawled through the 100-500 KB page. Same JSON; an upper-case `<SCRIPT>` is
  now accepted too. Release build, live pages, `xfeeder preview --bench 7`, parse ms:

  ```text
  page                           size    before (min/median/max)   after
  EA SPORTS FC 27 news           509 KB  15 / 15 / 17              1 / 2 / 2
  Apex Legends game updates      433 KB  12 / 12 / 13              1 / 1 / 1
  League of Legends patch notes  431 KB  15 / 15 / 16              2 / 2 / 3
  Fall Guys news                 137 KB   2 /  2 /  2              0 / 0 / 0
  ```

- Own parsers that tell an empty answer from one they do not understand (HoYoverse, Rockstar,
  Epic news, Bluesky, Legends of Runeterra, EA, Ubisoft, free games) read the answer once:
  their entries go on to the parser loop, and only an empty result asks whether the source
  answered at all. Before, the answer was read three times (check, check's parse, parse).
  Same entries; release build, live pages, `xfeeder preview --bench 7`, parse ms:

  ```text
  page                           size    before (min/median/max)   after
  EA SPORTS FC 27 news           509 KB  47 / 48 / 49              15 / 15 / 17
  Apex Legends game updates      433 KB  36 / 37 / 37              12 / 12 / 13
  Fall Guys news                 137 KB   6 /  6 /  7               2 /  2 /  2
  Rainbow Six Siege news         258 KB   1 /  2 /  2               0 /  0 /  0
  League of Legends (not such)   431 KB  15 / 15 / 17              15 / 15 / 16
  ```

- `cache.json` is packed while it is read (`Settings.PackedLoad`, on by default with
  `Settings.CompactHistory`; `false` = read the file, then pack, as before): each channel's
  arrays of strings go straight into packed buckets through a serde `DeserializeSeed`, so the
  history never exists as a tree of `Value`s. Same data in memory (a test compares it with
  `pack_history`), the file is written byte for byte as before, a broken file is still
  refused and quarantined. Start on the 102-feed cache (11.2 MB, 2,000 ids per feed), no
  channels, static musl build, median of 5:

  ```
                                  before     after    PackedLoad: false
  peak RSS (VmHWM)                57.2 MB    39.5 MB  57.2 MB
  RSS 4 s after the start         30.8 MB    25.3 MB  30.9 MB
  CPU                             0.10 s     0.08 s   0.10 s
  ```
- Less memory and CPU for the text rules, same output. Five regexes with long bounded repeats
  (`.{1,400}` twice for WordPress' "The post … appeared first on …", `[^*]{0,300}` for bold,
  `{0,98}`/`{1,80}` for kept bold and code, `[^<]{1,100}` for bold lines, Unicode `\d` on
  WordPress thumbnail paths) compiled to large automata. They are now written unbounded and
  the lengths are checked after a match; a match that is too long is treated as no match at
  its start, so the search goes on from the next character, as before. The @mention-list
  pattern (Unicode `\w` in an unanchored search) finds links with any text and checks the
  name with a small anchored pattern, and only on lines with `[@`; the escaping of `#`, `-#`,
  `>` and `1.` at the start of a line is written by hand, with a small pattern for the
  number. Tests compare the new code with the old patterns on generated texts (30,000, 20,000,
  30,000 and 20,000; 20 times as many in a one-off run: no difference).

  ```
  ┌──────────────────────────────────────────────────┬──────────┬──────────┐
  │                                                  │ before   │ after    │
  ├──────────────────────────────────────────────────┼──────────┼──────────┤
  │ Compiled size of these regexes                   │ 2,250 KB │   164 KB │
  │ Their search caches (each thread that uses them) │   933 KB │    73 KB │
  │ Compile time of these regexes                    │  5.4 ms  │  1.2 ms  │
  │ Instructions, 9 feeds (callgrind)                │ 779.4 M  │ 708.7 M  │
  │ Peak RSS, 9-feed preview (median of 18 runs)     │ 18.98 MB │ 17.94 MB │
  └──────────────────────────────────────────────────┴──────────┴──────────┘
  ```

  `xfeeder preview --json --payload` over the 106 corpus feeds is byte-identical.
- Faster Discord text, same output: Markdown escaping copies the text between the characters
  it escapes instead of going character by character, and replaces `@everyone`/`@here` once
  per text instead of after every piece; the marker clean-ups run only on lines that can hold
  a marker (a byte check); invisible characters are looked for on the UTF-8 bytes.

  ```
  callgrind, preview of 9 sample feeds      instructions
  before                                    708.7 M
  after                                     654.2 M   (-54.5 M, -7.7 %)
  ```

  Tests compare the new escaping and the byte check with the old code on 30,000 generated
  texts each; the 106 corpus feeds give byte-identical output.
- Less memory for feed snapshots: the saved entries of each feed (replayed for an unchanged
  body or a failed download) are kept in memory as their JSON text instead of a tree of
  values, which took 2.4 times as much (15.9 MB for the 6.5 MB feed store of the test
  corpus), and reading a feed's health or validators no longer copies all its entries. The
  feed store file is written byte for byte as before.

  ```
  worker, 106 corpus feeds every minute, 200 s     before     after
  RSS (VmRSS = VmHWM at the end)                   93.0 MB    74.0 MB   (-19.0 MB, -20 %)
  CPU (user + system)                              1.58 s     1.43 s    (-9.5 %)
  cache.feeds.json                                 6,652,256  6,652,256 bytes
  ```
- Fewer capture searches in the post text: where a replacement needs only parts that sit at
  fixed places in the match (the inside of `<pre>`, `<blockquote>`, headings, spoilers and
  struck text, list tags, HTML entities, the link markers, WordPress' trailer line), the
  regex finds the match and the parts are cut out by position, instead of a second capture
  search over every match. A relative link's text is stripped of tags only when the link is
  relative (it was done for every link).

  ```
  callgrind, preview of 9 sample feeds      instructions
  before                                    654.2 M
  after                                     597.6 M   (-56.6 M, -8.7 %)
  ```

  A test checks on generated HTML that the parts by position are exactly the groups the
  capture search returns for each of these patterns; the 106 corpus feeds give byte-identical
  output.
- Faster XML reading, same tree: element text is moved into the tree instead of copied, a
  child is attached with one map lookup instead of two, an attribute value without references
  is copied once instead of twice, and the five XML entities (`&lt;` `&gt;` `&amp;` `&quot;`
  `&apos;`, nearly every reference in RSS that carries escaped HTML) are written without
  building and parsing `&name;` again.

  ```
  callgrind, preview of 9 sample feeds      instructions
  before                                    597.6 M
  after                                     570.1 M   (-27.5 M, -4.6 %)
  ```

  A test checks the entity shortcut against quick-xml's own resolution; the 106 corpus feeds
  give byte-identical output.
- Faster tag stripping and whitespace clean-up, same text: tags are found by a hand-written
  scanner, runs of blanks with a line break become one line break in one pass, and runs of
  whitespace become one space in one pass that skips other bytes on a table, instead of three
  regexes (the patterns they replace are kept in a test that compares both on 40,000
  generated texts; 800,000 in a one-off run: no difference).

  ```
  callgrind, preview of 9 sample feeds      instructions
  before                                    570.1 M
  after                                     543.6 M   (-26.5 M, -4.6 %)
  ```

  The 106 corpus feeds give the same output (one feed's two undated entries that share a
  link and a guid swapped which one keeps the plain identity, which already happened from run
  to run; fixed separately).
- A feed that is not one of the source adapters' URLs (free games, Riot, Blizzard, NVIDIA, AMD,
  HoYoverse, Unity, osu!, Kuro, Markdown changelogs, help centers, Overwatch) no longer runs
  through those parsers, which only checked the URL and said no:
  ```
  callgrind, preview of 9 sample feeds (2 runs each)   instructions
  before                                               780.46 M / 780.60 M
  after                                                779.08 M / 778.90 M   (-1.5 M, -0.2 %)
  ```
  The output of the 106 corpus feeds is byte-identical.
- Incapsula (Imperva) and Anubis challenge pages are recognised as blocked, like Cloudflare's:
  Incapsula's "Request unsuccessful. Incapsula incident ID …" page (its framed
  `/_Incapsula_Resource`; the same script on an ordinary page is not a block) and Anubis'
  "Making sure you're not a bot!" (`script#anubis_challenge`). Such a page used to be parsed as
  an ordinary page (no entries, or one junk entry with `HtmlFallback`); now it is
  `ANTIBOT_CHALLENGE_UNRESOLVED` and goes to the browser fallback where that is set up.
- Dates written out are read: "November 4, 2026", "Nov 19, 2026", "Tue Dec 01, 2026",
  "4 November 2026" and "2026.11.19" (midnight UTC, like a bare `YYYY-MM-DD`), and JavaScript's
  `Date.toString()` form ("Tue Nov 03 2026 10:30:00 GMT+0000 (Coordinated Universal Time)").
  Such dates used to be unreadable, so the entry got the time of the check; the weekday rule
  also read "November 4, 2026" as a weekday followed by "4, 2026". Ambiguous days such as
  `9/25/2026` and days without a year are still not read. The 106 feeds of the test corpus
  give the same output as before.
- Faster post text, same output: whitespace is collapsed only where it changes, clean-up
  passes skip texts with nothing to change, and tags are stripped without a capture search
  per tag (`src/text.rs`). Measured on a fixed corpus served from localhost (12 production
  fixtures, 84 feed-rs fixtures, 10 real feeds grown to 300 KB and 1.5 MB), glibc build, 2
  cores:

  ```
  ┌───────────────────────────────────────┬──────────┬──────────┐
  │                                       │ before   │ after    │
  ├───────────────────────────────────────┼──────────┼──────────┤
  │ Instructions, 9 feeds (callgrind)     │ 1,140 M  │   789 M  │
  │ Allocations, 9 feeds (DHAT)           │ 628 k    │   564 k  │
  │ Bytes allocated, 9 feeds (DHAT)       │ 132.9 MB │ 115.1 MB │
  │ CPU time, 106 feeds x 15 runs (user)  │ 8.18 s   │  6.19 s  │
  │ Parse time, sum of 106 medians        │ 440 ms   │  312 ms  │
  └───────────────────────────────────────┴──────────┴──────────┘
  ```

  `xfeeder preview --json --payload` over all 106 feeds is byte-identical before and after.
- A feed that answers 200 with exactly the body its saved entries were parsed from reuses
  those entries, like after a 304, instead of parsing again (`Settings.SkipUnchangedBody`,
  on by default, `false` = always parse; same config required; never for the free-game APIs,
  whose entries depend on the time). The body's key is saved with the entries in the feed
  store (`bodyKey`, `bodyKeyBuild`), so a restart of the same build with the same config
  reuses them too; after an update or a config change each feed is parsed once. First minute
  after a restart, 106 feeds with 2,000-id histories, side by side:

  ```
                                   before      after
  feeds parsed                     102         0
  CPU, musl build                  0.88 s      0.45 s
  CPU, glibc build                 0.52 s      0.22 s
  peak RSS, glibc / musl           110.6/59.2  87.9/59.2 MB
  ```

  The skip itself, two workers on the same 106 local feeds that answer 200 without `ETag`/`Last-Modified`,
  5 checks each, 250 s:

  ```
  ┌───────────────────────────────┬──────────┬──────────┐
  │                               │ false    │ true     │
  ├───────────────────────────────┼──────────┼──────────┤
  │ Feeds parsed                  │ 510      │ 102      │
  │ Snapshots reused              │ 0        │ 408      │
  │ CPU time, whole run           │ 3.43 s   │ 1.92 s   │
  │ CPU per check after the first │ ~0.69 s  │ ~0.31 s  │
  │ Peak RSS                      │ 117 MB   │ 90 MB    │
  └───────────────────────────────┴──────────┴──────────┘
  ```

- Discord posts are paced by the webhook's rate-limit headers instead of a fixed 500 ms
  pause after every post (`Settings.DiscordPacing`, on by default, `false` = the fixed
  pause): with requests left in the bucket the next post goes at once, with none left
  XFeeder waits `X-RateLimit-Reset-After`, an answer without the headers keeps 500 ms.
  Telegram is unchanged. 10 posts to a local webhook that allows 5 per 2 s: first to last
  post 4.57 s -> 2.02 s, no 429 either way.
- Posts wait for their place in a full Discord channel. Beside the webhook's own limit Discord takes
  30 posts into one channel at once and then one every 2 s, for all webhooks together, and says so
  only by refusing one (429, `X-RateLimit-Scope: shared`). XFeeder tried again after a second, up to
  three times. In a first check of 664 feeds into one thread 619 of 1,203 requests were refused, and
  58 posts were given up until the next check. Now the first refusal starts a count of the places
  on XFeeder's side and every post gets one; being refused for the channel's sake no longer counts
  as a failure. A burst of 120 posts from two channels: 103 posted and 197 requests refused before,
  now all 120 in the 181 s Discord needs for them, 9 refused (3.1: 71). Part of
  `Settings.DiscordPacing`.
- Dashboard: a channel's delivery history shows the newest 40 entries of each feed, the rest behind
  "Show all": with 70 feeds the page was 1.8 MB.
- The diagnostics report is of use with hundreds of feeds, too. Its hints had a line for every feed
  that answers 304 and for every one that sends no validators (77 lines with 666 feeds); more than
  five of a kind are now one line, with the megabytes downloaded and the feeds that cost most of
  them. "Lowering `TimeChecker` reduces this" is said only where the interval is what an entry waits
  for. An answer from a cache no longer counts as a server with a wrong clock (170 "anomalies" in two
  hours, now 51), nor a free game announced for next week as an entry from the future. A page and the
  feed it leads to are one row.
- The queue sleeps until the next channel is due instead of a fixed 30 s, so a check no
  longer starts up to 30 s (on average ~15 s) after its time. In a dry run with two slow
  feeds, starts after the first pass were 7.0 / 14.0 / 7.0 s late before and 0.004 / 7.0 /
  0.007 s after (the 7 s left is a channel waiting for a free slot).
- Release builds use fat LTO in one codegen unit: 13,175,744 -> 11,441,064 bytes (glibc
  build, -13.2 %), a 9-20 % longer clean build on 2 cores (140 -> 152 s; 122 -> 146 s in a
  busier run), CPU time on the corpus -0.8 %. `CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4`
  builds the old way.
- The worker's dashboard files cost far less CPU. Every 2 s the worker writes its activity
  file (the last 2,000 events and the metrics); each time it copied every event, turned the
  copy into a second JSON tree and then into text: 43.5 % of all the instructions of a busy
  worker. Events are now kept as their JSON text and joined, so the file is written byte for
  byte as before (a test compares it with the old serialization).

  ```
  worker, 106 corpus feeds every minute (always 200), callgrind 900 s, side by side
                                       before      after
  publishing the files, 451 times      20,352 M    216.7 M    (45.1 M -> 0.48 M per write)
  all instructions                     46,762 M    26,633 M   (-43.0 %)

  same worker without callgrind, 240 s, side by side
  CPU (user + system)                  1.58 s      1.14 s     (-27.8 %)
  RSS at the end                       68.5 MB     65.0 MB
  ```
- The activity file is about half as big: events are kept and written without their empty
  fields (`null`, and `dryRun: false`). The dashboard reads a missing field as the `null` it
  was, so its pages and `/api/activity` answer the same (a test compares the two forms). With
  2,000 events (the limit, reached on any busy worker) the file goes from about 506 KB to
  about 276 KB, and it is written every 2 s: about 10 GB less written to disk a day.

  ```
  worker, 106 corpus feeds every minute, 240 s, side by side    before      after
  activity file (968 events)                                    245,099     133,531 bytes
  bytes written by the worker (wchar)                           49.2 MB     40.6 MB
  CPU (user + system)                                           1.17 s      1.18 s
  ```
- An idle worker rewrites its dashboard files half as often (`Settings.SkipUnchangedTelemetry`,
  on by default, `false` = every 2 s as before). They are still checked every 2 s and written
  as soon as something in them changes; one that did not change is rewritten with a new
  `updatedAt` once it is 3 s old, so the dashboard, which counts a file older than 6.5 s as
  stale, sees it at most about 4 s old.

  ```
  worker, 106 corpus feeds every 5 minutes, 330 s, side by side    before      after
  network file writes                                              166         85
  activity file writes                                             166         85
  oldest activity file seen (polled every 0.25 s)                  2.00 s      4.00 s
  bytes written by the worker (wchar)                              28.95 MB    24.95 MB
  CPU user / system                                                0.76/0.21 s 0.83/0.10 s
  ```
- Each feed's entries were copied in full on every check for the diagnostics, which only read
  them (and return at once when diagnostics are off); they are now passed by reference.

  ```
  worker, 106 corpus feeds every minute, callgrind 300 s side by side    before     after
  instructions per channel-feed pass (process, 639 passes each)          9,435 K    8,904 K
  JSON value copies                                                      84,130     55,265
  malloc calls                                                           5.70 M     5.07 M
  ```
- A channel run no longer copies the channel's whole delivery history. It copied all of it at
  the start (as much memory again as the history: 25 MB for 102 feeds with 2,000 ids each) and
  copied it again into the live state after every confirmed send. Each feed is now processed
  on a copy of its own history (its buckets per target and the single bucket of older
  versions), read just before the feed is processed, and only that is written back after a
  send. `cache.json` is still written after every confirmed send, with the same content.

  ```
  102 feeds, every entry delivered, 2,000 ids per history, every minute, 240 s side by side
                                              before       after
  glibc build: RSS at the end                 157.9 MB     111.9 MB
  musl build:  RSS at the end / peak (HWM)    52.5/101.2   50.6/71.3 MB
  CPU (user + system)                         unchanged (1.16 / 1.12 s glibc, 2.01 / 1.97 s musl)

  same, with 3 entries per feed to send again, 180 s (glibc)
  posts sent                                  130          130 (same payloads)
  CPU (user + system)                         4.82 s       2.97 s
  RSS at the end                              254.2 MB     152.3 MB
  cache.json at the end                       identical (keys, order and ids)
  ```
- The delivery history takes about half the memory (`Settings.CompactHistory`, on by default,
  `false` = as before). Each feed's list of sent ids was a tree of JSON values in memory,
  2.3 times the ids themselves; it is now one string per list (every id with its length),
  unpacked only for the feed being processed and written back to `cache.json` as the same
  array, so the file is byte for byte what it was (tests compare the written bytes; a delivery
  run gave the same posts and the same `cache.json`).

  ```
  102 feeds, every entry delivered, 2,000 ids per history (206,065 ids), 240 s side by side
                                              before       after
  musl build: RSS at the end                  50.7 MB      38.7 MB    (-24 %)
  musl build: peak RSS (HWM, at start)        71.5 MB      59.2 MB
  CPU (user + system)                         1.98 s       2.02 s

  same, 3 entries per feed to send again (130 posts), glibc build
  instructions per cache.json write           126.9 M      130.7 M   (callgrind)
  all instructions of the run                 27.69 G      26.53 G
  malloc calls                                5.54 M       4.24 M
  CPU (user + system)                         2.97 s       3.17 s
  posts and cache.json                        identical
  ```
- The worker no longer parses its whole configuration every 2 s to see whether it changed: it
  reads `config.json` and `.env` and loads them only when their bytes differ from the last load
  (the result depends on nothing else). A change is still picked up within 2 s.

  ```
  102 feeds, every minute, callgrind 300 s side by side    before          after
  config check every 2 s (refresh)                         1,915.6 K       16.7 K instructions
  full config loads                                        164             2
  all instructions                                         11,538 M        11,206 M  (-2.9 %)

  same feeds every hour (one check, then idle), 300 s      0.66 s CPU      0.59 s CPU
  ```

### Fixed

- Signs of an icon font, which only the site that uses it can show, are left out of posts. Discord
  showed a box, or `****` where one stood alone in bold (2 of 9,300 posts of the live run).
  (`TidyPosts: false` = as before.)
- A press of a button in the dashboard is not lost when the worker cannot read its file at once.
- A dashboard with a password reads at most 16 KB of what somebody sends before the login (2 MB
  before).
- A very long OPML list (tens of thousands of feeds) kept the dashboard busy for a long time.
- The log hides `session`, `sid`, `jwt`, `code`, `pass` and `pwd` in the addresses of feeds, as it
  does `token` and `key`.
- `steam_pics.json` that cannot be read is kept as `steam_pics.damaged.json`, and the log says so; it
  was taken for a first start and written over.
- `SteamMerge`: an edit that Discord did not answer was followed by a post of its own, so an update
  could stand there twice. The same edit is made again at the next check.
- **One broken or hostile site can no longer fill the memory.** 15 MB of the smallest JSON entries
  became 3.6 GB, and as many RSS items kept a core busy for over 90 seconds. At most 10,000 entries of
  a feed are read, the first and the last 5,000 of a longer one, and an answer with more than a
  hundred times as many elements is not read: 39 MB, and 286 MB in 5 s. `network.maxFeedEntries`,
  `0` = as before.
- A post could be counted as sent and never go out when the worker was stopped in the milliseconds in
  which it was being noted in `cache.sending.json`.
- A release or image whose number is not that of `Cargo.toml` is refused.
- Dashboard: two forms sent at the same moment could write over each other; a new webhook could get
  the name of a variable that the process has already, which went before it; and "connected" was said
  also when Discord had not answered.
- `cache.steampics.json` that could not be saved is tried again at the end of the run.
- Feeds under `.com.pl`, `.co.uk` and the like were read ahead one after another, as if all of them
  were one site.
- `<updated>` was left out of the comparison of two versions of a feed on hosts that only end like
  youtube.com.
- A page that Scrapling's browser brings can no longer fill the memory: at 64 MB the worker is
  stopped.
- When Discord closed a whole channel for more than a minute (429 with the scope `shared`), its
  webhook was asked again after a second or two. It is left alone for as long as the answer says.
- IPv6 addresses for tests and documentation (`2001:2::/48`, `3fff::/20`, all of `2001::/23`) passed
  for public ones in the addresses that feeds name.
- `cache.sending.json` and `sent.json` that could not be read were taken for empty and written over.
  They are put aside (`cache.sending.damaged.json`, `sent.damaged.json`), and the log says so.
- A text that is HTML without a single tag was taken for plain text: `https:&#x2F;&#x2F;` in the
  questions of Hacker News (a search by the address of its page), `ML-DSA&apos;s` in the feed of
  rustsec.org, `mugs &amp; hats` in that of technotim.com. A text in which every `&` begins an entity
  is read as HTML now. (`TidyPosts: false` = as before.)
- "Free" stood under sales of many things, whose authors had written 0 as the price: "Lush 50% Off
  Sale", "£25 off First Time Fast Charging". Two of the 32 deals that the live run called free. When
  the title says how much less, and not that it is free, the line names the shop alone.
- The dashboard said "Paused until just now" of a feed that waits: times to come are "in 25 min",
  "in 3 h" now.
- The example of the guide for games of GOG (`JsonLists` with `https://catalog.gog.com/v1/catalog`)
  also took the source of free games, which has the same address up to the `?`, and that one then
  gave nothing. Found in the live run, whose `config.json` has both. Options written for the whole
  catalog of GOG or Steam no longer apply to its lists of free games and discounts.
- Slickdeals' feed cuts a text off where it wants, now and then right behind the mark of a list:
  "Details:[LIST]" stood at the end of 4 posts of the live run. The mark is left out.
- "−100%" stood under a deal that cost a cent instead of 20 € (dealabs, 26 December 2026): it is 99%
  unless the thing is free. And a watched price that was 0 and rose said "Before: 0 zł
  (+9223372036854775807%)": it says no percent now.
- **`FullText` takes no reader's comment for the article.** Bruce Schneier's notes of a sentence came
  with "Sidebar photo by …", "Powered by WordPress", or with a comment instead of the note: each of
  them is an `<article>` there. What is called a comment is left out, also in the middle of a page,
  unless the page has nothing else (an issue of Forgejo). When the page's one article is a note of a
  line or two, the post keeps the text of the feed. 453 saved pages: one reads otherwise, NVIDIA's
  page of a driver, now without the 23 links of the site's foot. (`TidyPosts: false` = as before.)
- A video that Hacker News links to has the button to its discussion, as other stories do.
- A text in UTF-8 with signs pasted from an old encoding ("it�s", the Teletext Museum) has them again:
  "it’s". One post of 7,000 of the live run had such a sign. (`TidyPosts: false` = as before.)
- "Has moved permanently to …" in the log no longer shows the marks of another visitor (`_gl=…`),
  which the cache of intel.com puts into its redirect, and the address without them in config.json
  keeps the feed's history.
- GamerPower writes the time of New York, which was read as UTC: a post on a giveaway said that it
  was five hours old (four in summer) when it was new, and `MaxAgeHours` counted so. Its offers end
  "at 23:59", which only means the day, and a reader in Poland saw the next one: the day stands there
  alone now ("until 26 December 2026").
- What the head of a page says in values without quotes is read whole: the pictures of bevy.org,
  pcsx2.net and shkspr.mobi were "https:". A `>` within quotes no longer ends a tag there (NVIDIA's
  driver pages), and `:href="rss"`, an address that a script fills in, is not taken for a feed's
  (sites made with Ghost).
- The page of a channel on Twitch gives its last videos with their stills (`Settings.PageLists`, with
  `#list` behind the address): the data of a page name the picture of a video in a place of its own.
- The name of an ad or a product loses its full stop when the price follows ("Like new.: 100 zł").
- What the author of a deal wrote in the place of a code ("30% coupon", "€12.25 less at the till") is
  shown as it is, not as "Code: `…`": 8 of the 38 codes of Pepper and mydealz of one day.
- One `<p>` between two sentences makes a text of an API HTML ("new day, new movie<p>Have fun!" on
  Hacker News showed the tag), and half a letter at the end of a text that the feed cut goes
  ("dost�..." on ppe.pl).
- **Pages in an old encoding that do not say so** (The Teletext Museum, written with FrontPage 4.0)
  are read as browsers do it: in the encoding of Windows for the language of the page (Polish: 1250).
  The article had "it�s" for "it’s". A text with other letters in UTF-8 stays UTF-8.
  `TidyPosts: false` = as before.
- On Telegram "Attachment 1" is "Załącznik 1" with `Settings.Language: "pl"`: the last of XFeeder's own
  words in posts that stayed English.
- A text with `<p>` between its paragraphs and no `</p>` (Hacker News writes them so) is read as HTML
  where an API does not say what it is; the post showed the tags. Nothing changed in 13,322 saved
  entries of 526 feeds.
- **A post of a YouTube channel that is no video** (`/post/…`, a playlist) asked for the still of a
  video that does not exist: eleven letters of any address were taken for a video's number. Runeterra
  links to such posts.
- **Publishers' lists in other languages have all that the English ones have**: 38 lists compared field
  by field in English and Polish on 25.12.2026 (Riot, Blizzard, EA, Ubisoft, Epic, Rockstar, Bungie,
  Wargaming and others). Fortnite's had no dates, Rockstar's neither and links to English pages,
  Overwatch's the category "Patch notes" twice, Blizzard's an invisible mark after "Zapowiedź".
- "Index:" above links to the parts of a page is a table of contents, too: up to 1,000 characters at
  the beginning of six posts of RuneScape. `TidyPosts: false` = as before.
- An emoji that a page has next to a note or a heading stands before it, not alone above it
  (404media.co, itsfoss.com, theembeddedrustacean.com). `TidyPosts: false` = as before.
- The name of a box (a table with one column) stands above its text and is no item of a list with it:
  "• Picture of the day" in all entries of Wikimedia Commons. 13 entries of 4 of the 526 saved feeds.
  `TidyPosts: false` = as before.
- **A heading that only repeats a part of the title goes**: "**RUSTSEC-2026-0709**" under
  "RUSTSEC-2026-0709: Unsoundness in tao", "**Hotfix Deployment**" under "[Resolved] Hotfix
  Deployment". So do the three lines that NASA has above every Astronomy Picture of the Day. 46
  entries of 10 of the 526 saved feeds. `TidyPosts: false` = as before.
- A button that repeats the last link of the text above it goes: "[Apply to attend](a)" below "…
  [Apply to attend.](a)". `TidyPosts: false` = as before.
- `FullText`: "Listen to this essay", "18 minute listen" and "Animation by …" above an article are
  left out as "3 min read" is. `TidyPosts: false` = as before.
- A link to a game on Steam whose address has no name ("8_3" of a title in Japanese) is called "Steam
  store page", not "8 3 on Steam".
- **Lists typed with other signs look like all others**: "· Added", "・Fixed", "● New", "* Moved", "+
  More", "-[Link](…)" in the notes of Farlight 84, Palworld, The Sims 4, Lethal Company, FINAL FANTASY
  XIV and others stood beside lists with "• ". Two lines in a row with the same sign are a list; one
  alone is a footnote. 53 entries of 23 of the 526 saved feeds. `TidyPosts: false` = as before.
- **The name of a file is no link.** Chats make "lsposed.zip" and "README.md" lead to sites of these
  names, which anybody may own. The name stays, the link goes; a link to the file itself stays.
  `TidyPosts: false` = as before.
- Lists typed with longer dashes ("– Skrzydła Serafina: …" in Valve's notes in Polish) look like all
  others: three lines in a row, or two under a line that names them. What somebody says stays. 5
  entries of 3 of the 526 saved feeds. `TidyPosts: false` = as before.
- "The article X appeared first on Colossal." goes from the end of a post when it stands behind other
  sentences in one paragraph, too, and with it what the site says there each time. 9 of 10 entries of
  thisiscolossal.com. `TidyPosts: false` = as before.
- `FullText`: cards that lead to other articles of the site, a link around a picture, a title and a
  sentence, are left out: half of a post on a film of aeon.co, the author's name above the articles of
  therecord.media. 5 of 499 saved articles. `TidyPosts: false` = as before.
- **A post does not say its beginning twice.** NVIDIA's blog for developers has the excerpt of each
  article, cut off with "...", above its first paragraph in all 100 entries. `TidyPosts: false` = as
  before.
- A title that was escaped twice ("September in Servo: &lt;progress>, …") is shown as it was meant.
  `TidyPosts: false` = as before.
- An office is no author: uv, ruff and torch at PyPI showed "👤 hey" and "👤 packages" (from
  hey@astral.sh). "help", "support", "team", "dev", "maintainers" and others go as well, as "info" and
  "contact" did. Filters still read what the feed says.
- The feed of dealabs.com has "[Image]" where somebody copied a picture into a deal. It goes.
  `TidyPosts: false` = as before.
- A greeting that a site ran into its text has a line ("Ahoj Piraci,Marzą Wam się ferie"), and the large
  first letter of an article may be a small one: "i" above "Message generuje podgląd" is "iMessage".
  4 entries of 2 of the 526 saved feeds. `TidyPosts: false` = as before.
- **A post does not begin with whose its picture is**: "Obrazek wyróżniający: [ESA](…)" was the first
  line of all posts of AstroNET, "Image Credit: …" of some of Space Engineers. Captions of pictures go
  as well. 12 entries of 2 of the 526 saved feeds. `TidyPosts: false` = as before.
- `FullText`: the notes of AMD's RAID driver begin with 1,900 characters on what a warranty does not
  cover, and a post had room for nothing else. They go. `TidyPosts: false` = as before.
- **Links in OpenAI's release notes** that its help center writes without the site
  (`/en/articles/20001274`) were only their words: "Learn more about ChatGPT Voice." 14 in the last 60
  notes. The other adapters lose none (counted over the 526 saved feeds).
- **A post does not end with the name of its author**, which it shows below: "IgnisRBX" under Roblox's
  release notes. And a link that a forum shows as a card is there once: "[create.roblox.com](a)" above
  "[Introduced in version 751](a)". 14 entries of 2 of the 526 saved feeds. `TidyPosts: false` = as
  before.
- **Buttons and tools of a page are no part of a post** (`src/buttons.rs`): "[Subscribe now](…)" and
  "[Share](…)" between the paragraphs of newsletters at Substack, "[History](…) ⋅ [Edit](…) ⋅ [JSON
  (OSV)](…)" above every advisory of RustSec, the same notice in six other languages (Throne and
  Liberty). Only lines with nothing else in them; one tool or one language alone stays. 71 entries of
  6 of the 526 saved feeds. `TidyPosts: false` = as before.
- **Links to Steam in a row are links, not one broken address.** The store shows a card for every
  address in a post, and its feeds have nothing between them: five add-ons of Civilization VII were one
  link to `…/Crossroads_of_the_World_Collection/https://store.steampowered.com/app/3087430/…`, and
  `…/app/1623730/Palworld/We've` led nowhere. Now each has its line and its name ("Dwarf Fortress on
  Steam", "Steam store page", "Post on Steam", "Steam Community"), videos on YouTube, too; the address
  of another site gets its spaces. The card of the link right before it goes: "Watch the
  [trailer](…)" and "[YouTube video](…)" to the same. 106 entries of 56 of the 526 saved feeds; the
  addresses of 59 did not work. `TidyPosts: false` = as before.
- **Buttons in posts on Steam lead somewhere** (`src/addresses.rs`). A button is
  `[url=https://discord.gg/riskofrain2 style=pill]`, and the store's feeds make all of it the address:
  `https://discord.gg/riskofrain2%20style=pill` is no invitation. 114 links in 55 entries of 20 of the
  526 saved feeds, "Vote Now!", "See all games" and "Known Issues" among them. What only tells a site
  where its reader came from goes, too: `fbclid`, `snr` of Steam, `si` of YouTube, the `utm_source` of
  a newsletter or of a chat (`chatgpt.com`, 19 times). The marks by which an author earns stay: `tag`,
  `ref`, and every other `utm_source` (`swiatczytnikow.pl` in its links to bookshops, a sponsor's). The
  address of the entry itself stays as it is. `TidyPosts: false` = as before.
- **"23 posts - 16 participants" no longer ends a post.** Discourse writes it below every topic in the
  feeds of its forums; it is the state of the moment in which the topic was read, for a new one
  "1 post - 1 participant". 25 entries of Roblox's release notes among the 526 saved feeds. Only at the
  end, and only for the address of a topic (`/t/`). `TidyPosts: false` = as before.
- **An author called "Unknown" or "admin" is nobody** and is no longer shown: bevy.org has it on all
  of its 11 posts, WordPress as it was installed on some of others (naukawpolsce.pl,
  ciekawostkihistoryczne.pl). Filters still read what the feed says. `TidyPosts: false` = as before.
- **Lines in brackets above a text are headings** (`src/typed.rs`): "[ MAPS ]" in the notes of
  Counter-Strike 2, "[New Resonators]" (Wuthering Waves), "〓Update Schedule〓" (Genshin Impact),
  "▌Version Update Details" (Honkai: Star Rail) were a line like any other. Now they are bold with an
  empty line above, as the headings of all other posts; bars that only draw go. Three in a row are a
  list, and words that tell what a picture shows ("[Image of a trade company]") stay as they are. What
  a site's program should have replaced goes: "[contact-form-7]", "[SALE-7777]", "[REKLAMA]". 81
  entries of 15 of the 526 saved feeds. `TidyPosts: false` = as before.
- **`FullText` took the wrong text where many entries share a page.** Of the 69 newest entries in the
  live run's lists of game publishers, drivers and AI services, five got a text that was not theirs:
  a short note in the changelog of the Grok API became the whole page from its newest note on, the
  driver for Linux the license that NVIDIA asks to accept, an article of World of Tanks what stands
  at the foot of the page about trademarks. An entry that leads to a part of a page
  (`…/release-notes/29/#29102` of Docker) now gets that part. One whose page has the other versions,
  too, or no more than its feed, keeps its text, and the text of a page has to be about its entry.
  The feet of pages and questions about cookies are no articles. Pages of steamdb.info, to which the
  posts on Steam builds link and which does not want programs there, are never asked for, neither
  for a text nor for a picture. `TidyPosts: false` = as before, except the last.
- What NASA's sites have below every text, also in their feeds, is left out: the day, the editor, the
  subjects, other articles, and whom a journalist can call. A letter that a feed cut in two ("do grona
  dost�...") goes, and the name of a game on Steam has no double spaces ("Company of Heroes  Definitive
  Edition"). `TidyPosts: false` = as before.
- **Runs of very short lines share lines** (`src/short_lines.rs`): 91 names of banned players
  (NARAKA), "Steam store page" fifteen times in a sale, now `[Steam store page](a) · [2](b) · [3](c)`,
  and credits with three lines for each person ("**Camera**: Vitalii Makhnovets"). A video that Steam
  gives twice, as a player and as a link, is there once. Verses, questions and lists stay. 23 entries
  of 11 of the 526 saved feeds. `TidyPosts: false` = as before.
- **Tables in the posts of games on Steam are tables again** (`src/steam_tables.rs`). Steam's RSS has
  them as blocks in each other, so every cell was a line of its own: the schedule of a PUBG tournament
  took 174 lines, its rewards one line for each word. Now a row is a line, or a list where the cells
  are long: 70 entries of 21 games among the 526 saved feeds, 5,547 lines before and 3,479 now. Cards
  (a title and a text in each cell) and a frame around a text stay as they were. `TidyPosts: false` =
  as before.
- **Tables of a page name a column only where it fits, and take fewer lines.** Cells that span columns
  or rows (`colspan`, `rowspan`) moved all after them under the wrong name: "2017" for results of 2005
  in an article on file systems. A row with more or fewer cells than the first one gets no names. When
  the first column has no name of its own, each row begins with its first cell: "**Size** — Virtual
  Machines: Larger (GBs) · Containers: Smaller (MBs)". One long row no longer makes a list of lists of
  all others, and a table of more than eight columns has a line for each row. 9 entries of 7 of the
  526 saved feeds. `TidyPosts: false` = as before.
- **Smileys of the Pepper sites are emoji** (pepper.pl, mydealz.de, hotukdeals.com and the others):
  their feeds have "(y)", "(popcorn)" and "(party)" as they were typed, 24 in 1,517 posts. Codes
  without an emoji stay ("(nutella)"). `TidyPosts: false` = as before.
- **Lists typed with "- " look like all others** (`src/typed.rs`). Discord makes a list of its own of
  such lines, further to the right than the "• " of the same post, and also of what is no list: who
  signs a text ("– The Ghost Ship crew") and what somebody says ("– To ważne - dodał.") have a dash
  now. 151 entries of 52 of the 526 saved feeds. A bold text with a star too many or too few on one
  side ("**Same price at Amazon***", "*Contenu**") is bold, and so is a heading between single stars.
  `TidyPosts: false` = as before.
- **Sentences that a site runs into each other are lines again** (`src/run_on.rs`): "…za 5 529 PLN za
  osobę.Czekają na Was 31°C" at Wakacyjni Piraci, whose feed loses the line breaks (26 of 31 entries),
  and in 104 older ones of technotim.com. `http.Client` in an article on Go is a name, so one text
  does not decide: a fifth of the feed's entries must have such places, after many different words.
  No other of the 526 saved feeds has. `contentSnippet`, by which some entries are known, stays as it
  is. `TidyPosts: false` = as before.
- **Who wrote a quoted Reddit post is not one word with the rest**: Reddit's own code for it has no
  spaces around the links, "byu/Motu_motu iniOS27". `TidyPosts: false` = as before.
- **Captions next to a picture's `<figure>` are left out as those inside of it are** (chip.pl, NASA,
  rascal.pl, android.com.pl): a post began with "NASA/Frank Michaux", or had "Grafika reprezentatywna
  wygenerowana przez AI" between two paragraphs. Under a quote it names the author and stays. 26
  entries of 5 of the 526 saved feeds. `TidyPosts: false` = as before.
- **Powers, indexes and formulas can be read** (`src/formula.rs`). Discord and Telegram have no
  superscripts, so the 10²⁶ of an article was "1026", 2³¹ was "231" and the number of a footnote a
  part of its word ("proton1"). Digits, signs and single letters are small characters now: 10⁶, CO₂,
  proton¹. What has none is written as in any plain text: 2^N, d_model. A formula in MathML is a line
  of text (2^s/7), and one that KaTeX draws a second time is there once. Ordinals, titles and signs
  stay: 1st, Mme, KDE®. 10 of the 13,322 saved entries, from 8 of 526 feeds, and 2 of 388 saved
  articles, all read before and after. `TidyPosts: false` = as before.
- The channel form of the dashboard offers the third way of `FullText` ("Only for entries with little
  text"): `"short"` stood in "Other settings" only. "One message from" (`DigestFrom`) and its hint
  were in English on the Polish page; a test now looks for such texts in the form.
- **`MovedEntries`: a feed whose entries share one address could fall silent.** Entries of such a
  list (kernel.org's releases) are told by their guid. Once the shared address changed, the mark
  "this is the entry that was at …" went to every entry there, also to new ones at the next checks,
  and those then counted as sent. The mark now stays with its entry (same key and the same guid or
  title). Not in 3.1, which has no `MovedEntries`.
- Notes that have a key made by their parser (Overwatch's patch notes, OpenAI's release notes, the
  Gemini API's changelog) keep it. The first note of a day had another one, made from the day's
  address, until a second note was added to the day: the first then went out again. Histories with
  the old keys stay valid.
- **Commits have their whole title.** GitHub's feed cuts one at 70 characters, and since the message
  begins with it, the post read "… and the log says so Two sites changed their files …". The heading
  is now the first line of the message, and the text begins after it: 14 of the last 60 commits of
  this repository. `TidyPosts: false` = as before.
- **Small headings of an article are there** (`FullText`). `<h5>` and `<h6>` were left out: the names of
  the heroes in Overwatch's patch notes, the parts of Hytale's and of Lost Ark's. A small heading with
  another one right after it goes (an offer above the text), and so do the author as a link above the
  article and a list of the date, the time and the number of comments (BleepingComputer). Contents
  made of headings in links (Semafor) or of buttons (Electronic Arts) go as those made of lists did.
  Compared on 388 saved articles: 12 changed. `TidyPosts: false` = as before.
- **Tables of contents are left out of posts** (`src/contents.rs`). The one of corrode.dev has up to 30
  links to parts of the page and filled the whole post; android.com.pl's was a heading "Spis treści"
  with nothing under it, Gamers Nexus' says "AutoTOC". 33 entries of 8 of the 526 saved feeds. Lists
  without links under "Contents" stay: they tell what is in an update (The Division 2).
  `TidyPosts: false` = as before.
- **Articles end with their text** (`FullText`). A label whose list was left out stayed ("Read more
  about:" above the tags, "Więcej na Spider's Web:" above other articles), and so did the few lines
  "About the Author" at the very end (Game Developer). `TidyPosts: false` = as before.
- **A list of terms has a line for each** (`<dl>`): "**Reported:** December 21, 2026". RustSec's
  advisories were one line of names and values, longer than the post, so what the advisory says was cut
  off. 44 entries of 3 of the 526 saved feeds. `TidyPosts: false` = as before.
- A title that begins with 📰 (Linuxgram on Telegram) has it once, not twice.
- A list item that was typed with a bullet has one, not two ("• - 10.2 TFLOP/s", Chips and Cheese),
  and a heading's link to itself goes when it is named "permalink", too (Pluralistic).
  `TidyPosts: false` = as before.
- **Mails of a mailing list's archive are text, not code** (`FullText`, seclists.org and other
  archives made by MHonArc, `src/mail.rs`). Each part of a mail between two quotes became a code
  block of its own, and the list of the other mails of the thread was in the text, too. Now quotes
  are quotes and paragraphs are one line each: the breaks at 70 or 120 characters are gone. Each
  paragraph is measured on its own, since a mail quotes others written in a wider window (also in
  commit messages). The PGP signature and the lines that the list adds to every mail are left out.
  57 mails of six lists read before and after. `TidyPosts: false` = as before.
- **JSON feeds were posted as one line of 500 characters**, without links, paragraphs, lists and
  mostly without a picture. Now their text goes the way of every other feed's, the first picture in
  it is the post's when the entry names none, and the files of an entry count as in RSS (a video
  plays, an audio file is a link). 16 JSON feeds with 397 entries: 368 have a whole text (none had),
  108 a picture (18 had); snippets and identities are the same.
- `MovedEntries` knows the entries of a list that is written in another way now: it lost its dates
  or has some for the first time, with other addresses or keys. The same title and text are enough
  then. Without it, 30 old entries of the Gemini API's changelog went out again.
- **The changelogs of the OpenAI API and the Gemini API were read wrongly** since both sites changed
  their files (between 18 and 22 December). OpenAI's now begins with cards ("What's new": the same
  news without a date, reworded every few days) and has its changelog one heading deeper: XFeeder
  posted the 15 cards and none of the changes. Google writes its ids as `{#12-18-2026}`: the entries
  had no date and a link to nowhere. Headings are now read by what they say. Checked against today's
  files (24 December): 30 entries of each with their dates. A feed that had only the cards gets the
  changes it missed.
- The posts of these changelogs show links, lists and code like any other: they had Markdown as it
  stands in the file, with a "- " before the text and a line break every 80 characters
  (`markdown::document`). `TidyPosts: false` = as before.
- Deals of Pepper, hotukdeals, dealabs and mydealz no longer have lines like
  `[shortcode id="5877328"/]`, where a picture or a video stood (10 of 1,050 deals of a day).
- **A shortened post no longer ends with the bracket of a link** ("in the [Prompting Claude…"), a
  backtick or `**` whose other half was cut off: 13 of 4,583 shortened posts of the saved feeds. A
  spoiler that is cut stays hidden. `TidyPosts: false` = as before.
- **Links in Discord posts showed backslashes** ("j\_asava", "Starship \| Flight 16"). In the text of
  a link Discord takes no escapes, and a text with an address in it (`www.mesa3d.org`) makes no link
  at all, so the reader saw the brackets and the address. A sign that formats nothing now stands
  there as it is, one that would is replaced by one that looks like it, and an address loses its
  `www.` or `https://`. Found in the code of SteamDB's author for GitHub posts. In 11,481 texts of
  526 feeds 139 had such a link. `TidyPosts: false` = as before.
- **Feeds whose texts are written as elements, not escaped, have their texts** (Atom's
  `type="xhtml"`): every activity feed of GitLab (gitlab.com, gitlab.gnome.org, KDE, Debian), planets
  and some blogs posted a title and nothing else. The same for a description whose author forgot to
  escape it. And Atom with a prefix on every name (`<ns0:feed>`, as Python's ElementTree writes it) had
  no entries at all. Checked by writing 447 saved feeds in 17 other ways that mean the same, with
  prefixes, comments, other quotes, line ends, numeric entities, CDATA in pieces, fields in another
  order, 8,272 texts as elements: their entries and texts are the same as before, and so are the
  identities, but for relative addresses with spaces around them.
- Blogs on wordpress.com showed their author's avatar with every post, though the feed lists the
  post's own picture after it. An avatar is taken only when there is no picture, in the feed's
  fields or in the text.
- Every post of Slashdot had Twitter's icon as its picture: the first one in the text belongs to a
  share button. Pictures in a link to a share button, "Get it on Flathub" and the like, a site's
  favicon and avatars are not taken from a text any more.
- **Posts of Mastodon and micro.blog are not all called "No title" any more**: a post without a title
  has its first line that says something as its heading (not only hashtags, an address or a date),
  as Bluesky's and Telegram's have, and the text does not repeat it. One without text is
  "mastodon.social: picture". Its identity stays (link or guid).
- A Mastodon post says whose it is, "👤 @Mastodon@mastodon.social": the feed of an account or of a
  hashtag (`/tags/rust.rss`) does not, but the address of the post does.
- A heading that the text says again is there once: posts whose title is only the start of the text,
  cut off ("As an em-dash (and parenthetical and footnoting and…", 43 of 60 of kottke.org) are the
  text alone, and a title that the text repeats with links in it has those links.
- Pictures and videos that Cursor's changelog escapes twice (`<p>&lt;img src=…&gt;</p>`) are in its
  posts: 17 of its 50 entries get a picture by that and 4 a video. An entry whose elements name a
  YouTube video (Steam Deck HQ) has its still.
- A picture whose address has a fragment (`…/1.png#center`) is in the post: Discord takes such an
  address and loads nothing.
- The clock of Ghost's video player ("0:00", "/1:08") is no text of a post any more (It's FOSS, 404
  Media, watchTowr).
- Videos and sounds in a post are a link in its place, "[Video](…)", as embedded YouTube players
  are. Until now nothing was left of a `<video>`: "In early 1994, this was 3D graphics for the home."
  (Dolphin) under a video nobody was told of. 170 of 11,970 saved entries in 25 feeds have them.
- An article with the category `discord` (Mozilla Hacks has them) was posted as "New message from
  **Ann**", without its title. Only messages of a Discord source are posted so now. Neither does
  "youtube.com" somewhere in an article's address make it a video any more.
- An Atom feed with "youtu" anywhere in its address (The Verge's `/rss/youtube/index.xml`, a blog's
  `/tag/youtube/feed/atom/`, `r/youtube`) was read as one of YouTube's: its entries had no text, no
  picture and no categories, and where an entry has several links, the address of the feed for a
  link. Only YouTube's own feeds are read so now, and those of a relay that have videos in them.
  What was posted is known: nothing comes again (tried with three older versions).
- Entries of an RSS 1.0 feed (Slashdot, Hatena, GIGAZINE, FreshPorts) have categories: its
  `<dc:subject>`, for `Filters` and `{categories}`.
- Posts of blog.google with two authors were by "[object Object],[object Object]". Several authors
  have a space between them ("Patrick Day, Allie Funk"), and of the seventeen names over a paper in
  Nature the first three are shown, "+14" for the others (`TidyPosts`; the entry and `Filters` keep
  what the feed says).
- An address on a line of its own (`<link>⏎ https://… ⏎</link>`) was not recognised in the text, so a
  "Read more" to the post itself stayed. It is written without the spaces now; the identity never
  had them. And code blocks of feeds with Windows line ends have no stray characters.
- A code block (`<pre>`) in a heading, a link or a cell of a table was lost: a placeholder and a
  number stood in its place. A heading that is only code is a code block now, elsewhere it is code
  inside the line, 200 characters at most.
- Overwatch's patch notes ended in "Top of post" and linked to the page instead of the patch, since
  its page has a button there now. (Seen on 23.12.2026; the entries' identities stay.)
- A date could stop the whole worker: "Sat, 31 Dec 262142 23:59:59 HST" is past the last moment that
  can be calculated with, the program ended there, and started again it met the same feed. Such a
  date is none now. Found by nine million random dates.
- An entry whose address has a slip in it (`https:/example.com/post`, a control character in front)
  was never posted: a browser opens such a link, Discord refuses the button or the picture and with
  it the whole post, at every check again. It is sent the way a browser writes it; the entry's
  identity stays. A digest on Telegram with a link of a thousand `&` was cut inside the link and
  refused, too: that title goes without its link. These and the code blocks were found by breaking
  517 saved feeds at random and checking every message against Discord's and Telegram's rules
  (1.5 million broken feeds, 4.7 million entries; none of them made a parser panic or hang). The
  tests do a small part of that at every run (`src/broken_tests.rs`).
- A worker started right after another one was killed could stop with "another XFeeder worker is
  already using …": the system may close the files of a killed process a moment after it is gone. It
  waits up to two seconds for the lock now. Found by a test that kills the worker at random (once in
  1,800 starts).
- Logs and the dashboard masked `author=` and `keyword=` in a feed's address as if they were
  secrets (they contain "auth" and "key").
- Two of Epic's mystery games at once (a placeholder for today's and for tomorrow's) would have got
  other identities than one alone has, and the first would have been posted again.
- A game that Epic or Steam gave away a second time was never posted again: it is known by its store
  page, and that stays the same. After 30 days or more it is now a new entry. When it was free before
  is read from the history (the offers' days stand there next to the links), so nothing has to be
  noted anew and nothing is posted twice after the update; an offer that is moved or made longer stays
  the one it was.
- **A full disk no longer posts the same entry at every start, and a crash no longer repeats one**
  (`Settings.SendJournal`, on by default; `false` = as before; also in 3.0 and 3.1). An entry
  counts as sent once `cache.json` says so, which is written after the post. With a full disk that
  failed, XFeeder stopped, systemd started it again five seconds later, and the entry went out
  again, for as long as the disk was full. The same once after a `kill -9` or a power cut in the
  middle of a post. What goes out is now noted first (`cache.sending.json`); a note left behind
  counts like a post nobody confirmed (`RetryUnconfirmed`), and without a note nothing is posted.
  Tested with a full 1.4 MB disk (four starts: 4 posts of one entry before, 1 now) and with 24
  `kill -9` in the middle of posts (75 entries: none twice, none missing).
- **Channels keep their history when config.json is rearranged** (3.1 did this only for a list
  channel edited in its place). After a group or a named channel was renamed, or list channels
  were moved to another group, swapped and edited, merged or split, every feed started anew:
  entries that came in since the last check were marked as seen (lost), and with `FirstRunSend`
  the newest entry of every feed was posted again. A channel that reads the same feeds and posts
  to the same places is now the same channel under any name, and any other one without a history
  takes over what the last config's channels had for its feeds. Of 30 such edits, each with new
  entries arriving at the same time, 16 lost or repeated entries before, now none. That includes
  the rare ones:
  - two channels that exchange their names, or one that gets a name used long ago: it went on
    with the history found under that name;
  - two channels with one feed in common, both edited at once: what one had posted counted as
    sent in the other.

  A test that edits, adds, breaks and shuffles everything by chance (feeds, config, stores,
  Discord's answers, `kill -9`; 40 runs of 30 steps) finds no entry posted twice any more and
  none lost but the one a kill leaves unconfirmed. In a running worker also:
  - an edit that was undone lost the history (the old key was gone);
  - with `MaxConcurrentChannels` above 1, a channel edited while it was posting started under
    its new key at once, and both posted the rest (6 of 20 entries twice in the test). The new
    one waits for the old one's check to end.
- **A corrected address keeps the feed's history** (also in 3.0 and 3.1). The log says "… has moved
  permanently to …: put the new address in config.json", which was a new feed then: an entry that
  came in since the last check was lost, and with `FirstRunSend` the newest one was posted again. In
  the live run 30 of 666 feeds had that line. A feed whose old address led to the new one, or
  that differs from it only in `http`, `www.` or the last slash, now goes on where it was.
- **A page whose feed gets a new address keeps its history.** With a site's address in `RSS` the
  history belongs to the feed the page leads to. When that moved (`/feed/` → `/rss.xml`) the feed
  started anew: an entry that came in meanwhile was lost, with `FirstRunSend` the newest was posted
  again, and a site that names now one, now the other address posted everything twice. The list now
  moves along when at least half of the new feed's entries are in it; otherwise it is another feed
  of the site and starts anew, as before.
- **A damaged `cache.feeds.json` no longer stops the worker** (also in 3.0 and 3.1). The file
  holds only what saves downloads and is documented as safe to delete, but one that could not be
  read ended every start, and so did deleting it while the copy (`….corrupt-<sha256>`) was still
  there. It is still copied, and the worker starts without it. A failed write of it (a disk with
  room for `cache.json` but not for this file) is logged and tried again instead of ending the
  worker, which systemd then started again every few seconds.
- **The first entry of a feed that was empty is posted** (also in 3.0 and 3.1). A new blog, a
  repository without releases, a list of outages with none: the first check found nothing to
  remember, so the feed's very first entry was taken for its old ones and marked as seen. The check
  of an empty feed is now remembered with its time. Entries from more than 36 hours before it, or
  more than five without a date at once, still count as seen: then the feed had only failed to
  list them. An empty JSON list is an empty feed now, too, not "No data from feed".
- **A `config.json` that cannot be read says what to do**: "trailing comma at line 7 column 3: delete
  the comma before the } or ]", also for comments, single and typographic quotes, a missing comma,
  quote or bracket, a single backslash. A running worker said so every two seconds for as long as
  the file was broken, now once, and it says when it has loaded a changed one. A file that begins
  with a byte order mark (Windows' Notepad) is read; `.env` also takes `export NAME=value`, which was
  skipped without a word.
- **A log that cannot be written no longer ends the worker** (also in 3.0 and 3.1). With the log on
  a full disk (`>> xfeeder.log`, systemd's `StandardOutput=append:`), or when the program that read
  it was gone (`xfeeder | tee`, a closed terminal), the next log line aborted XFeeder: Rust's
  `println!` panics when its output fails. Lines that cannot be written are now dropped.
- **A clock that is set back no longer stops the checks** (also in 3.0 and 3.1). When the machine's
  clock ran ahead and was put right (a Raspberry Pi without a battery, a restored virtual machine),
  every channel's next check stayed at its old time: with the clock an hour ahead nothing was read
  for that hour. The next checks now move along with the clock, and so does the time until which a
  failing feed is left alone. In the test six of six entries were posted 63 s after the change, before
  none in 200 s.
- **When Discord asks for a long pause, it gets one** (also in 3.0 and 3.1). `Retry-After: 3600`,
  what its firewall answers to a machine that has asked too much, was read as 3.6 seconds, and any
  wait was cut to 15. Every waiting entry of every channel then asked four times, which is what
  such a ban counts. In a test with two channels and 18 entries: 72 requests in 203 s, now one,
  and nothing more until the hour is over; up to a minute is waited out at once (a limit of 40 s:
  19 requests instead of 21). The entries stay in the queue, are posted once afterwards, and the
  log says how many minutes are left. Telegram (over 60 s), Slack, Mattermost and JSON webhooks
  (over 30 s) are left alone until a later check, too.
- Feeds whose entries have little to tell them apart (also in 3.1): where all have the same link
  and the same guid, the oldest one listed was posted (again) at the check after a new one;
  and in a feed that had a single entry without a link at the first check, the next new entry was
  marked as seen instead of posted. The first check's log line now counts entries; it counted
  their ids, twice as many in most feeds.
- **A site's address in `RSS` could post entries twice** (also in 3.0 and 3.1). XFeeder follows
  such a page to the feed it names and keeps that feed's history; when the page itself then
  failed (a timeout, a 503), the saved entries were compared with the history of the page's own
  address, where none of them had ever been sent, and everything posted since its first failure
  went out again. The same for a YouTube `@name` page that failed after a restart. Entries are
  now saved with the feed they came from.
- **A feed taken out of `config.json` is no longer listed among the feeds with problems** (also in 3.0
  and 3.1). The dashboard listed every feed `cache.feeds.json` had, and it kept all of them for ever: a
  dead feed that was removed for being dead stayed on the overview. What is saved of a feed that is in
  no channel now goes after 30 days; its history in `cache.json` stays, so that nothing is posted
  again if it comes back.
- A post cut inside a code block ends the block. Without its end Discord showed three backticks and
  the code as plain text (Arch Linux's advisories, developer.chrome.com).
- Posts from Steam's store RSS (`/feeds/news/app/…`) no longer show parts of their BBCode: the store
  writes a post as HTML there, but leaves the tags it does not know (`[h5]`, `[c]`, `[color=#33FFDD]`,
  `[expand type=details]`) and now and then a whole post, and turns the address inside of a `[url=…]`
  into a link of its own. 77 of 2,035 posts of 205 games. A backslash, which Steam writes twice, is
  one again, in the events JSON too: `C:\Program Files (x86)\Steam`.
- A request that failed says why: "error following redirect for url (…): too many redirects", "error
  sending request for url (…): connection closed before message completed". The cause was left out.
- Small things in post texts: a table's own colons ("**Version:**: 7.4", kernel.org), HTML in an
  author's name ("Adam Harvey &#38; Walter Pearce"), and two headings with nothing under them
  before the "…" of a cut text.
- **`--check-config` says what the worker will not execute.** It answered `"channels": 0,
  "warnings": []` to a config whose channel stands next to the groups instead of in one; the
  worker itself and the dashboard did warn. It now lists the same problems as the dashboard, and
  says that there is no channel. A channel written where a group belongs
  (`"news": { "RSS": […], "Webhook": "…" }`) is named as that, instead of "RSS: missing delivery
  target" and "Webhook: missing delivery target".
- **With `Proxy` on, services on this machine were asked through the proxy** and could not be
  reached: a `JsonWebhook` to n8n or Home Assistant, a Mattermost or an RSSHub next to the worker.
  `localhost`, `127.0.0.0/8` and `::1` are now asked directly.
- Links on a page start from where the page is. When an entry's link was a redirect (FeedBurner,
  go.theregister.com, a newsletter's tracker) the relative links and images of its article
  (`FullText`, `OgImage`) were resolved against the redirecting address; and a feed named with a
  relative address on a page that was itself redirected (`/blog` → `/blog/`) was looked for in
  the wrong place: it is now asked for in both, the old one first, so a feed that was found
  before keeps its address and with it its history. `<base href>` counts now too (3 of 97
  article pages have one).
- Article pages and pictures are read only as far as needed. `FullText`, `OgImage` and the image
  check asked for a `Range`; some servers cut the packed answer, which cannot be unpacked then
  (space.com's live page had no picture), others ignore it and sent the whole page or picture.
  Reading now stops after the first 1 MB, 256 KB and 1 KB. Three entries of 105 sites with these
  settings: 25.5 -> 19.4 MB received, one picture more, the same texts.
- **`FullText` finds the article, and only the article.** Read on 97 real pages of 97 sites; 47
  texts changed:
  - an article cut into sections next to one another is taken whole (Discord's blog began in the
    middle, Fall Guys gave one section of four), a post that quotes is not only its quote
    (kottke.org), a teaser in `<article>` is not the article (kwantowo.pl), and a forum topic on
    Discourse is its first post, not the longest answer (Roblox's release notes);
  - menus, breadcrumbs, tags, tables of contents, share buttons, "Read also" lines, author boxes,
    comments, hidden blocks, captions, labels of advertisements, requests to subscribe, whose
    picture it is and lists of other articles at the end are left out: known by where their links
    lead (Bluesky, Threads and others get shares, too), by the block's name (`post-tags`,
    `related-posts`, `SocialSharing_items__x1`) or by what they hide, never the greater part of a
    text. They were up to a third of a post (space24.pl, xgp.pl). `TidyPosts: false` keeps them;
  - pages without paragraphs that hand the text to search engines (`articleBody`): Onet and
    Komputer Świat had none. Not where the page says that the article is paid;
  - a picture's `<noscript>` copy stood in the post as raw `<img …>`.

  A page takes 3.1 ms of CPU instead of 2.7. And on 236 pages of as many other sites, where 58
  texts of both sets changed:
  - what stands around the title is left out: labels above it ("Hardware", "New"), the date, the
    author and the reading time under it ("Published on 2026-12-21, 5320 words, 20 minutes to
    read"), also as a list or a heading. The dates of several versions in one article stay;
  - what a site says in all its articles ("If you enjoyed this article, check out …"), from the
    second one that is read on: the paragraphs of its last two pages are remembered as hashes;
  - lists under "Related stories", "Czytaj także" and the like, requests to follow the site on
    social networks or in Google News, and what stands in the place of an article for subscribers;
  - section headings that are `<h1>` were missing;
  - an article without paragraphs is read all the same (FINAL FANTASY XIV's Lodestone gave the
    trademarks at the page's foot instead, DistroWatch nothing), and so is a question on Hacker
    News; comments are never taken for the article (kottke.org), nor is a footer with a script in
    it (rustfoundation.org had no text);
  - a page longer than the 1 MB that is read ended within a word (PC Gamer's "Steam a").

  0.3 ms more per page.
- A line that is only bold is a heading in the post also when something else formats it:
  `<strong><span>…</span></strong>`, `<b><u>…</u></b>`, `<strong class="x">`, a break or an invisible
  character at its end (discord.com's blog, Import AI, MIT's Download, The Funcom sale notes).
  129 of 13,309 entries of 15 sites; nothing else in the texts changed.
- **A list ends where it ends in the post**: a list whose last item is one word, or only an icon,
  swallowed the paragraph or heading after it ("• Duplicate Automated status updates are…",
  "• Concrete Voice over"), and a heading next to a list or inside a `<div>` was not bold. On 529
  saved feeds (13,309 entries) it changes 67 texts of 15 sites, no identity.
- HTML entities by name are all decoded. Post texts knew 26 of the 2,125: `Caf&eacute;`, `&rarr;`
  and `4&pi;` stood there as written (7 of 529 feeds). The feeds' XML used quick-xml's table, which
  is wrong for 444 names in 0.41.0: `&pi;` gives `<`, and `&lstrok;`, `&eogon;`, `&sacute;`,
  `&zdot;` and every other letter from U+0100 to U+0FFF a control character. Both now ask the HTML
  parser, which has the standard's table (all 2,125 names compared), each name once: 1.5 µs. The
  program is 36 KB smaller without the other table.
- Authors are shown as names. RSS asks for `mail@site.example (Name)`, some feeds put the name on
  three lines: posts said `👤 jeff@site.example (Jeff Geerling)`. Filters read what the feed says,
  as before.
- Feeds of Drupal sites. Their text began with the title, the author and the date in one word
  ("…Cable Managementjimmy_thang December 15, 2026"): left out. A site with two addresses posted
  everything again when it answered with the other one (naukawpolsce.pl and scienceinpoland.pl,
  within minutes on 23.12.2026): links and guids name the site, so Drupal's number in the guid
  (`116533 at https://…`) now counts too, unless a feed collects several sites.
- Atom summaries that are HTML but do not say so (Our World in Data) are read as HTML: posts showed
  the tags, and no picture.
- A relative picture address starts from the post's page, not from the feed (feeds.kottke.org, a
  blog that moved); where the two differ both are tried before the post goes out. A line break
  inside a picture's address is no part of it. An author's face (`github.com/name.png`,
  `/avatar.jpeg`) is shown small, or not taken at all when it stands next to a byline.
- A firewall's check answered with HTTP 202 is no page: Amazon's, SiteGround's and JDM Shield's.
  The feed had "no entries"; now it says why, and the browser takes over where Scrapling is set up.
- **Posts Discord refused were tried again at every check and never arrived.** Tried on the real
  API on 22.12.2026, it answers 400 or 413 to the whole post when
  - the address of a picture or button has a space, a host without a dot or with `_`, a name
    that starts or ends with `-` (`name-.tumblr.com`): spaces are now encoded, a picture with such
    an address is left out, a button becomes a link in the text;
  - a button's address is longer than 512 characters (Google News, tracking links; a picture's
    may have 2048): the link is in the text instead;
  - the message is larger than 10 KB, addresses included. 4000 characters are, when each takes
    three bytes as in Chinese, Japanese and Korean: the pictures lose their descriptions, then
    the text is cut at a line. The quiet hours digest is split sooner.

  What Discord refuses for any other reason is sent once more as its text only.
- A feed that is broken once no longer posts its entries again. When a feed was not well-formed
  XML (cut off, a PHP warning, a bare `&` in one title), patterns picked every entry's fields out
  of the text and gave some another link than the XML parsers do: SteamDB's kept `&amp;` and its
  tracking parameters, FFXIV's was its picture's, so all of them looked new. Now each entry is read
  on its own by the usual parsers, a broken one after putting its whole elements together again
  (`parsers::parse_rss`). Six kinds of damage to 43 saved feeds, 3,195 entries: all keep their
  identity, text, picture and categories. One random wound in each of 1,720 copies: 92 of 64,743
  entries with another identity (the wound was in their link), 192 of 44,613 before. A feed that
  is always broken keeps its history: an entry known by its old link is not sent again.
- **A feed could stop the worker.** serde_json before 1.0.157 read a JSON text nested as
  `{"$serde_json::private::RawValue": "…"}` layer by layer past its depth limit
  ([RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html), published
  6.12.2026), and every JSON feed, page and API answer goes through it: a 453 KB body with 200
  layers ended the static release binary (segmentation fault), and would again after each
  restart. Checked with the payload from the advisory as a feed body: the test aborted before
  the update and passes now. 3.1 is affected too. Also `url` 2.5.9 (RUSTSEC-2026-0592,
  `Url::origin()` on nested `blob:` addresses; XFeeder asks for the origin of `http(s)`
  addresses only).
- Dates that were wrong: `02:30 PM` was read as 02:30 ("PM" passed for a time zone), `Dec 2026`
  and a version `26.12.1` as days of the year 26, and the ways programs write "no date" as dates
  (`0001-01-01`, seen in Star Citizen's status feed; 1900; 1.1.1970; year 9999). They have the
  right date now, or none.
- **A post could come twice when its answer was lost.** A post Discord, Telegram, Slack, Mattermost
  or a JSON webhook took but did not answer in time (15 s; Telegram fetches a picture before it
  answers, an n8n workflow may run longer), a connection that broke off after the request, and a
  post cut off by a restart were all taken for failures and sent again at the next check. Now a
  post waits 60 s for its answer, and one without an answer counts as sent: an error in the log,
  nothing more to that destination in this check. A post that certainly did not arrive (no
  connection, an error status) is tried again as before; an answer that breaks off after "200 OK"
  is a success; an edit is asked once more. After SIGTERM no new post starts, and one on its way
  gets `shutdownGraceMs` to be answered, also with `--once`.
  `Settings.RetryUnconfirmed: true` = post it again, as up to 3.1. Checked against local servers
  that take a post and close without an answer: 2 new entries, 3 checks, 2 posts (6 before);
  and with SIGTERM during a post whose answer took 8 s: that entry came twice before, once now,
  and nothing is missing after the restart. With 1 s answers the worker stops in 0.3 s (4.5 s).
- A feed in UTF-16 without a byte order mark was read as text full of zero bytes and gave no
  entries; its first bytes say what it is (XML 1.0, appendix F).
- `FullText` read article pages without the nesting check every other page gets, and their
  addresses come from feed content: 40,000 nested `<div>` (195 KB) took 5.0 s of a worker thread
  and twice as many five times that, 60,000 short paragraphs (469 KB) 2.0 s. Such nesting is
  refused at once now (also by the Overwatch, AMD and Help Center readers), 120,000 paragraphs
  take 0.1 s, and a server that ignores `Range` no longer gets up to 16 MB parsed, only the
  first 1 MB. Lists in the article keep their numbers and nesting, and an item whose text is in
  a paragraph (`<li><p>…`) stays on the line of its bullet.
- Editing a sent post could lose parts of it. `xfeeder rerender` and SteamMerge dropped the other
  pictures of a Bluesky post (the gallery's addresses were not kept in `sent.json`), a SteamMerge
  edit put a channel with a `Template` back to the usual layout, and **Rebuild** in the dashboard
  did too. `rerender` and **Rebuild** also ignored `Settings.PostText` and the `Proxy`, and cut
  a `PostText.Length` over 1500 to 1500. All of them use one function now, and posts of
  Discord messages are left alone (they would lose their pictures and reply line). A test checks
  that every field the layouts read is kept.
- Quiet hours digest: when no feed could be read as the window ended (no network), the digest was
  used up and the night's entries went out one by one at the next check; it now waits for that
  check. A link with a bracket (`…/Foo_(bar)`) ended the digest's Discord link early, and one of
  thousands of characters could be cut inside the Telegram message's HTML, which Telegram
  refuses: brackets are encoded, a link over 1000 characters is left out. `{link}` in
  `Template.Discord` is encoded the same way, so `[{title}]({link})` keeps its address. A
  digest records an entry's guid next to its link in the same write, like the usual delivery.
- Quiet hours: "Quiet hours: … is checked again at 07:00" was logged on every pass of the queue
  (every 30 s, about 960 lines a night for each channel), because the shorter-interval rule moved
  the held check back each time and it was held again. Logged once per window now. A channel whose
  interval jumps over the window (`TimeChecker` 720) never got its `Digest`; the first check after
  the window sends it now. "Check now" pressed while the channel was running let its next
  automatic check ignore quiet hours once. A `UtcOffset` with letters outside ASCII (`+1é2`)
  ended the program while reading the config; it is reported as not valid.
- A channel with both `Template.Telegram` and `Telegram.LongPosts` showed its long posts in the
  long layout and only the short ones in its template. The template goes first now; the long
  layout stays for a template that gives no text.
- A Telegram rate limit (429; about 20 messages a minute to one group) is waited out as Telegram
  asks, up to 60 s and 3 times for each message, like Discord's. Before, the entry failed and
  waited for the next check while the rest of the run was sent into the same limit, and in a long
  post or a digest the messages after the first were lost. A longer wait is still left to the
  next check. Checked against a local Bot API.
- Long Telegram posts (`Telegram.LongPosts`) showed spoilers openly: `||…||` and `~~…~~` from the
  post text went out as those characters. They are `<tg-spoiler>` and `<s>` now, and bold around
  a link or inside one is bold (a heading that is a link showed `[text](address)`). A line longer
  than one message could come before the lines above it, and was sometimes cut inside `&amp;`,
  which Telegram refuses; it is cut between characters and stays in its place.
- `Template.Telegram` with HTML that Telegram cannot read (a tag that is not closed, `<br>`, a bare
  `<`) stopped every entry of the channel's Telegram: "can't parse entities" came back on every
  try, so nothing was ever delivered. The entry now goes out in the usual layout, with one
  warning per template, and `--check-config` names the problem. A line left out because its
  placeholders are empty also took its tags along (`<blockquote>{text}\n{author}</blockquote>` for
  an entry without an author): the tags other lines need stay. Checked against a local Bot API.
- hyper 1.13.1 (from 1.12.0), hyper-util 0.1.22 and h2 0.4.21: a request handed to a pooled
  connection at the moment the server closed it could wait without an end
  ([hyper#4202](https://github.com/hyperium/hyper/issues/4202), the HTTP/2 case in #4242). In
  XFeeder the read timeout (`NetworkSpeed.idleTimeoutMs`) ended it, so it cost time and a retry,
  not the worker.
- `xfeeder preview --json` with `Proxy.Enabled` printed the log line "Proxy enabled: …" on
  standard output before the JSON, so the output could not be read as JSON. The preview now
  turns its logs off before the network setup.
- Channel `Slack` and `Mattermost` written as objects (`{ "Webhook", "Username", … }`) were
  reported as "Unsupported configuration section … is not executed" although they work. The
  channel keys XFeeder reads are now one list for both checks.
- Undated entries of one feed now get one check time for the whole parse instead of the
  moment each was read. Two undated posts that share a link and a guid but differ in title or
  text are told apart by which is older, and that came down to whether they were read in the
  same millisecond: now and then the other one kept the plain identity, and a post could go
  out again. The last in the feed (the oldest) keeps it, as intended. Sending order of an
  undated backlog follows the feed the same way every time (oldest first), instead of
  mostly so. Three preview runs over the 106 corpus feeds are now identical.
- Epic's holiday mystery games were never posted: they have no price (`originalPrice` 0), and
  every offer without a price was taken for a free-to-play game. An offer of the free-games vault
  (`freegames/vaulted`, `urlSlug` `…-mysterygameN-…`) is now read: the revealed game as `Free
  now` with its store page, the next one as `Upcoming` with the category `Mystery` while it is a
  placeholder. On 17.12.2026 Epic's answer held only such offers, so the feed was empty. Every
  placeholder links to the free-games page, so a placeholder is identified by its offer and
  start instead (`epic:<id>:<start>:upcoming`): by its link, the second day's placeholder
  ("Mystery Game 4" on 18.12) looked already sent. A revealed game keeps its offer id (checked
  18.12: "Mystery Game 3" became PlateUp! with the same id) and is posted under its store page.
- A delivery-history save that had to wait for the write before it wrote the history it had
  read before waiting. With two channels sending at once, a newer send could drop out of
  `cache.json` until the next save, and a crash in between meant a repost. Each save now
  reads the history once it may write (`src/state.rs`).
- **A day is shown as a day.** A feed that knows only the day of an entry says midnight, UTC: posts
  had "19 December 2026 01:00" in Poland and "18 December 2026 19:00" in New York. Now "19 December
  2026", the same day from Hawaii to New Zealand, on Telegram too. 3,134 of the 13,277 dates of the
  saved feeds, in 50 of 526 (OpenAI, Claude, GNOME, Mesa, Bevy, Minecraft). The end of an offer keeps
  its hour. `TidyPosts: false` = as before.

## 3.1 - Tracker Update (2026-11-28)

XFeeder 3.1 follows game updates the way patch trackers do: Steam builds and branches straight
from Steam (`steampics://`, with an optional Steam account and a live mode), Steam news sorted
into patches, betas and news, and posts that read like the original (headings, tables, lists,
code, quotes, spoilers, links). It also runs in Docker, never posts an entry twice in the cases
found in review, and keeps feed content from reaching internal addresses.

Upgrading from 3.0: replace the binary and restart; `config.json`, `.env`, `cache.json` and the
feed state are read as they are, and no setting has to change. Checked on 278 production feeds:
delivery identities stay the same, so nothing old is posted again. One exception is intended: a
post whose identity was shared with an older one (OpenAI "retell-ai", 27.10) was never sent, and
is sent once after the upgrade. New settings are off or keep the previous behaviour unless noted
below; `config.json.example` shows `PostText` and a Steam patches channel with a `Ping`.

### Added
- README (EN/PL): how "never posts twice" and the Cloudflare handling work, with examples
  and limits.
- Dashboard overview (translated to Polish too): a "Steam builds (steampics://)" section with the state (live + SteamCMD, SteamCMD only, error), with the number of games, how
  many are read with the Steam account, games Steam shows no depots for, the last SteamCMD run
  and error, a failed login's anonymous pause and live mode's connection. The worker saves this
  as `status` in `steam_pics.json`.
- Live mode for `steampics://` (`Settings.SteamPics.Live`, build feature `live-pics`, off by
  default and not in release packages): an anonymous Steam connection (steam-vent 0.5.0) asks
  every ~10 s for changed apps and wakes the SteamCMD run and the channels of a configured app
  at once, at most every `LiveMinSeconds` (120). SteamCMD still reads and compares, so it can
  only make posts sooner, not different; reconnects with a growing pause.
- Docker, next to the plain binary ([docs/docker.md](docs/docker.md)): `docker/Dockerfile`
  builds three images, `slim` (the static binary on distroless, ~17 MB), `scrapling` (+ Python,
  Scrapling and Chromium) and `full` (+ SteamCMD, amd64 only), all as UID 65532 with state in
  `/data`. `compose.yaml` runs the worker and, with `--profile dashboard`, the dashboard on
  `127.0.0.1:3000` with worker control off. `.github/workflows/docker.yml` (run by hand) pushes
  them to ghcr.io for a release. `build.rs` takes the commit from `XFEEDER_GIT_COMMIT` when
  there is no `.git`.
- Only one worker per `cache.json`: the worker holds an exclusive lock on `cache.json.lock`
  (also across containers sharing the directory), and a second one exits with "another XFeeder
  worker is already using …". `--dry-run` does not lock. `XFEEDER_DASHBOARD_WORKER_CONTROL=off`
  turns off the dashboard's Start/Stop/Restart for a worker run as its own service or container.
- `Settings.SteamPics.Login`: read `steampics://` games with a Steam account (for games whose
  depots anonymous Steam hides, like Deadlock). Only the account name is configured
  (`${STEAMCMD_LOGIN}`); the session comes from one manual `steamcmd +login NAME`. A lost
  session (password or Steam Guard prompt) stops the run at once and falls back to anonymous
  for 6 hours; switching modes re-baselines instead of posting "Branch added".
  `Password` (`${STEAMCMD_PASSWORD}`) logs in when there is no saved session: from a 0600
  temporary script, never on the command line or in logs; Steam may ask to approve it in the
  Steam Mobile app (SteamCMD waits only about a minute).
- Readable Discord posts (`Settings.PostText`, on by default): RSS, Atom and Steam event
  posts show up to 1500 characters (`Length`, 300–3500) instead of the first ~500, cut at the
  end of a line; headings (`<h1>`–`<h6>`, bold-only lines, `<Section>` lines) are bold with
  an empty line before them; links keep their text as `[text](url)`; a line that is only a
  Steam store or YouTube URL becomes a short named link. The text is kept in a new
  `contentText` field, so `contentSnippet`, Telegram and delivery identities do not change.
  `"PostText": false` restores the previous text.
- `xfeeder preview --json --payload` adds the Discord payload of each entry, as it would be
  posted.
- Channel `Ping`: mention a role, users or `@everyone` in a line above Discord posts. A role
  ID pings on every post; the object form can limit it to some feeds (`Feeds`, e.g.
  `/releases`) and to entries matching `Include` patterns, with an optional `Text`.
  `--dry-run` shows which entries would ping; edits never ping again.
- Steam events as a source: `store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=…`
  gives the same posts as a game's store RSS (same ids; history is kept per source URL, so a switched channel relies on `FirstRunSend` to not repost),
  sorted by Steam's own event type into `Patch`, `Major update`, `Beta`, `Release` and
  `News` categories for `Filters`. Broadcasts and streams are left out, images come from
  the post, and SteamMerge treats it like the store RSS. The RSS keeps working as before.
- Steam builds and branches from Steam itself: `steampics://APPID` reads Steam's product
  info with anonymous SteamCMD (one run for all apps, at most every 10 minutes) and posts a
  new public build (with the depot size change), branches added or removed (CS2's version
  pins such as `1.42.0.0`) and new builds on other branches. Build posts link SteamDB's patch
  notes page like SteamDB's RSS does (history is kept per source URL, so `FirstRunSend` keeps a switched channel from reposting), and SteamMerge joins
  them with the announcement. Every raw change is logged to `steam_pics.changes.jsonl`.
  Settings: `Settings.SteamPics`.

### Fixed
- Entries that share one link (kernel.org, Claude release notes) keep the same identity on
  every check. Before, an entry was keyed `link#guid` only while another entry of the same
  fetch had its link, so it could be sent again when a second entry with that link appeared,
  or a new entry could be skipped when it was alone again. Once history holds a link as
  `link#…`, every entry with it keeps `link#guid`; the first time a link is shared while
  history has only the bare link, the oldest entry takes its place (logged). Found in a code
  review; on prod's history (one affected feed, 181 entries) it changes nothing to send now.
- Steam builds keep the last 50 events per app instead of 20, so with `Changelists` a build
  post cannot rotate out before it is sent.
- A SteamCMD run that timed out or was cancelled left the real SteamCMD running:
  `/usr/games/steamcmd` and `steamcmd.sh` are shell scripts that start it as a child, and only
  the script was killed. SteamCMD now runs in its own process group, which is killed as a whole.
- Steam builds (`steampics://`): an answer with an older change number (stale cached info)
  or without any depot (partial answer) is ignored instead of being compared, which would
  have posted a fake rollback or "Branch removed" for every branch. Found in a code review.
- Post text links: link text that looks like an address shows the real target (no
  `[https://a.example](https://b.example)`), and a link split over lines no longer leaves
  hidden characters in the post. `sent.json` keeps at most 1500 characters of post text.
- Post text: a first line that only repeats the title is dropped (Mesa, GitHub), and GitHub
  release notes wrapped at ~72 columns are joined back into sentences.
- Post text: a line that is only a long list of `[@name](url)` links (GitHub release thanks,
  OpenClaw has 80+) shows 12 names and "… and N more" instead of using up the text.
- Steam posts keep their line breaks. A body like `· fix one\n· fix two` (Hades II, Marvel
  Rivals, The Isle) was joined into one long line, because a line break in HTML is a space.
  Checked on 585 posts of 195 games: lists glued into one line 9 → 0, lines over 400
  characters 106 → 43, identities unchanged.
- Filters and `Ping.Include` check each field value on its own (title, text, every
  category) instead of one joined text, so `^` and `$` anchor to one value: `/^Build$/`
  matches a Steam build post's `Build` category, not `Branch build`. Before, a ping for only
  new public builds was not possible. Production filters use no anchors (checked).
- The XML parser no longer logs "Error fetching …: not XML" for JSON feeds it hands on to
  the next parser; the line now says "not an XML document, trying the next parser".
- Minecraft patch notes (`launchercontent.mojang.com/v2/javaPatchNotes.json` and
  `bedrockPatchNotes.json`) were never posted: their entries have no link or guid, so all
  424 + 82 got the feed's own address as one shared identity. A dedicated parser keeps each
  entry's `id`, date, short text, picture and category (`snapshot`/`release`,
  `retail`/`beta`). A delivery history holding only the feed's own address no longer counts
  as history, so the first check after the update marks the existing patch notes as seen
  (`FirstRunSend`) instead of posting all of them. Entries have no link: the launcher has no
  page per entry and minecraft.net addresses cannot be derived from the title.
- A user mention (`<@ID>`) written in a feed entry could notify that user (Discord's
  webhook default parses user mentions). Every webhook post now sends `allowed_mentions`,
  so only the mentions configured in `Ping` notify.
- Entries that share one link but have different guids (kernel.org lists every release with
  `https://www.kernel.org/`) were treated as one entry, so only the first was ever sent.
  They now get their own identity; feeds with unique links keep theirs.
- RSS 1.0 / RDF feeds (Slashdot, Debian News) gave no entries. Items under `<rdf:RDF>` are
  read now, with `dc:date` dates and `rdf:about` links.
- Podcast feeds used the audio file as the post image. Enclosures are used only when they
  are images; `media:group` and `itunes:image` are read too.
- Category filters did not match Atom categories (`term`/`label`) or RSS categories with a
  `domain` attribute (GitHub Changelog): categories are plain text now.
- Steam events: BBCode tags with attributes (`[p align="start"]`, `[url="…" style="…"]`,
  `[img src="…" style="…"]`, table cells, colours, `[dynamiclink]`) were left in the text as
  is. Checked against the last 10 posts of 202 games: none are left.
- Steam posts without their own image used the app's `header.jpg`, which newer games no
  longer have (broken image in Discord). XFeeder now checks it, tries the library hero
  image next, and sends no image when neither exists.
- WordPress feeds that start every body with `<?xml encoding="utf-8"?>` (blender.org)
  showed it in the text.
- Commit trailers (`Co-Authored-By`, `Signed-off-by`, session links) and "The post …
  appeared first on …" tails were removed from the snippet only, so the longer Discord text
  still showed them. On 27.11 that was 7 GitHub commit feeds, fmhy, Intel and OpenClaw
  releases, the GitHub Blog and Xbox Wire.
- XML feeds are parsed safely:
  - a document nested deeper than 256 levels is refused; about 50 000 levels used to
    overflow the stack and stop the whole process;
  - anything after the root element is ignored: Cloudflare appends a `<script>` to
    unrealengine.com/rss, which pushed it to the regex fallback (titles with `<p>`, no text,
    no categories);
  - HTML entities such as `&nbsp;` or `&eacute;` are resolved, and unknown ones stay as
    written, where before one of them rejected the whole feed;
  - text stays text: "1.10" no longer becomes "1.1", and 20-digit ids keep their digits.
- Network defaults: a request has 120 s in total (`requestDeadlineMs`) and at most 16 MiB
  after decompression (`maxResponseBytes`); both were unlimited, so a slow server could hold
  a request forever and a 0.25 MB gzip answer could grow memory to 1.8 GB. A `Retry-After`
  longer than 30 s is no longer waited out inside the request (one `429` with
  `Retry-After: 3600` held the whole schedule for about 2 hours); the feed fails that check
  and is tried at the next one.

- Nothing sent twice, nothing skipped (feed review F07):
  - when entries start sharing a link, the link's place in history goes only to the entry
    the send record (`sent.json`) says was sent under it. Before, the oldest entry by date
    took it, so a new entry was skipped when the sent one had left the feed, was hidden by
    a filter, or had no date. Without a record every entry with the link is sent, so at
    worst one post goes out twice;
  - an entry whose guid is not a URL is also remembered by its guid, so a feed that changes
    its links but keeps its guids posts nothing again (onet did on 24.11: 21 posts twice);
  - history never drops the id of an entry the feed still lists. A feed with more than
    2000 entries (openai.com lists 1430) would have sent old entries again on every check;
  - pending entries go out oldest first, so after downtime the older ones of a fast feed
    (onet: 20 items, about 7 new per hour) are sent before they drop off it.

### Changed
- Version 3.1.0. `config.json.example` adds `Settings.PostText` and a `channels3` "games"
  channel: Steam events for one app (`count_after=5`), patches only, with a role `Ping`. It
  still passes `--check-config` with `.env.example` as it is.
- Faster parsing, measured on all 278 configured feeds (27.11 download, one pass on a Steam
  Deck OLED):

  ```
  ┌──────────────────────────────┬──────────┬──────────┐
  │                              │ before   │ after    │
  ├──────────────────────────────┼──────────┼──────────┤
  │ CPU time, 3 passes (user)    │ 15.2 s   │  7.0 s   │
  │ Instructions per pass (F09)  │ 76.9 G   │ 18.0 G   │
  │ Allocations per pass (F09)   │ 22.6 M   │  7.6 M   │
  └──────────────────────────────┴──────────┴──────────┘
  ```

  - HTML tag patterns use ASCII word boundaries: the Unicode `\b` made the regex engine fall
    back to its slow path on any text with non-ASCII characters;
  - Steam events JSON is parsed once per download instead of twice;
  - one XML tree per download is shared by all parsers;
  - Telegram escaping is linear instead of quadratic.
- Steam events (`ajaxgetadjacentpartnerevents`, feed review F04/F05): the date is the post
  time like in the store RSS, not the event's start (93 of 1948 posts started over an hour
  later, one 282 days later, so they had future dates); patch notes for a build on a beta
  branch are `Beta` instead of `Patch` (about 25 on 27.11); titles like "Update 21" or
  "Latest Update 11/16/2026" count as patches (only one-digit numbers did).
- Different posts that share both link and guid are told apart. OpenAI lists two "retell-ai"
  posts (June 2025 and October 2026) under one address; the newer one had the older one's
  identity and could never be sent. The oldest keeps its identity, the others get
  `link#c:<fingerprint>`; exact duplicates stay one entry. On the 278 production feeds only
  that post changes identity, and it was never sent, so the 3.1 deploy posts it once in the
  channel that follows OpenAI (feed review F07-8).
- Markup the feed escaped twice (Cursor: `<figure><video …>` as text, 6 posts) no longer
  shows as a line of tags; text like `<DmgType>` stays. A link that leaves no text (an avatar)
  no longer leaves a double space (28 GitHub posts) (feed review F06 F9).
- Post text has snapshot tests: 33 entries (31 real excerpts of the 27.11 data, two crafted
  after real posts instead of copying player names) in `tests/fixtures/render`, with the
  expected Discord text and Telegram message. Refresh after an intended change with
  `XFEEDER_UPDATE_SNAPSHOTS=1 cargo test render` and read the diff (feed review F06).
- Telegram posts show the date with `<tg-time format="Dt">` (Bot API `date_time`, 9.5), so
  each reader sees it in their own time zone and language instead of a raw ISO string; the
  text inside (`2026-11-19 00:57 UTC`) is what older clients show (feed review F06 F2).
- Steam events keep the publisher's short summary (`localized_summary`, 527 of the events
  in the production feeds) as `contentSummary`. Telegram posts and Discord posts with
  `PostText: false` start with it, followed by the text as before. Filters and SteamMerge
  still read the unchanged snippet (feed review F04 L6).
- Code and quotes look like code and quotes on Discord. A `<pre>` block (Steam `[code]`)
  becomes a fenced code block with its lines and indent and nothing escaped inside (a cut
  inside one closes it); GitHub commit messages, which are prose in a `pre-wrap` block, stay
  text. A `<blockquote>` (Steam `[quote]`) gets `> ` on each line. On the 278 production feeds
  143 posts change (59 code blocks, 380 quoted lines); Telegram text and identities do not
  (feed review F06 F8).
- Tables read as tables on Discord. Before, every cell was its own line and bold cells
  became headings. Now a header row over a header column becomes `**row** — H1: v1 · H2: v2`;
  up to four short columns become `**H1 · H2**` and one `v1 · v2` line per row; two columns
  become `**key**: value`; long rows become one bullet per row with its fields below; a single
  row is one line; a lone header cell over a grid is its title; empty spacer columns go.
  Tables used for page layout (a picture beside paragraphs, lowcygier) stay as before. On the
  278 production feeds 81 posts change and their text shrinks from 6355 to 4366 lines;
  identities and Telegram text do not change (feed review F06 D2).
- Nested and numbered lists keep their shape. A sub-list is indented (EM SPACE, so Discord
  does not trim it or read it as code) with `◦`, then `▪`; an ordered list (`<ol>`, Steam
  `[olist]`) is numbered `1.`, `2.`… (`start` honoured). Before, every item was a flat `•`,
  and an item could run into the heading after the list. On the 278 production feeds 2426
  lines get their indent and 234 their number, in 280 posts; identities do not change
  (feed review F06 D3).
- Atom entries find their image like RSS items: several `media:thumbnail`/`media:content`
  nodes and `media:group` are read, a video is never taken as the image, and the first real
  picture in the content is used last. Unreal Engine's 10 posts now have their image (only
  change on the 278 production feeds) (feed review F08 H3, L2).
- Links in post text are kept. Relative links (`/owner/repo/tree/…` on GitHub and Gitea,
  Godot, Roblox devforum) are resolved against the entry's page instead of being dropped; a
  link with a bracket or a space (`Foo_(bar)`) is encoded instead of dropped; text like
  `v1.2.3`, `3.0-beta` or `README.md` is no longer taken for an address, so it stays the link
  text instead of becoming the long URL; text naming the link's own host (`mod.io`) stays a
  short link. On the 278 production feeds 265 more links are shown, in 109 posts; links
  around only an image still add nothing (feed review F06 F5).
- Emoji made of several characters stay whole (🐈‍⬛ and 🧑‍🤝‍🧑 were split into two or three
  emoji, 7 posts): a zero-width joiner is kept between two non-ASCII characters, a non-joiner
  between two letters. Bidi overrides (`dev \u{202E}txt.exe` spoofing), zero-width spaces and
  lines of only direction marks are removed, now also from titles on Discord and Telegram
  (F06 F4).
- Steam BBCode: on Discord `[spoiler]` stays hidden (`||…||`) and `[strike]` is struck
  through (`~~…~~`); before, a spoiler was shown openly and a struck joke read as meant.
  `[center]`, a bare `[url]EA.com[/url]`, `[url=""…""]` with doubled quotes, a nested
  `[previewyoutube]` and a trailing unclosed `[img]` no longer leak as text. On the 278
  production feeds 36 Steam posts change (43 spoilers, 22 strikes, 19 `[center]`); identities
  do not (feed review F05).
- FFXIV Lodestone posts have a text again: its Atom summary only repeats the title, so the
  snippet (used by Telegram and `PostText: false`) was empty for 20 of 20 entries; the
  content is used instead. Atom entries with several authors show all of them ("Ann, Bob")
  instead of the feed author, and JSON Feed 1.1 `authors` is read (it was ignored, so every
  1.1 feed had no author). Only FFXIV changes on the 278 production feeds (F03, F04 L1).
- Generic JSON APIs map better. The Hearthstone blog's 12 articles now link to the article
  (`defaultUrl`) instead of the API URL, are dated when published (`publish`) instead of when
  the draft was created (7–39 days earlier, so `MaxAgeHours` dropped them), and show their
  thumbnail (an image given as an object with `url`). Their delivery identity is unchanged,
  so nothing is posted again. Publication fields (`published_at`, `publish`) now come before
  `created_at`. Only change on the 278 production feeds (feed review F04 H2).
- A GitHub API answer is read only by the GitHub parser. A draft release, the assets of
  `releases/latest` or an unknown endpoint no longer become posts with API links (F04 M2).
- XML namespaces are matched by their URI, not by the prefix a feed uses. The s&box news feed
  writes Atom's author as `a10:author`, so its 50 posts had no author; now they do (only
  change on the 278 production feeds) (feed review F02).
- Atom follows RFC 4287 more closely: the date is `published` (the last edit, `updated`, only
  when there is none); a link without `rel` counts as the post link, `text/html` alternates
  come first, and `self`, `edit` or `enclosure` links are never used as the post link (an
  `id` that is a web address is used instead); `type="text"` titles and content are plain
  text, so `Vec<String>` or `5 < 6` are no longer eaten as tags. Unreal's `<p>` in titles is
  still removed. No output change on the 278 production feeds (feed review F03).
- A deeply nested HTML page can no longer stall the worker. Parsing got quadratic with depth:
  10 000 nested `<div>` took 0.47 s for the challenge and feed-link checks (release build),
  200 000 more than 5 minutes (F10). Pages nested deeper than 512 are no longer parsed (a
  linear scan that ignores void elements, optional end tags and script text), challenge
  detection reads the first 256 KiB and feed discovery only `<head>`. Now 200 000 nested
  `<div>` take 0.09 ms. Checked on 283 feed bodies and 16 large real pages (Wikipedia,
  GitHub, Steam, onet, BBC…): none flagged, and all 8 pages that advertise a feed still find
  it (feed review F10, item 41).
- A web page with no feed no longer becomes a post by default. Any 200 answer that was not a
  feed (a login wall, a parked domain, an error page, the page itself when the feed it
  advertises was blocked) was turned into one entry from its title. None of the 278
  production feeds used this on 27.11. It is now opt-in: `Settings.HtmlFallback` (`true` or
  a list of URL texts) (feed review F10).
- Security: addresses that come from feed content can no longer reach internal services. A
  page could advertise a "feed" at `http://127.0.0.1/…` (or a metadata or router address),
  and XFeeder fetched it and posted what it said; image checks did a GET to any host. Now a
  discovered feed and every image check use public addresses only, whatever
  `outboundPolicy` says: the URL, every redirect and every DNS answer are checked, and no
  browser or solver is used for them. Checked with a local page advertising
  `127.0.0.1/secret.json`: 3.1 before this fetched it and made an entry, now the server sees
  only the page (feed review F10).
- `outboundPolicy: "public-only"` follows redirects to public addresses (at most 10) instead
  of none, so feeds that moved (http → https, `/rss` → `/feed/`) work (feed review F01 F5).
- `steampics://`: switching between account and anonymous reading (a failed login falls back
  to anonymous for 6 hours) no longer drops the changes in between. Only what both modes see
  is compared, so a new public build is still posted, and branches or depots only one mode
  shows are not reported as added or removed (review V10 F3).
- Editing a list channel by hand (a feed added, a webhook rotated) no longer starts its
  history from zero. The new key used to give every feed an empty history: entries that came
  in since the last check were marked as seen, and with `FirstRunSend` the newest of every
  feed were posted again. `cache.json` now keeps the key each channel position used last and
  moves the history to the new key (feed review F07-5).
- The first check of a feed records every entry it lists, also those the channel's filter
  hides (`MaxAgeHours`, `Exclude`). Before, they were left out, and an old entry that came
  back into the window (an Atom `updated` bump after an edit) was posted as new.
  `FirstRunSend` still picks only entries the filter lets through (feed review F07-6).
- Entries with no link keep the `#…` of their guid in their identity, so link-less entries
  (a JSON feed without `url`/`id`, a JSON Feed `id` like `…/changelog#v1`) no longer all share
  the feed URL and stop being posted after the first. Identities of all 278 feeds checked on
  27.11 are unchanged (feed review F07-7).
- `cache.feeds.json` (feed snapshots and health) is written at most once a minute, as compact
  JSON, instead of whole after every changed feed. Measured on production 3.0 on 27.11: a
  6.1 MB file and 185 MB of disk writes in 5 minutes. Compact it is 4.9 MB, so the worst
  case is now 5 writes (about 25 MB) in 5 minutes; not yet measured live. Delivery history
  (`cache.json`) is still saved after every send, and the feed store is always written on
  shutdown (feed review F09, item 17).
- The last-resort RSS parser compiled a regex for every tag of every item. On a 5 000-item
  feed it took 209.5 s; now 0.78 s (release build, same synthetic feed). The regexes are
  compiled once per tag (feed review F09, F10).
- `Ping` takes every mention form: `"Here": true` for `@here`, and the short form accepts a
  list of mentions as Discord writes them (`"<@&role>"`, `"<@user>"`, `"@everyone"`,
  `"@here"`), not only role IDs. `Settings.Diagnostics.MaxFileMB: 0` means no daily limit
  (old days are still removed after `RetentionDays`).
- Discord posts show feed text as written (feed review F06, F10). Markdown characters from
  the feed are escaped: censored names like `C***p` in ban lists no longer turn bold or
  italic (195 such names on 27.11), a line starting with `# `, `-# ` or `> ` is no longer a
  heading or quote, `1. ` stays text, a literal `[text](url)` is not a link, and
  `<@…>`/`<t:…>` syntax is shown, not rendered. Bare URLs, the generated headings and links,
  and bold or `` `code` `` the author wrote (Cursor's changelog) are kept. Titles lose HTML
  tags (Gitea activity) and are escaped too, and so are authors. Decorative lines
  (`______`) are dropped. Long `@mention` lists are shortened before the text is cut.
  Older posts are not changed.
- Telegram posts keep their line breaks: paragraphs and list items were run into one block
  (697 of 822 sampled snippets had line breaks). A `PostText.Length` above 1800 no longer
  cuts the text a second time mid-word; the body gets what the title and the lines under it
  leave of Discord's 4000 characters. A cut text no longer ends with a heading that has
  nothing under it (feed review F06).
- Post text and images (feed review F02, F05, F08):
  - Steam RSS headings (`<div class="bb_h1">`, 557 of 564 in the 11 Steam RSS feeds) are
    bold like other headings;
  - an RSS item with both `<summary>` and `<description>` uses the longer one (Godot posted
    a one-line teaser and lost all 15 cover images);
  - an item's `<image>` is its picture (Bungie: 25 posts without one);
  - the first picture of a post is a real one: emoji, icons, images 64 px or smaller,
    `data:` and SVG are skipped (Roblox's forum posted a 20 px emoji in 14 posts), and
    `&amp;` in its address is decoded.
- GitHub API (feed review F04): when the limit is used up or GitHub asks to slow down
  (`403`/`429` with `x-ratelimit-remaining: 0` or `Retry-After`), no API request is sent
  until GitHub's reset time, for all API URLs at once, as GitHub asks. The "limit almost
  used up" warning comes below 10 % of the limit, once per hour (it fired on almost every
  request after the 10th without a token). The docs no longer say a `304` is free without
  a token: it is free only with one.
- One failing feed no longer delays its whole channel: a feed that fails backs off on its
  own, and only failed deliveries back off the channel. With 232 feeds in one channel, a
  single broken one made the others wait 2 to 8 times their interval (feed review F01, F10).
- A plain `404`, `410` or `500` is an error, not a Cloudflare challenge: it no longer starts
  the browser fallback (up to 3 tries) and its 30-minute cooldown. Feeds whose prolog has a
  comment or `<?xml-stylesheet?>` (Steam store RSS, World of Tanks) are recognised as feeds
  before any challenge check (feed review F10).
- Image checks before sending (feed review F08): each image is asked once per 6 hours
  instead of once per post and channel (a Steam game's header image was checked again for
  every post of that game), GitHub avatars are not checked at all (over half of all checks,
  always fine), and a `200` HTML page no longer passes as an image.

  Entry identities, entry counts and the Discord and Telegram output stay the same on 264 of
  the 278 feeds. The other 14 changed only through the fixes above.

## 3.0 - Rust Update (2026-11-21)

XFeeder is written in Rust now: one binary (`xfeeder`, `xfeeder dashboard`), no Node.js,
npm or JavaScript anywhere. `config.json` (2.x and schema v2), `.env`, `cache.json` and the
feed state are read as before, so an existing installation switches over in place.

### Added
- Ready-to-run release package `XFeeder.zip`: a static Linux x86_64 binary (`XFeeder`, no
  glibc version requirement), `Instruction.md` / `Instruction.pl.md`, `config.json.example`,
  `.env.example`, systemd units, `dashboard-tunnel.sh` and the Scrapling requirements. Built
  by the `Release` workflow (`scripts/package-release.sh`).
- Dashboard channel page (click a channel): destination, interval, posts in the last 7
  days, remembered entries, a posts-per-day chart, feeds and recent posts. **Check now**
  makes the worker check the channel on its next tick; **Delivery history** lists the
  entries the channel remembers, and **Forget** lets one of them be posted again. Both go
  to the running worker as small request files in `requests/` (applied every 30 s, never
  by editing `cache.json` from the dashboard).
- Dashboard Logs page: the last 200–5000 lines of the worker's journal
  (`journalctl -u xfeeder`, unit from `XFEEDER_SERVICE_UNIT`), newest first, with a
  warnings/errors filter and search; secrets are removed.
- Dashboard System section in Diagnostics: version and git commit (`build.rs`), worker PID
  and uptime, worker and dashboard memory, the GitHub API rate limit and data file sizes.
- Dashboard charts (posts per day for 30 days, posts per channel for 7 days, plain SVG),
  filters on Posts (channel, text) and Activity (channel, feed, text), and a read-only
  Discord webhook check (webhook name and channel; a deleted webhook is shown) on the
  channel list and channel page.
- `.env` editor in the dashboard's Advanced page, above `config.json`; the
  `XFEEDER_DASHBOARD_*` lines are hidden and kept, the previous file is saved as `.env.bak`.
- Dashboard guide (`docs/dashboard.md`, `docs/dashboard.pl.md`) and a table of every file
  in the data directory in the deployment guide.
- Dashboard: feed pages (where a feed is used, its real interval, health, browser use,
  saved clearance, last entries) with a "Test now" button, a Posts page with a per-post
  "Rebuild", feeds with problems on the overview, and Settings switches for adaptive
  polling, SteamMerge, ReuseClearance and Telegram defaults.
- `scripts/dashboard-tunnel.sh`: open a server's loopback-only dashboard through SSH in the
  foreground, leaving nothing running after Ctrl+C.
- Dashboard overview and activity: newest posts (from `sent.json`) and recent problems
  instead of routine events, channel and feed names instead of hashes, plain counter names,
  the systemctl command instead of buttons that cannot act on a systemd worker, one-click
  removal of an unsupported config section, and `config.json.bak` before every config
  write from the dashboard.
- Channel `Label`: a display name for logs and the dashboard that is not part of the
  history key. The channel list shows it, plus the real check interval (with
  `AdaptivePolling`), the last post and how many feeds are failing. Saving a channel of a
  list group from the dashboard pins its current history key (`CacheKey`), so editing its
  feeds, webhook or thread no longer starts its history over.
- Dashboard in English or Polish: an EN · PL switch in the header (cookie `xf_lang`, works
  on the login page too). Pages are still built in English and translated in one pass
  (whole text nodes and `placeholder`/`title`/`aria-label` only, with Polish plural forms);
  channel names, feed titles, URLs and the config JSON are never changed.
- Documentation in English and Polish: every page is `NAME.md` (English) with
  `NAME.pl.md` (Polish), linked to each other at the top. The configuration guide, until
  now only in Polish, has an English version; the Scrapling README and anti-bot guide,
  also Polish-only, are rewritten for the Rust worker in both languages.
- GitHub REST API URLs work as feeds: commits (also of private repos), issues and pull
  requests (one repo or all of yours via `/user/issues`), releases, new branches and tags.
  The account activity Atom feed comes from GitHub's events, which lagged two days in a
  test; the API is current. `Auth.GitHubToken` (`${GITHUB_TOKEN}`) is sent only to
  api.github.com (5000 requests/h instead of 60, private repos); requests are read-only,
  never go through the browser, and GitHub tokens are masked in logs.
- `Settings.SteamMerge` (off by default): one Discord post per game update. Whichever of
  the SteamDB build and the Steam announcement arrives first is posted at once; the other,
  within `WindowHours` (12) for the same app in the same channel, edits that post (announcement
  title, notes and picture, a build line and a SteamDB button) instead of posting again.
  Builds without an announcement stay separate; only update-like announcements join (not
  events or sales); a failed edit falls back to a normal post.
- `xfeeder rerender`: rebuilds Discord posts already sent in the current layout by editing
  them through their webhook (dry listing without `--apply`; `--channel`, `--hours`,
  `--limit`). Posts are known from `sent.json` (message id + entry, no webhook URLs, newest
  2000), written from this version on; older posts stay as they are.
- `Settings.AdaptivePolling` (off by default): every feed gets its own check interval
  from the dates of its entries. After a fresh entry (`BurstHours`, 6) the feed is checked
  every `MinMinutes` (5), because game updates come in series; otherwise every average
  gap / `Divisor` (8). Always between `MinMinutes` and the channel's `TimeChecker`, so no
  feed is checked less often than before (a game updated twice a year stays at 30 min).
  On the production feeds: onet, boop, lowcygier and an active GitHub branch → 5 min,
  FMHY → 19 min, Steam, SteamDB, YouTube, Gitea → 30 min (unchanged). `false` (or a
  channel's `"AdaptivePolling": false`) is the previous scheduler; `xfeeder preview`
  shows the interval a feed would get.
- `Scrapling.ReuseClearance` (temporary, off by default): after a browser passes a
  Cloudflare check, the site's cookies (`cf_clearance`) and the browser's User-Agent are
  kept in `clearance.json` (0600, git-ignored) and the next checks try plain HTTP with
  them first. Measured on boop.pl from the VPS: 0.04 s with the saved clearance against
  26 s through the browser; the cookie was still accepted after 10 minutes and is issued
  for 365 days. A rejected clearance is deleted and the browser path runs as before;
  `false` restores the previous behaviour exactly.
- Feed profiles `news`, `games` and `dev` (`profiles/`): real production feeds with saved
  samples. `cargo test` parses every sample and compares the result field by field with
  the saved expectations, so a fix for one site cannot silently change another;
  `xfeeder preview --profile NAME` checks the same feeds live.
- `xfeeder preview <URL>…`: shows what XFeeder reads from a feed (title, author, date,
  image, link, text, hints such as "image: 3/10 entries") and how long download, parsing
  and the image check take, through the same path as the worker (Scrapling, solver,
  proxy from `config.json`) and without sending or saving anything. `--bench N` repeats
  the fetch and prints min/median/p95/max per stage; `--json` for scripts.
- Delivery history written by 2.x is reused (2.x and 3.0 compute the channel cache key
  differently; the existing key wins), so nothing is re-posted after the switch.
- First check of a feed no longer replays it: when a destination has no history for a feed
  (new feed, new channel, or a channel whose key changed after editing `Webhook`, `Thread`
  or feeds), the current entries are marked as seen and only the newest `FirstRunSend`
  (default 0) are sent.
- Channel `Filters`: `Include`/`Exclude` (text or `/regex/`), `Fields`, `CaseSensitive`,
  `MaxAgeHours` (also in `ChannelDefaults`).
- Feed autodiscovery: a web page URL is replaced by the feed it advertises
  (`<link rel="alternate">`, RSS > Atom > JSON Feed); history is kept under the found URL.
- Optional `Solver` for FlareSolverr-compatible services (FlareSolverr, Byparr, TRAWL), per
  feed or automatically on 403/503/challenge pages.
- Telegram: entries with an image are sent with `sendPhoto` (caption up to 1024 characters),
  with `sendMessage` as fallback; `SendPhoto: false` turns it off.
- Scrapling `PerUrlConfig["URL"].fallback: true`: plain HTTP first, the browser only when the
  site blocks it (`enabled: true` still uses the browser every time). Measured on the VPS
  with gry-wideo.pl, which no longer blocks plain requests:

  ```text
  ┌──────────────────────────────────────┬───────────┐
  │ gry-wideo.pl/rss                     │ per check │
  ├──────────────────────────────────────┼───────────┤
  │ Browser (stealthy-fetch, wait 8 s)   │ 10.5 s    │
  ├──────────────────────────────────────┼───────────┤
  │ Plain HTTP (XFeeder dry run)         │ 0.88 s    │
  └──────────────────────────────────────┴───────────┘
  ```

- 24/7 diagnostics (`Settings.Diagnostics` or `XFEEDER_DIAGNOSTICS=1`): every event and log
  line, without tokens or webhook URLs, in `diagnostics/events-YYYY-MM-DD.txt`, and a latency
  report every 15 minutes in `diagnostics/summary-YYYY-MM-DD.md`: publication → Discord per
  channel and stage, every HTTP request (queue, time to first byte, body, cache headers,
  Discord rate-limit headers, server clock), feed freshness and publishing rate, Discord 429
  waits, scheduler lateness, memory and CPU of XFeeder and the browser, anomalies (future
  dates, duplicate or missing ids, clock skew, panics) and hints. Writing runs on its own
  thread and never blocks the worker. First three days on production (10 channels, 32
  feeds, `TimeChecker` 60 min):

  ```text
  ┌──────────────────────────────┬────────────┬────────────┬────────────┐
  │ Publication → Discord        │ 2026-11-17 │ 2026-11-18 │ 2026-11-19 │
  ├──────────────────────────────┼────────────┼────────────┼────────────┤
  │ Median                       │ 33.4 min   │ 39.8 min   │ 28.1 min   │
  ├──────────────────────────────┼────────────┼────────────┼────────────┤
  │ 90th percentile              │ 54.9 min   │ 59.3 min   │ 55.7 min   │
  ├──────────────────────────────┼────────────┼────────────┼────────────┤
  │ Posts sent                   │ 170        │ 213        │ 197        │
  ├──────────────────────────────┼────────────┼────────────┼────────────┤
  │ Failed sends / Discord 429   │ 0 / 0      │ 0 / 0      │ 0 / 0      │
  └──────────────────────────────┴────────────┴────────────┴────────────┘
  ```

  Where the time went on 2026-11-19 (197 posts):

  ```text
  ┌──────────────────────────────────────────┬──────────┬──────────┐
  │ Stage                                    │  Median  │  90th    │
  ├──────────────────────────────────────────┼──────────┼──────────┤
  │ Waiting for the next check (TimeChecker) │ 27.9 min │ 55.7 min │
  ├──────────────────────────────────────────┼──────────┼──────────┤
  │ Inside XFeeder (fetched → sent)          │ 3.8 s    │ 10.9 s   │
  ├──────────────────────────────────────────┼──────────┼──────────┤
  │ Discord webhook request                  │ 0.74 s   │ 1.8 s    │
  ├──────────────────────────────────────────┼──────────┼──────────┤
  │ Slowest feed: boop.pl (browser)          │ 26.3 s   │ 34.6 s   │
  └──────────────────────────────────────────┴──────────┴──────────┘
  ```

  Almost the whole delay is the polling interval, not XFeeder; XFeeder itself used 35 MB
  of memory and 1.5 % CPU on average, with no leak over three days.
- Dashboard rewritten as server-rendered HTML in Rust: plain forms, no JavaScript
  (CSP `default-src 'none'`). Overview with worker control and metrics, channels
  (add/edit/duplicate/delete with filters), activity, diagnostics reports, settings
  (general, diagnostics, network, `.env` secrets; values are never shown) and the raw
  config editor. Every save is checked against the revision it was opened with; CRLF line
  endings are kept. The JSON API is unchanged.
- Discord webhook sends log the created message and channel id.

### Changed
- `config.json.example` starts with Telegram and Scrapling off, and `.env.example` has no
  active dashboard password, so the examples run as they are with only a webhook filled in.
- Dashboard look: black (AMOLED) theme, centred header and pages, status badges; the
  footer and the refresh link are gone.
- The `xfeeder-dashboard` systemd unit is tied to the worker (`PartOf=`,
  `WantedBy=xfeeder.service`): it starts at boot with `xfeeder` and stops and restarts
  with it. Reinstall the unit file and run `systemctl reenable xfeeder-dashboard` to switch.
- The dashboard accepts any port on `127.0.0.1`/`localhost`/`[::1]`, so an SSH tunnel can
  use another local port.
- Scheduler: due channels start at once, one after another (up to
  `MaxConcurrentChannels`), instead of one channel per 30-second tick. With 10 channels a
  due channel could wait up to 5 minutes; a full pass of all 10 now takes about 7 s.
- A shorter `TimeChecker` after a config reload applies to checks that are already
  planned (last check + new interval); before, the next check still waited for the old
  interval.
- Feed bodies in ISO-8859-2/windows-1250 (and any WHATWG encoding) are decoded from the
  `Content-Type` charset or the document's own declaration; valid UTF-8 stays UTF-8. 2.x
  garbled Polish characters.
- A destination that is gone or forbidden (Discord 401/403/404 or Unknown
  Channel/Webhook, Missing Access, locked thread; Telegram 401/403, chat not found) is
  skipped for the rest of the run instead of failing once per pending entry.
- HTTP: one retry with `Accept: */*` on 406/415; healthy XML/JSON responses are not
  scanned for anti-bot text (articles that mention "captcha" were treated as blocks).
- Scrapling: works with Scrapling 0.4.15 and 0.5.x, runs `get` in the persistent Python
  worker, passes `solve_cloudflare` and the other stealth options, keeps page resources
  for a Cloudflare solve (the Turnstile widget needs them) and uses one browser session
  at a time.
- `XFEEDER_*` flags and dashboard settings are also read from `.env`.
- Sharper images. Each site in production was checked to see how it builds its posts:

  ```
  ┌──────────────────────┬──────────────────────────┬──────────────────────────────┐
  │ Source               │ Image the feed gives     │ Image sent now               │
  ├──────────────────────┼──────────────────────────┼──────────────────────────────┤
  │ GitHub commits       │ avatar 30×30             │ avatar 460 px, as thumbnail  │
  │ lowcygier.pl (WP)    │ thumbnail 224×224        │ original 800×800             │
  │ YouTube              │ hqdefault 480×360        │ maxresdefault 1280×720       │
  │ Steam news (CS2)     │ none in 9 of 10 posts    │ game header 460×215          │
  │ gry-wideo, onet,     │ 1200–2400 px             │ unchanged                    │
  │ boop, SteamDB        │                          │                              │
  └──────────────────────┴──────────────────────────┴──────────────────────────────┘
  ```

  The larger image is checked with a 1 KB ranged request before sending; when it does
  not exist (some YouTube videos have no `maxresdefault`), the feed's own image is used.
  Avatars appear small next to the text (Section + Thumbnail) instead of as a large
  pixelated picture, and are not sent to Telegram as photos.
- Message text keeps paragraphs and list items (`• `) instead of one long line (Steam
  patch notes, FMHY changes, multi-line commits); invisible characters and Steam's
  `\[ ]` escapes are removed; a text that only repeats the title, or starts with the
  site name and the title (WordPress feeds), is trimmed.
- RSS `<author>` given as plain text is used as the author (Gitea feeds).
- GitHub cards: commit trailers (`Co-Authored-By`, `Signed-off-by`, `Claude-Session`…)
  are not shown; a commit whose e-mail is not linked to a GitHub account shows the name
  from the e-mail (`codex`, `release`) instead of "Anonymous"; long texts end at a whole
  word with `…`.
- Discord cards: the date is a Discord timestamp (`<t:…:f>`), shown in each reader's own
  time zone and language (was US format in the server's zone); feeds without an author
  (Steam, SteamDB, onet, boop) show the site (`🌐 steamdb.info`) instead of "Anonymous";
  "Czytaj więcej »", "Read more" and "The post … appeared first on …" are removed;
  YouTube Shorts use the vertical thumbnail (`oardefault`, 1080×1920) instead of a
  letterboxed 16:9 one.

### Fixed
- GitHub activity feeds (`github.com/<user>.atom`) showed one word per line (line
  breaks in the HTML source were kept; they are spaces outside `<pre>`) and no time
  (dates like `2026-11-19 12:58:18 UTC` were not parsed).
- Relative links in feeds (Gitea writes `/owner/repo/commit/…`) are made absolute, so
  "Open" works. The original link stays the delivery identity, so nothing is sent again
  (checked on all 220 entries of the 12 production sources).
- A feed returned after a solved challenge is accepted even though the headers still say
  `server: cloudflare` / `cf-mitigated`; a rejected challenge page is logged as a warning.
- A second browser session failed with "Sync API inside the asyncio loop".
- A valid but empty feed (e.g. a YouTube channel without videos) is no longer turned into
  a fake entry; 2.x posted the feed URL once per such feed.
- Dates with a wrong weekday name (`Mon, 02 Jan 2024`) are accepted.
- Diagnostics report: parse time no longer includes the download, browser memory is
  counted once (PSS instead of summed RSS: about 1.3 GB was reported for a few hundred
  MB), and "-0 ms" is no longer shown when Discord never rate-limited.

### Removed
- Node.js, npm and the JavaScript browser UI; Workshop plugins, Dockerfile/compose;
  Node-era documentation and test fixtures; the `include_dir` dependency.

## [2.2.0] - 2026-10-09

**XFeeder 2.2.0 — Final Big Tweaks Before 3.0**

### Network and reliability
- Added process-wide Network Usage Control with Potato (10 Kbps), Low (2 Mbps),
  Medium (10 Mbps), High (50 Mbps), Very High (100 Mbps), Unlimited and Custom presets.
- Added independent Custom download/upload budgets. Known buffered request bodies
  reserve upload credits before dispatch; streaming/multipart bodies and redirect
  replay are explicitly outside upload pacing. All managed HTTP consumers share
  download/concurrency policy. Unlimited remains the default for existing configs.
- Added opt-in Network Friendly Mode: bounded HTTP/browser concurrency, browser
  spacing and retry jitter. It is application throttling, not OS/router QoS.
- Added setup, idle and explicit total deadlines that distinguish network stalls
  from intentional bandwidth waits and downstream backpressure.
- Preserved conditional requests and per-destination delivery state. Bounded
  retries honor transient HTTP/network errors and Retry-After; cancellation stops waits.
- Added bounded graceful shutdown across channel work, queues, retry delays,
  HTTP streams and Scrapling child/browser processes.
- Fixed duplicate delivery-cache IDs introduced by recording successful sends
  both immediately and at batch completion. Successful sends now persist before
  the inter-message delay so shutdown retains completed delivery state.
- Added structured runtime network metrics with aggregated encoded HTTP body bytes,
  approximate rates and active/waiting work; browser byte totals remain unavailable.

### Scrapling and content safety
- Added `npm run scrapling:install` and `scrapling:check` for a locally generated
  virtualenv, pinned dependencies, Chromium installation and actual browser checks.
  Replaced shell-based detection with paired Python/CLI discovery and Windows paths;
  neither the virtualenv nor a third-party source checkout is shipped or required.
- Added native Scrapling Resource Saving (default on), per-URL overrides and shared
  browser admission policy. Pinned the tested Scrapling runtime to 0.4.15 and added
  reproducible Python requirements. Browser traffic is not shaped by the Node limiter.
- Reject recognized challenge/error/interstitial HTML (including One moment,
  Just a moment and Checking your browser) before entry parsing and delivery.
  Rejection works even with browser fallback disabled. Unresolved challenges neither
  replay cached entries nor replace validators/snapshots/delivery state.
- Respect disabled automatic/per-URL fallback; reject challenges returned by Scrapling
  itself and guard both HTML entry extractors. Added positive and negative fixtures.

### Dashboard, delivery and diagnostics
- Redesigned the dashboard into Overview, Channels, Settings, Advanced and Activity,
  including mobile layouts, independent saves, secret masking, dirty-state protection,
  revision conflicts and configuration validation.
- Added Network settings/API and a worker runtime bridge for applying changes without
  restart and displaying actual applied/offline status.
- Added Telegram Bot API delivery with HTML formatting, forum topics and channel
  overrides. Delivery destinations are Discord and Telegram.
- Retained generic config/retry/cache regression coverage; removed tests that only
  enforced retired integrations.
- Added Expert diagnostics and terminal capture with secret redaction; preserved
  dry-run, once, check-config and conditional-fetch behavior.
- Added explicit HTTPS reverse-proxy public origin support, Secure session/logout
  cookies and origin validation without trusting arbitrary forwarded headers.
  Validated login, Network updates and logout through a real local TLS proxy.

### Removed
- Removed legacy Matrix delivery support.
- Removed FreshRSS-specific compatibility/integration; standard RSS/Atom feeds remain supported through the generic feed pipeline.
- These removals are intentional scope decisions before 3.0, not accidental regressions.

### Release and tests
- Added a small runtime release asset with application/dashboard code, installation
  manifests, examples, an empty starter config and the MIT license. Development
  documentation, tests and commands are excluded; full source archives remain available.
- Audited tracked source and available Git history for credentials/runtime artifacts;
  strengthened ignore/archive guards and replaced the TLS fixture with an explicitly
  public test-only, non-CA certificate/key pair and documented its trust boundary.
- Extended regression coverage for network sharing, profiles, retries/429, timeout
  semantics, shutdown, dashboards, challenge pages and unsupported configuration warnings. Browser
  smoke suites cover real Scrapling resource policies and desktop/mobile workflows.
- Restored automatic discovery of every `tests/*.test.js`; removed a test's dependency
  on a private local config in favor of the distributed example.
- Updated package/lockfile/user-facing versions to 2.2.0. Corrected the runtime floor
  to Node 20.18.1, already required by locked Cheerio/Undici, rather than imposing Node 22.
- Hardened .gitignore for secrets, Python/Node environments, caches, runtime snapshots,
  debug logs, browser/test output and local benchmark/release artifacts. Retained the
  XFeeder Scrapling adapter, fixtures, example files and dependency lockfiles.
- Added a reproducible source archive builder and documented validation results,
  artifact contents and known measurement/upload/browser limitations.
- No XFeeder 3.0 tasks or automatic Adaptive Mode are implemented in this release.

## Earlier releases

[Core]
- Added safe run modes so you can test locally without posting anything live.
- Added a config check command to catch mistakes before deployment.
- Reloading now picks up changes from `.env` and `config.json` without restarting the worker.
- Message cache now tracks each destination separately, so one failed target does not cause duplicate posts in another target.

[Dashboard]
- Added password protection for the dashboard.
- Improved the edit flow for `.env` and `config.json` so routine changes are easier.
- Prevented unsafe public dashboard exposure unless a dashboard password is configured.

[Reliability]
- Fixed proxy handling for feed requests.
- Improved channel and delivery flow to be safer during partial failures.
- Added tests for config loading and channel execution behavior.

[Deployment]
- Added systemd examples for the worker and dashboard services.
- Added safer example environment and config files for public sharing.
- Cleaned the public repo so secrets, caches, local virtual environments, and temporary files stay out.
