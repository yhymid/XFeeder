# The text of an article

**English** · [Polski](article-text.pl.md) · [All notes](README.md)

A post shows a few hundred characters of an article. A feed gives them with the site's own noise
around, or gives only a title, and then the page has to be read. What helps to find the text, and
what was measured on some 12,000 entries of 526 feeds and 342 pages.

## Ready-made extractors

- Most Rust crates are ports of Mozilla's reader mode: they score elements by how much text and how
  few links they hold ([dom_smoothie](https://docs.rs/crate/dom_smoothie/latest),
  [readabilityrs](https://github.com/theiskaa/readabilityrs),
  [libreadability](https://docs.rs/libreadability)).
- [rs-trafilatura](https://docs.rs/rs-trafilatura) first decides what kind of page it is (article,
  forum, product, documentation, …) and has rules for each. Its author reports an F1 of 0.859 on
  1,497 pages of all kinds, against 0.792 for the Python original. It also says how sure it is of a
  result, which is a good idea for a program that can do without the text.
- None is in XFeeder: a post needs the first paragraphs, not the whole article in good order, and
  the parser (html5ever) is there already. Not compared with these crates on XFeeder's pages.

## Where the text is

- `<article>` or `<main>` is right on most pages. The traps: several `<article>` (one per section, or
  teasers of others), a quotation that is longer than the post around it, a forum topic whose
  longest answer beats the question.
- Pages without paragraphs often hand the whole text to search engines (`articleBody` in JSON-LD).
  Look at `isAccessibleForFree` first.
- A page is read up to a limit (1 MB here). The last piece is then cut in the middle and is better
  left out.

## What is not the text

The rules that lasted do not know words, but places and shapes:

- **Where a link leads.** A last line whose only links go to the post itself or to the site's front
  page says "The post X appeared first on Y", in every language.
- **What repeats.** A first or last sentence that a third of a feed's entries have is the site's, not
  the article's. On pages the paragraphs of the site's last two articles are enough, kept as hashes.
  Two exceptions: a paragraph whose words repeat but whose link differs each time, and a disclosure
  of advertising, which has to stay.
- **What the reader sees elsewhere.** The date, the author, "3 min read": a post shows the first two
  below. Only when they are the same, though. "Winter Update – 22 December 2026" looks just like
  "Jane Doe – 22 December 2026".
- **What the element is.** `<nav>`, `<button>` and `<svg>` in a feed are a table of contents, "Copy to
  clipboard" and a diagram whose letters come one by one. A button in the middle of a sentence is
  part of it.
- **Lists of class names** (`related-posts`, `share`) help, with a limit: nothing that would take the
  greater part of the text away.

## Plain text

- A line break every 72 characters (mails, commit messages) is not the author's. It belongs to the
  wrapping when the next word had no room before it; measured by the longest line of the text. Lists,
  quotes, code and "Name: value" keep their lines.
- Text escaped twice shows `&apos;`. Decoding once more is safe only where it cannot be meant, as
  between two letters: articles about HTML are full of real entities.

## How to work on such rules

- Keep the feeds and pages on disk and compare every text before and after a change, side by side.
  Nearly every rule also changed something that nobody had thought of, and was narrowed after the
  first comparison: "Updated Steamworks & Steamclient" is no "Updated by", a line that is only a link
  is no wrapped sentence.
- Read the result as a reader does, in the chat. "Comments" as the whole text of a post, or "2 min
  read" as its first line, are errors that no test had looked for.
- What identifies an entry must never go through these rules. XFeeder knows entries without a link by
  a hash of their short text, which therefore stays as the feed has it.
- A switch for all of them (`Settings.TidyPosts`), and a test that the texts with the switch off are
  those of before.

## In XFeeder

`src/full_text.rs` (pages), `src/parsers.rs` (`without_edges`), `src/refrain.rs`, `src/byline.rs`,
`src/wrapped.rs`, `src/discussion.rs` and `src/text.rs`.
