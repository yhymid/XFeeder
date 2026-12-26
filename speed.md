# How soon a feed shows an article

[← Index](README.md) · [Polski](speed.pl.md)

Measured from **23 to 26 December 2026** by the live run of XFeeder: 1203 articles of 50 feeds, each feed
checked every 5 to 30 minutes. An article has the time at which the site says it was published; a check
finds it in the feed or not yet. The last column is the middle of what the checks leave open (median), so
"≤ 2 min" means: as good as at once.

**In short:**

- Most feeds show an article within three minutes. Here the interval of the checks decides, not the site.
- **Sites publish at round times.** Of 7,695 entries of 438 feeds 24% had the time of a full or half hour,
  28% one of five minutes: PPE, Gram.pl, OpenAI, Dezeen, Live Science, Tom's Hardware, Time Extension, Blizzard,
  World of Tanks and Warships, Xbox. XFeeder since Beta 43e8aaf checks right after those times
  (`Settings.RoundTimes`), with as many checks as before.
- **Some feeds are late whatever the interval.** Probably they are written new only every quarter of an hour or
  hour, or a service in between keeps an old copy (FeedBurner). The page of the site may have the article sooner: its
  address with `#links` at the end reads the page instead of the feed ([pages.md](pages.md)).
- Lists that are no log are left out: "hot" lists of deals and the front page of Hacker News show an entry when
  enough people liked it, half an hour to hours after its time.

## At once

| Site | Feed | Articles | In the feed after |
|---|---|---|---|
| pulskosmosu.pl | https://www.pulskosmosu.pl/feed/ | 10 | ≤ 2 min |
| instalki.pl | https://www.instalki.pl/feed/ | 22 | ≤ 2 min |
| lowcygier.pl | https://lowcygier.pl/feed/ | 35 | ≤ 2 min |
| eurogamer.net | https://www.eurogamer.net/feed | 9 | ≤ 2 min |
| bezprawnik.pl | https://bezprawnik.pl/feed | 26 | ≤ 2 min |
| telepolis.pl | https://www.telepolis.pl/rss | 34 | ≤ 2 min |
| spidersweb.pl | https://spidersweb.pl/feed | 32 | ≤ 2 min |
| ppe.pl | https://www.ppe.pl/rss.html | 82 | ≤ 2 min |
| theverge.com | https://www.theverge.com/rss/index.xml | 17 | ≤ 2 min |
| ithardware.pl | https://ithardware.pl/feed | 56 | ≤ 2 min |
| fly4free.pl | https://www.fly4free.pl/feed/ | 37 | ≤ 2 min |
| tabletowo.pl | https://www.tabletowo.pl/feed/ | 15 | ≤ 2 min |
| 9to5toys.com | https://9to5toys.com/feed/ | 33 | ≤ 2 min |
| 80.lv | https://80.lv/feed | 17 | ≤ 2 min |
| konsolowe.info | https://konsolowe.info/feed/ | 10 | ≤ 2 min |
| antyweb.pl | https://antyweb.pl/feed | 33 | ≤ 2 min |
| chip.pl | https://www.chip.pl/feed | 30 | ≤ 2 min |
| focus.pl | https://www.focus.pl/feed | 31 | 2 min |
| android.com.pl | https://android.com.pl/feed/ | 27 | 2 min |
| gg.deals | https://gg.deals/news/feed/ | 19 | 2 min |
| lwn.net | https://lwn.net/headlines/rss | 8 | 2 min |
| bleepingcomputer.com | https://www.bleepingcomputer.com/feed/ | 10 | 2 min |
| gry-online.pl | https://www.gry-online.pl/rss/news.xml | 32 | 2 min |
| naukawpolsce.pl | https://naukawpolsce.pl/rss.xml | 13 | 2 min |
| pcgamer.com | https://www.pcgamer.com/rss/ | 24 | 3 min |
| livescience.com | https://www.livescience.com/feeds.xml | 13 | 3 min |
| tomshardware.com | https://www.tomshardware.com/feeds.xml | 34 | 3 min |

## After some minutes

| Site | Feed | Articles | In the feed after |
|---|---|---|---|
| kottke.org | https://feeds.kottke.org/main | 8 | 3 min |
| phoronix.com | https://www.phoronix.com/rss.php | 27 | 3 min |
| wiadomosci.onet.pl | https://wiadomosci.onet.pl/.feed | 140 | 4 min |
| timeextension.com | https://www.timeextension.com/feeds/latest | 12 | 4 min |
| cyberdefence24.pl | https://cyberdefence24.pl/_rss | 12 | 4 min |
| arstechnica.com | https://feeds.arstechnica.com/arstechnica/index | 15 | 5 min |
| nautil.us | https://nautil.us/feed | 10 | 5 min |
| steamdeckhq.com | https://steamdeckhq.com/feed/ | 10 | 5 min |
| techpowerup.com | https://www.techpowerup.com/rss/news | 29 | 5 min |
| cdaction.pl | https://cdaction.pl/feed/ | 9 | 7 min |
| smithsonianmag.com | https://www.smithsonianmag.com/rss/latest_articles/ | 9 | 8 min |

## Late

| Site | Feed | Articles | In the feed after |
|---|---|---|---|
| gamingsociety.pl | https://gamingsociety.pl/feed/ | 20 | 8 min |
| purepc.pl | https://www.purepc.pl/rss_all.xml | 19 | 9 min |
| national-geographic.pl | https://www.national-geographic.pl/rss | 16 | 10 min |
| komputerswiat.pl | https://www.komputerswiat.pl/.feed | 8 | 11 min |
| neatorama.com | https://www.neatorama.com/feed | 9 | 13 min |
| seclists.org | https://seclists.org/rss/oss-sec.rss | 37 | 14 min |
| hackaday.com | https://hackaday.com/blog/feed/ | 18 | 17 min |
| wakacyjnipiraci.pl | https://www.wakacyjnipiraci.pl/feed | 21 | 27 min |
| feedburner.com/TheHackersNews | https://feeds.feedburner.com/TheHackersNews | 21 | 39 min |
| theregister.com | https://www.theregister.com/headlines.atom | 10 | 57 min |
| gsmmaniak.pl | https://www.gsmmaniak.pl/feed/ | 25 | 68 min |
| joemonster.org | https://joemonster.org/backend.php | 9 | 70 min |
