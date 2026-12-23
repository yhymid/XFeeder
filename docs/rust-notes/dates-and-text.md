# Dates and text

**English** · [Polski](dates-and-text.pl.md) · [All notes](README.md)

A feed reader is mostly a program that reads other people's dates and cuts other people's texts.

## Dates

- **Which crate** was asked again in December 2026
  ([How're you parsing dates?](https://users.rust-lang.org/t/144085)). `time` is maintained by the
  same person for seven years, [jiff](https://burntsushi.net/jiff/) reached 1.0 in November and
  promises to stay compatible, chrono is listed as unmaintained in RustSec although 0.4.46 came
  out on 10 December. What people ask of such a crate: many users, someone who fixes it, a person
  who reads the changes.
- XFeeder stays with chrono for now: it needs UTC, a fixed offset and the machine's zone, no
  calendar arithmetic across clock changes.
- **Parse strictly, then widen by what was seen**, not by guesses. `05/06/2026` is May or June; a
  wrong month can send an old entry as new, an entry without a date only loses its place in the
  order.
- Formats seen in feeds that RFC 822 and RFC 3339 do not cover: a one-digit hour, no zone,
  `2:30 p.m.`, the year at the end (`Wed Dec 16 14:30:00 +0000 2026`), `16.12.2026`, month names in
  the site's language, Unix times in seconds, milli-, micro- or nanoseconds (told apart by size).
- Dates that mean "none": `0001-01-01`, 1900, 1.1.1970, the year 9999. Also `Dec 2026` and a
  version like `26.12.1` look like dates to a lenient parser.

## Text

- **`&text[..n]` panics inside a letter.** The oldest complaint about Rust strings came up again
  ([topic](https://users.rust-lang.org/t/141915)): byte offsets are right for what a search
  returned and wrong for a number you made up. Use `get(..n)`, `char_indices`, or
  `floor_char_boundary` (1.91).
- **Count the unit the other side counts.** Discord's 4000 are code points, its 10 KB are bytes,
  Telegram's 4096 are UTF-16 units after its markup is taken away.
- A bug from this project: cutting after a backslash turned the escape into one for the "…".
  Whoever cuts escaped text has to look at what is left at the edge.
- **A table in a library can be wrong.** `quick_xml::escape::resolve_html5_entity` (0.41.0) gives
  the wrong character for 444 of its 2,026 names: code points of three hexadecimal digits lost
  the last one. `&pi;` becomes `<`, and `&lstrok;` or `&eogon;` a control character. A test with
  `&eacute;` and `&rarr;` sees nothing of it; comparing all names with the standard's list
  (Python has it as `html.entities.html5`) took a minute. html5ever's table is right.
- What HTML shows as small print runs into the text once the tags are gone: a footnote's number
  turned "1000" into "10002", a heading got a `¶`, a link around a picture became its address.
- Encodings: a byte order mark wins, then valid UTF-8, then what the header or the document says.
  UTF-16 without a mark is found by its zero bytes, else it is text full of NULs.
- Case-insensitive comparison of ASCII names needs no `to_lowercase`:
  `eq_ignore_ascii_case` allocates nothing.
- `regex`: `\d`, `\w` and `.` are Unicode in a `&str` pattern. `[0-9]` is what is usually meant, and
  compiles to a fraction of the size.
