# Rust notes

**English** · [Polski](README.pl.md)

What people who write Rust services found out the hard way, read in December 2026 in the
[Rust users forum](https://users.rust-lang.org), the
[internals forum](https://internals.rust-lang.org), blogs and release notes, and what it means for
XFeeder. Every note says where it comes from and keeps two things apart: what the source says and
what was measured here. Numbers without a source are XFeeder's own (see also the
[changelog](../../CHANGELOG.md)).

| Note | What it is about | Read it before you |
| --- | --- | --- |
| [Memory and allocators](memory.md) | Why the process is bigger than its heap, what musl's allocator does, "leaks" that are none, compact forms for data that is rarely read | change how entries or history are kept, or try another allocator |
| [CPU time](cpu.md) | Finding the work that need not be done, profiles that can be trusted, hashing, regular expressions, HTML parsing; what LTO, a profile (PGO) and another allocator bring | optimise anything |
| [Async Rust with tokio](async.md) | Cancellation, `select!`, futurelock, several futures in one task, a queue behind a slow one, `Notify`, long computations, stopping a worker | write a `select!`, a timeout or a lock that is held over an `.await` |
| [Delivering messages](delivery.md) | Twice or never: what to do when nobody answers; atomic files, disk errors, limits; how Discord lays a post out | touch sending, history, the shutdown or the look of posts |
| [Running as a service](services.md) | systemd's protocol without a library, a heartbeat that means something, Docker without a shell, locks after a kill | touch the start, the stop or the deployment files |
| [A program that replaces itself](self-update.md) | Finding one's own file, changing it, going on as the new program, the way back, compiling on the server | touch the updater or start XFeeder from XFeeder |
| [HTTP and TLS](http-and-tls.md) | Timeouts, sessions, validators, limits, manners | change the HTTP client or update hyper, reqwest or rustls |
| [Dates and text](dates-and-text.md) | chrono, jiff and time; dates as feeds write them; slicing strings; encodings | read a new date format or cut a text |
| [The text of an article](article-text.md) | Finding it on a page, what a site puts around it and how that is known without a list of words, texts wrapped or escaped twice | change what a post shows |
| [Hostile and broken input](hostile-input.md) | Depth, size, panics, quadratic work, feeds that are not well-formed | write a parser |
| [Dependencies](dependencies.md) | The `arrayref` incident, waiting a week, advisories, judging a crate, compiler point releases | run `cargo update` or add a crate |
| [Testing and measuring](testing.md) | Two versions side by side on real data, damaged copies of real feeds, a replayed internet, disk errors on demand | claim that nothing changed |
| [What new Rust brought](rust-releases.md) | 1.89 to 1.100: what is worth having, and what XFeeder's minimum version (1.88) keeps out | raise the minimum version |
| [Feeds in 2026](feeds-2026.md) | What changes in a feed without news, when feeds publish, what became of Reddit, YouTube and others, what a good feed does | add a source |


## Current branch review

- [XFeeder Beta source audit](../BETA_SOURCE_AUDIT_2026-12.md) — static findings for delivery recovery, public-only networking, Discord rate limits, Scrapling, dashboard writes, feed identity and deployment hardening.
