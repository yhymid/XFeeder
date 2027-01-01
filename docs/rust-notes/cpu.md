# CPU time

**English** · [Polski](cpu.pl.md) · [All notes](README.md)

Where a feed worker's time goes, and how not to fool yourself while measuring it.

## What others found

- **First make sure there is a problem.** Somebody who looks for red flags in a tokio service finds
  them; work backwards from a number that matters
  ([Principles for fast tokio applications](https://dial9-rs.github.io/blog/principles-for-fast-tokio-applications/)).
- **"100 times slower without the profiler"** turned out to be a script that did not pass
  `--release` on ([topic](https://users.rust-lang.org/t/138694)). Results in picoseconds mean that
  the compiler removed the work: `black_box` belongs around the *inputs*
  ([topic](https://users.rust-lang.org/t/140697)).
- **The default `HashMap` hashes slowly on purpose** (SipHash, against crafted collisions). Compare
  the table and the hash separately before blaming either
  ([topic](https://users.rust-lang.org/t/140941)). For short keys that nobody can choose,
  `rustc-hash` or `foldhash` are the usual answer.
- **Allocations are work.** In rustc, ten allocations fewer per million instructions gave about 1 %
  ([The Rust Performance Book](https://nnethercote.github.io/perf-book/heap-allocations.html)).
- What Rust's safety costs, feature by feature, is collected in
  [slides and materials by yugr](https://github.com/yugr/rust-slides).

## In XFeeder (22 December 2026)

- **The biggest gain was work that need not be done.** Of 293 feeds asked twice without news, 238
  answered with other bytes. Recognising them ([`essence.rs`](../../src/essence.rs)) took a check of
  all of them from 1.9 s to 0.4 s. No faster parser comes near that.
- Profile the *running* worker, not its start: in a first pass half the time is parsing, in later
  ones it was looking at pages three times, comparing finished history and writing files.
- `callgrind` counts instructions and repeats itself to a fraction of a percent on a busy machine;
  milliseconds do not. A run costs about 50 times the time.
- Parsing the first 256 KB of a web page as HTML takes 1 to 8 ms. Looking for the few things that
  matter in the text first takes 0.1 to 0.9 ms.
- **Writing can cost more than reading.** The feed store was serialised through `RawValue`, which
  parses the text it is given: 10 MB parsed again for every write, a tenth of the instructions of
  the running worker. Copying the text takes a tenth of that. The same for ids that need no
  escaping: check the whole string first (a loop without an early exit is vectorised), then copy
  it.
- **Inclusive costs of a recursive function add up more than once.** callgrind showed that write as
  a third of everything; the total after the change said a tenth. Trust the total.
- Hashing 150 KB: SHA-1 0.9 GB/s in software and 2.0 GB/s with CPU support, SipHash 5 GB/s, FxHash
  20 GB/s. For recognising an answer the standard library's SipHash is fast enough.
- Regular expressions: a bounded repetition of a Unicode class (`\w{0,300}`) compiles to hundreds
  of kilobytes; a pattern that begins with plain letters is searched with SIMD; asking for capture
  groups searches a second time.

## The texts of posts (25 December 2026)

Reading 526 saved feeds and making the posts of their 13,322 entries took 43.3 billion instructions
in the morning and 22.1 at noon, with the same posts:

- **Read only what is shown** (40.9 → 27.1). A post shows 4,000 characters, a feed may have the whole
  article. The HTML is read up to a place where the text before it is the same with or without the
  rest: the end of a paragraph outside of links, tables and quotes
  ([`beginning.rs`](../../src/beginning.rs)). 32 of 71 MB for the posts, 10 of 68 for the summaries.
- **`<h2>(.*?)</h2>` reads what it finds twice** and starts again for each tag without an end. A loop
  that goes from `<` to `<` and looks at the name does the same work once (27.1 → 22.1, with nine
  more patterns that most lines have no sign of).
- **Rules add up.** Twelve new ones, each of which looks at every text, cost 12.9 % in an afternoon.
  Asked first whether the text has their sign at all, they cost 3.4 %. A loop over 64 bytes becomes
  SIMD code only without early exits: `|` and `&` instead of `||` and `&&`, one `if` at the end.
- **`str::find` with a character** looks at 16 bytes at a time and at the first and last ones one by
  one. Between two tags there are some 50, so the ends are most of the work. The `memchr` crate,
  which `regex` brings along, takes 32: 1.3 % of all the work saved in seven places.
- **A copy to compare in small letters** (`text.to_lowercase()` of a whole post to find `[/list]`) was
  1 % of the work: find the places first, then compare the few letters with `eq_ignore_ascii_case`.
- **Side by side.** The old code stays in the tests as the measure for the new: 59 million calls on
  random texts, made of the signs the code looks for, found what 13,322 real entries did not have.

## Tried and not taken

- FxHash instead of SipHash for recognising answers: 5 % of a check without news. 293 feeds asked
  every half an hour cost about 12 seconds of CPU a day now, so this would save half a second.
- `zlib-rs` instead of `miniz_oxide` for gzip: decompression is 13 % of a check without news, so
  5 to 7 % could be won, with a decoder that has much `unsafe` code and reads untrusted input.
- **A profile-guided build** (PGO, 1 January 2027). In the
  [internals forum](https://internals.rust-lang.org/t/profile-guided-optimization-how-well-does-it-work-for-you/11108)
  nobody gained more than 4 %, most nothing beyond link-time optimisation. Here it was more:

| Program | 530 feeds, 5 times | Worker, 668 feeds and pages, 5 minutes | Its memory |
| --- | --- | --- | --- |
| release (musl, LTO) | 2.51 s | 11.4 s | 56 MB |
| the same, guided by a profile | 2.28 s (-9 %) | 10.2 s (-11 %) | 54 MB |
| glibc's allocator, LTO | 1.61 s (-36 %) | 8.0 s (-30 %) | 64 MB |
| glibc's allocator, no LTO | 1.66 s (-34 %) | | |

  A release would need `llvm-tools`, a second build, a run with some hundred saved feeds in
  between, and could not be built again bit for bit without the profile. For one second of CPU a day
  that is too much. Worth trying first if the time ever matters: it takes `-Cprofile-generate`, a
  worker that ends by itself (the profile is written at its end), `llvm-profdata merge` and
  `-Cprofile-use`, and nothing in the source.
- **What costs is the allocator, not the compiler.** Link-time optimisation brings 3 %, a profile
  9 %, another allocator a third ([Memory](memory.md) says what it asks for).
