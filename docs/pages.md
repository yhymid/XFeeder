# Pages without a feed

*[Polska wersja](pages.pl.md)*

Put the address of the page in `RSS`, as the browser shows it. XFeeder tries, in this order:

1. **The feed that the page names** in its `<head>`, or the one its address leads to (a package, a game,
   a tag).
2. **What the page says for search engines**: prices, ads, flats, events ([prices.md](prices.md)).
3. **A feed that nobody names**: links on the page, the site's blog, the usual addresses. At most 14
   requests, once a week.
4. **The links of the page** (this guide).

`xfeeder preview ADDRESS` shows what it found and how. Nothing to set; `Settings.PageLists: false`
switches 2 and 4 off, `Settings.FindFeeds: false` switches 3 off.

## A page read by its links

A page of news is a list of blocks of the same kind, each with a link to a page of its own and a text as
long as a title. XFeeder finds that list by its form (`src/page_links.rs`), without selectors, and takes
from each block the title, the day, the picture and the first lines. Menus, footers, side columns and
"most read" are left out. Of a site's front page all lists are read, of any other page the longest one,
at most 60 entries.

Tried on 2026-12-25, each with the address alone:

| Page | Entries | Of them with a day / a picture |
|---|---|---|
| `https://www.anthropic.com/news` | 24 | 24 / 3 |
| `https://cohere.com/blog` | 20 | 20 / 20 |
| `https://artificialanalysis.ai/articles` | 12 | 12 / 12 |
| `https://supercell.com/en/news/` | 6 | 6 / 6 |
| `https://www.cyberpunk.net/en/news` | 17 | 17 / 17 |
| `https://www.arcraiders.com/news` | 12 | 12 / 12 |
| `https://www.marvelrivals.com/news/` | 9 | 9 / 9 |
| `https://www.vlr.gg/news` (VALORANT esports) | 30 | 30 / 0 |
| `https://www.nintendo.com/us/whatsnew/` | 30 | 0 / 30 |
| `https://www.projektpulsar.pl/` | 60 | 5 / 58 |

What the list does not say of a new article, the article's own page does: XFeeder asks it once, right
before the post, for the day, the picture, the first lines and a title that was cut. Nothing to set.
With `"FullText": true` the post has the article.

## What is news, and what is not

- The address of a link is the entry. A new title, another place on the page or a new design post nothing.
- What was on the page once is never new again: up to 200 addresses that are gone are kept.
- An entry with a day of more than a week ago is not posted, and neither is one that comes in at the end
  of a long page: it moved up from the next one.
- One without a day is looked up on its own page (at most ten in a check). An old article that the site
  shows again is known by it and not posted. When that page does not say it either, the time at which the
  link was found counts.
- When nothing of the last list is on the page (a break, another site), what it has now is no news.

The same address with `#links` behind it (`https://example.com/news#links`) reads the links also where the
page names a feed: for a section of a site whose feed has everything, or a feed that is late.

A page is larger than a feed (anthropic.com: 350 KB). `"TimeChecker": 30` is often enough for news, 60 for
a blog.

## When that does not work

| What you see | What to do |
|---|---|
| "No data from feed": the page is drawn by a script, its HTML has no links | Look in the browser's network tab for the JSON it loads: [`JsonLists`](json-lists.md). Or read it with a browser: [`Scrapling`](configuration.md). |
| Another list of the page is read | The address of the section itself (`/news`, `/blog`, a category), or [`HtmlLists`](configuration.md) with the selector of the blocks. |
| The site refuses programs (403) | Leave it. |
