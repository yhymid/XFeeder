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
- Full disks and failing `fsync` with `LD_PRELOAD`
  ([topic](https://users.rust-lang.org/t/140017)); a library that fails one call by its file name
  needs no change in the program.

## Numbers

- CPU seconds and callgrind's instruction counts, not wall time; the median of an odd number of
  runs, the versions taken in turns.
- Measure a running worker, and with a state file its own build wrote: the first check after an
  update parses everything once.
- `--release`, the same target as in production (musl and glibc differ in the allocator), and
  `black_box` around the inputs ([topic](https://users.rust-lang.org/t/140697)).
- A result that is too good is a mistake until it is explained.
