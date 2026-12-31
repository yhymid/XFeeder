# Why the dashboard looks as it does

**English** · [Polski](dashboard-design.pl.md)

The dashboard was made by people who run servers, for people who run servers. Its form for a
channel had 34 fields, its settings 61, and the way to a new site was five steps and a long
scroll. In December 2026 it got a second face, for somebody who is fourteen, has a Discord server
and a phone, and wants news of a game to arrive there. This page says what that is built on, so
that it stays simple when things are added.

## What people say about such pages

Read on 26 December 2026: 1,500 comments on Hacker News (Uptime Kuma, Home Assistant, hidden
settings, feeds in Discord), search results on reddit, on bots for Discord and on black screens,
and what research says about teenagers.

**They like what works in minutes and says one thing.** Uptime Kuma is praised in the same words
again and again: [easy to use, a lovely UI](https://news.ycombinator.com/item?id=37748923), set up
in ten minutes. Of two bots for Discord, comparisons call the one with fewer options the one to
begin with, and say of the other that its many options paralyse new owners (they are written by
its rivals, so with a grain of salt).

**Families do not use what they have to search for.** In one [account of Home
Assistant](https://raspberrytips.com/family-smart-home-dashboard/) the others found it
overwhelming, with too many submenus, and never touched what was in the settings. One page with
the main things, buttons for the rest and no menus: now they use it every day, without its author.

**Hiding settings is right, hiding them in many places is not.**

- [90% belong behind one check box](https://news.ycombinator.com/item?id=32600092); VLC's switch
  between simple and all is ["just about perfect"](https://news.ycombinator.com/item?id=15355439).
- Nobody likes ["Advanced", "More", "All settings" one after
  another](https://news.ycombinator.com/item?id=45619123), or
  [settings in two places](https://news.ycombinator.com/item?id=30392213). A user of another program
  counted 20 sections called Advanced on nine pages: nothing says which one has what you look for,
  so you open each. Nielsen Norman Group sees the same: [more than two
  levels](https://www.nngroup.com/alertbox/progressive-disclosure.html) are hard to use.
- What people need must not be hidden. With Syncthing it is
  [one option](https://news.ycombinator.com/item?id=27150314) that everybody looks for, and a word on
  whether all has been sent.

**A page that shows a fault should mend it.** Somebody had [three dashboards
open](https://news.ycombinator.com/item?id=47648922) and still went to the console to repair things.

**Adding and removing is what a reader is for.** It has to be
[easy](https://news.ycombinator.com/item?id=31925634); [finding the
address](https://news.ycombinator.com/item?id=7784281) is the hard part; and many
[left](https://news.ycombinator.com/item?id=5381592) because it was too much.

**Teenagers are not better at this than adults.** In the first study of Nielsen Norman Group they
did 55% of the tasks, adults 66%. They read less well, decide in a snap and give up quickly: ["if
things aren't immediately apparent, they go
away"](https://mailman.yale.edu/pipermail/eas-info/2005/000578.html). Short texts, nothing that
blinks, simple but not childish.

**On a computer the page of a phone annoys.** Nielsen Norman Group [watched 13
people](https://www.nngroup.com/articles/content-dispersion/) with pages made for a phone first, on a
computer: spread out, they made things harder to find, needed more scrolling and had to be kept in
mind; the same things side by side were compared at a glance. [484
comments](https://news.ycombinator.com/item?id=38025767) on it say what annoys most: [giant buttons,
hidden menus and thin columns](https://news.ycombinator.com/item?id=38026869), [a narrow strip in the
middle of nothing](https://news.ycombinator.com/item?id=38034153), [more
clicks](https://news.ycombinator.com/item?id=38030057) for the same, [zooming out to
80%](https://news.ycombinator.com/item?id=38026703) on a small laptop, and pages that somebody tried
[only on a 4K screen](https://news.ycombinator.com/item?id=38026875). For going through a list and
changing what is in it, the usual answer is the list on the left and [the chosen one on the
right](https://www.patternfly.org/patterns/primary-detail/design-guidelines), as in mail and in
Discord itself.

**Black is wanted, white on it is not.** People ask for true black on AMOLED screens. Those who
tried it with pure white text found it tiring: it glows, most of all for the many with some
astigmatism. The cure is text that is a little darker and not thin, and not a grey page.

## What follows

1. **What can be pressed has a shape, all else is text on black.** Nobody has to guess, and there
   is nothing to decorate.
2. **Four places**: Start, Channels, Posts, Settings; under the thumb on a phone. **One switch**
   adds a fifth, Developer, with everything the dashboard had before, unchanged. No second level of
   hiding, and one place to look.
3. **A wide screen shows two pages at once, and nothing new.** The same words and the same order;
   what is one press away on a phone stands beside it. With a mouse things to press are 44 pixels
   high instead of 52 and the letters 16 instead of 17. The columns begin at 1200 pixels, so that a
   laptop with 1280 has them, and lines do not get longer than they are good to read.
4. **One line says how it goes**, and what is to repair stands below it with the button that does
   it. Only what needs somebody: a site that was away for an hour is not there.
5. **One white button on a page**, for what most people came for.
6. **One question on a page** in place of a form, eight for a channel and seven for all.
7. **Undo in place of "Are you sure?"** People in a hurry press first. Only deleting a channel asks.
8. **It shows that it works.** A new site posts its newest entry at once; before, nothing came until
   the site wrote something, and that looked broken. From an empty folder to the first post on Discord
   it takes four pages and no file: connect, address, channel, on.
9. **The words of the reader**: a site, not a feed; "quiet at night", not `QuietHours`; "there is
   nothing at this address", not 404. In the language of the browser.
10. **#000, text #dedede, headings #f2f2f2**, 17 pixels, nothing to press under 44. Green works,
   yellow needs somebody, red is stopped, and nothing else has a colour.
11. **Light**: no scripts, fonts or pictures; the look is in 16 KB of CSS. A phone is not sent what
    only a wide screen shows.

## In numbers

Ten channels with 48 sites, on a phone 390 pixels wide:

| | Before | Now |
|---|---|---|
| First page: words, screens | 385, 3.8 | 207, 2.0 |
| Channels: words, screens | 287, 2.2 | 80, 1.2 |
| One channel: words | 348 | 118 |
| Fields on the way to a new site | 34 | 1 |
| Settings: fields, words | 61, 623 | 5 switches and rows, 49 |
| First page, channels, settings | 14, 11, 13 KB | 5, 7, 3 KB |
| First page, time to make | 45 ms | 9 ms |
| The same with 445 sites | 249 ms | 42 ms |

## When something is added

Does somebody need it in the first week? Then it takes the place of something else on these pages.
Otherwise it goes to the full settings. A page never gets a second white button, and the menu never
a sixth place.
