# Hostile and broken input

**English** · [Polski](hostile-input.pl.md) · [All notes](README.md)

Everything a feed worker reads was written by somebody else, and much of it is not well-formed.

## What can stop the program

- **Depth.** Recursive parsers, and even dropping a deep tree, use the stack; running out of it
  is not a panic but the end of the process. Limit the depth while parsing
  ([topic](https://users.rust-lang.org/t/142030)): nobody needs ten million levels.
- **A limit can be walked around.** serde_json before 1.0.157 with the `raw_value` feature parsed a
  text nested in texts layer by layer past its own limit
  ([RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)). One feed could stop
  the worker. Features nobody uses are switched off since then.
- **Size.** Compressed answers grow; count bytes after decompression.
- **Panics** in a worker with `panic = "abort"` end it. No `unwrap` on something from outside, no
  index from a number in the input, no slicing by a computed offset. And some that do not look like
  one: `+` and `-` with dates and instants (`checked_add`, `checked_sub_signed`) and
  `Duration::from_secs_f64`, for negative numbers, NaN and too large ones
  ([documented](https://doc.rust-lang.org/std/time/struct.Duration.html#method.from_secs_f64);
  `try_from_secs_f64`). "31 Dec 262142 23:59:59 HST" is a date for chrono, and ten hours later is
  none.
- **Quadratic work.** Searching the rest of the document for each opening tag, or compiling a
  pattern per item, is fine for 20 items and minutes for 5,000.

## When it stops nevertheless

- systemd starts the worker again, it reads the same feed and ends again: one feed keeps all the
  others from being posted, and the panic's message does not say which one.
- `panic = "unwind"` and a `catch_unwind` around the work on a feed would contain it. That makes
  XFeeder 1.4 MB (10 %) bigger, and it changes what a panic elsewhere does: a tokio task that
  panics is only an `Err(JoinError)` for whoever waits for it, easily passed over, and then a channel
  is silent for ever. An end that everybody notices is better.
- So the program still ends, but says at which feed: the work on it runs in a scope of
  `tokio::task_local!`, and a panic hook, which runs on the thread that panicked before anything is
  taken apart, can read it. It writes the address to a file, and the next start leaves that feed
  alone for some hours (`src/stopper.rs`).
- In the hook `writeln!(io::stderr(), …)`, not `eprintln!`, which panics itself when stderr is closed,
  and no lock that the one who panicked may hold.
- Running out of stack or memory calls no hook. Against those only limits help.

## Broken XML that people really publish

- One bare `&`, a tag that is not closed, a control character: the usual XML parser gives up on
  the whole document. XFeeder then reads it **entry by entry with the same parser**, so the
  good entries come out exactly as from a good document.
- Why that matters: a second, looser parser reads links a little differently (`&amp;` kept,
  tracking parameters not removed). The entries get other identities, and the whole feed is posted
  again. That happened with SteamDB and Final Fantasy XIV.
- Check it by wounding real feeds: 6 kinds of damage in 43 feeds, 3,195 entries, and every
  identity has to stay ([Testing and measuring](testing.md)).

## Pages that are no feed

- A challenge page, a login wall and a parked domain all come with status 200. Tell them by what
  they contain, before anything takes them for an article, and never by one word alone: articles
  about Cloudflare mention Cloudflare.

## Trust

- Text from a feed must not mention people (`allowed_mentions`), must not close a link or a code
  block early, and an address in it is not a reason to connect to a private network.
