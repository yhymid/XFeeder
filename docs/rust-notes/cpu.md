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

## Tried and not taken

- FxHash instead of SipHash for recognising answers: 5 % of a check without news. 293 feeds asked
  every half an hour cost about 12 seconds of CPU a day now, so this would save half a second.
- `zlib-rs` instead of `miniz_oxide` for gzip: decompression is 13 % of a check without news, so
  5 to 7 % could be won, with a decoder that has much `unsafe` code and reads untrusted input.
