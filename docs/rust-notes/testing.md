# Testing and measuring

**English** · [Polski](testing.pl.md) · [All notes](README.md)

How a change to XFeeder is shown to change nothing it should not.

## Two versions side by side

- **The strongest test is the old code.** Build the new parsers next to the old ones, run both
  over saved answers of 314 real feeds and pages and compare every field of 6,415 entries. The
  differences are the release notes.
- Pairs of answers from the same address, taken minutes apart, test what has to recognise "the
  same": 293 pairs, of them one with news.
- Regular expressions replaced by hand-written code are compared on tens of thousands of generated
  texts made of the pieces that matter (brackets, backslashes, line breaks, letters of two and
  three bytes), not of random letters.

## Look at what comes out

- 380 tests passed, and one evening with 230 feeds XFeeder had never seen found twelve things wrong
  in its posts. Tests ask about what somebody thought of; new input does not know what that was.
- Print one post of every feed and read it as a reader would. Then let a script look for the same
  thing everywhere: a last line that repeats in most entries of a feed, a bare address in the
  text, one picture for all entries, `&name;`, an e-mail where a name belongs.
- Every find became a rule with a number: how many entries of how many feeds, before and after.

## Damage

- **Wound real documents** instead of inventing broken ones: cut, double, swap or remove a piece at
  a random place, with a seed that is printed. Ask for properties, not results: no panic, no
  entry with another identity, no entry from a document that is not a feed.
- It found more than it was meant to: a property test for recognised answers flagged malformed
  documents, and behind them was the bug that posted whole feeds again.
- **Ask what the receiver would say**, not only whether the program is still there. Every message
  made from a wounded feed goes through a check of Discord's and Telegram's rules: lengths, empty
  parts, tags in order, addresses in full. In 1.5 million wounded feeds the program stopped at none and
  yet sent six kinds of messages that would have been refused, or a placeholder in place of a code
  block. A refused post comes back at every check, so each was a post that never arrives.
- **Real documents, not made-up ones.** 600,000 texts put together from the same awkward pieces
  found nothing; the same pieces put into 517 real feeds found the first thing within a minute. A
  real feed has the structure in which a stray `<pre>` matters: a heading, a link, a table.
- Where almost nothing at random is valid, as with dates (1 % of three million strings), fill in
  forms instead: day, month, year, time and zone each from a list with the ends of their ranges.
  That found, in the next three million, the one date that stopped the program.
- A release build does ten times as many cases. For the test it needs `panic = "unwind"`, to go on
  after a finding, and `overflow-checks = true`, since sums that overflow are silent otherwise; both
  can be set for one build with `CARGO_PROFILE_RELEASE_…`.
- A small version belongs into the repository, with the same seeds at every run: `src/broken_tests.rs`
  takes a few seconds, and `XFEEDER_BROKEN=2000` as long as one likes. Tools that watch which code a
  case reaches ([cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)) go deeper into one parser;
  they need a nightly compiler and a function per target. For "everything from the answer to the
  message" a few lines that cut, copy and insert were enough, without a dependency.
- **What this cannot find** is a message that keeps every rule and is wrong: only looking helps.

## A replayed internet

- A local proxy that answers 293 feeds from files over real TLS makes a worker's day repeatable:
  the same bytes, validators, redirects and compression for every version. The network's noise is
  gone; what is left is the program.
- **What it cannot show has to be asked of the real thing.** Discord's documentation does not
  mention the size limit in bytes, the hosts it refuses or that `nonce` does nothing for webhooks;
  an hour with a test thread did ([Delivering messages](delivery.md)). One message that is edited
  over and over measures limits without filling the thread.

## Failure on demand

- Local servers that hang up before, in and after the answer tell "not sent" from "nobody knows".
- A server on a bare socket can answer in every wrong way: random bytes, headers twice or without a
  colon, a length that is not true, compressed data cut off, 150 MB of spaces in 150 KB, redirects to
  `file:` or to themselves, 300 early hints. 22 such answers around one good feed: what counts is
  that the good one is still posted, in time, and how much memory it took (45 runs: always; 306 MB
  with several bombs at once, the 16 MB limit for each answer times what is read side by side).
- Full disks and failing `fsync` with `LD_PRELOAD`
  ([topic](https://users.rust-lang.org/t/140017)); a library that fails one call by its file name
  needs no change in the program.
- **Break it at the worst moment.** A webhook that fails for a minute is harmless at noon and not at
  18:00, when everything that waited goes out as one message. The run with restarts lost nothing;
  the one whose server failed from eight seconds before the time of the message lost 12 of 35
  entries. Where a program waits for a moment, that is the moment to pull the plug, for a minute and
  for longer than it tries.
- **Something new meets every old setting.** A rule about the age of an entry was written when
  entries went out as they came in; in a list sent once a week it threw five days of seven away. For
  each setting that says how old, how many or since when: what does it mean for this?

## Numbers

- CPU seconds and callgrind's instruction counts, not wall time; the median of an odd number of
  runs, the versions taken in turns.
- Measure a running worker, and with a state file its own build wrote: the first check after an
  update parses everything once.
- `as` from a float never panics: it stops at the ends of the type and makes 0 of NaN (since Rust
  1.45). So a price that was 0 and is 5 had risen by 9223372036854775807%, which is what infinity is
  as an `i64`. Ask what you divide by, and round after you have compared: a cent instead of 20 € is
  "−100%" when it is rounded first.
- `--release`, the same target as in production (musl and glibc differ in the allocator), and
  `black_box` around the inputs ([topic](https://users.rust-lang.org/t/140697)).
- Two checkouts must not share a target folder for tests: cargo tells what is fresh by the time of
  the files, and one of them runs the other's code without a word.
- A result that is too good is a mistake until it is explained.
