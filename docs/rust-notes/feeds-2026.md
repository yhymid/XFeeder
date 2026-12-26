# Feeds in 2026

**English** · [Polski](feeds-2026.pl.md) · [All notes](README.md)

What the sources themselves do, as far as it decides how XFeeder reads them. Measured on 22 and
23 December 2026 unless a link says otherwise.

## Other bytes, same news

- 293 feeds asked twice within 200 seconds: 238 answered with other bytes, **one** had news. What
  changed without news:

| Where | What |
| --- | --- |
| Steam (every feed, every request) | the time it was generated; the host of the pictures, in turns |
| WordPress | `lastBuildDate`, comment counts (`slash:comments`) |
| YouTube | view and rating counts |
| Atom in general | the feed's own `<updated>` |
| Pages | tokens, build numbers, advertisements |

- `ETag` and `Last-Modified` are missing or useless in the same places. So an answer has to be
  recognised by what its entries are made of ([`essence.rs`](../../src/essence.rs)), not by its
  bytes.

## Sources that changed

- **Reddit** ended its RSS feeds on 13 November 2026 and closes open API access by March 2027
  ([TechCrunch](https://techcrunch.com/2026/09/30/reddit-is-killing-rss-feeds-ending-public-api-access-because-of-ai-bots/)).
  There is no way left that respects its rules.
- **YouTube's** channel feeds answer 404 or 500 for hours at night, for channels that exist
  ([Open RSS](https://openrss.org/blog/youtube-your-feeds-are-broken)). A 404 is therefore no
  reason to give a feed up at once. On 25 and 26 December it was 503, for 1,665 of 1,998 requests
  between four and nine in the morning (CET). Pauses that grow with every failure make it worse:
  [MonitoRSS](https://github.com/synzen/MonitoRSS/blob/main/docs/adr/011-feed-retry-backoff.md) found
  a video ten hours late, long after the feed was back. XFeeder waits for at most a quarter of the
  time a feed has been failing, and one feed that is back wakes the others of its site.
- **Fandom** removed the feeds of its wikis.
- **GitHub's** Atom feeds go on working; its API without a token allows 60 requests an hour.
- Large publishers build their news pages as JavaScript apps without a feed. Nearly all of them
  have the list as JSON in the page (`__NEXT_DATA__`) or behind an address the page itself asks.

## When they publish

- 24% of 7,695 entries of 438 feeds are dated exactly on a full or half hour, 28% on a mark of five
  minutes: a program publishes what was written before. A check every 30 minutes that begins
  somewhere finds them after 17 minutes (median). One that comes right behind the half hour finds
  them after 4, with as many checks (`Settings.RoundTimes`).
- Not at the hour itself: feeds are made a moment later, and a quarter of these entries was still
  missing from a check 45 seconds or more behind their time. Counted over all of them, 45 to 65
  seconds is best; a moment learned for each feed was worse.
- Some feeds are made anew only now and then, whatever their dates say: joemonster.org's once an hour,
  gsmManiaK's up to 68 minutes late, everything behind FeedBurner about half an hour.
- A date can be of another zone than it says: the front pages of focus.pl and chip.pl call the time
  in Warsaw UTC, so an article comes from an hour ahead.

## Pictures

- Discord loads a post's pictures itself. 620 of 624 pictures of these feeds loaded. The others:
  a site that shows every program a challenge page (blender.org) and a TIFF. amd.com and, for a
  while, gry-wideo.pl joined them in real posts.
- `og:image` of a page is the most reliable picture where the feed has none.

- Feeds often carry a thumbnail whose address has its size in it, and the site has larger ones:
  `/re/150x150/` on Pepper and its sister sites, `/308x/` on WP.pl, `120px-` on Wikimedia (only
  some widths exist; 960 does).

## Habits of the programs behind feeds

- **WordPress** ends every post with a link to itself, in the site's language: "The post X first
  appeared on Y", "Artykuł X pochodzi z serwisu Y". Plugins add their own ("If this article does
  not look right in your reader …"). What they have in common is where the links lead.
- **Drupal** puts the title, the author and the date into the text, in elements called
  `field--name-title`, `field--name-uid` and `field--name-created`, and the site into the guid:
  `116533 at https://site.example`. A site with two addresses answers now with one, now with the
  other, and every link and guid is new.
- **Jekyll, Docusaurus, MkDocs** add a link to every heading: `¶`, `#` or an invisible character.
- **Substack, beehiiv** put the video first, as a player or as a picture that leads to it.

- **Steam** makes its RSS from BBCode: headings and tables are `<div class="bb_h2">`, a button is a
  link whose address ends in `style=button`, every link goes through `linkfilter/?u=`. The JSON of
  the store's events has the BBCode itself.
- **Pepper** and its sister sites stop after 130 characters; the page has the whole deal, the price
  and the code as JSON for its own scripts. Smileys come as `(y)`.
- **Publishers** give a sentence. The text is on the page, or in a JSON file that the page loads.
- Lists are often no lists: lines that begin with `·`, `・`, `●`, `*`, `+` or `–`, headings in brackets
  (`[ MAPS ]`), sentences without a space between them where a line break was lost, `<sup>` that is
  plain text elsewhere ("CO2", "10^6").
- `utm_source` counts visits in a newsletter and pays the author in a link to a shop: not everything
  behind `?` is noise.

## One feed in several languages

- Steam's news and most publishers' lists have the same entries in every language, with the same ids:
  of 203 games on Steam all, with the same links and dates. What identifies an entry must not be its
  title.
- An `ETag` can be the same for all languages: asked for Polish with that of the English answer,
  Steam says 304.
- The day is written in the list's language ("17 gru 2026", "26. 12. 10. 오후 3:00"), also in answers
  that are JSON.

## Not all that a feed says is so

- 77 of 526 feeds have summaries only, 23 cut every text off. Nothing in the feed says it; the
  lengths of five entries do.
- A cache on the way can answer with a copy of the feed from ten months ago, once, with HTTP 200. All
  its entries look new. Compare with the last list before believing it.

## What a good feed does

After [Kevin Cox's list](https://kevincox.ca/2022/05/06/rss-feed-best-practices/) and what broke
here:

- Atom or RSS 2.0 with the right content type, found through `<link rel="alternate">` in the page.
- An id for each entry that never changes, also when the address or the title does.
- Absolute addresses, dates with a zone, the whole text.
- An answer that stays the same byte for byte while there is nothing new, and a 304.
- Old entries stay in the list for a while: a reader that was away for a day must find them.
