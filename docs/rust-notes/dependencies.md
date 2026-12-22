# Dependencies

**English** · [Polski](dependencies.pl.md) · [All notes](README.md)

About 185 crates are compiled for the Linux binary (337 stand in `Cargo.lock`, with other systems
and optional parts). What that means in 2026.

## What happened

- **20 August 2026, `arrayref`**: an owner's account was taken over. Version 0.3.10 added
  `proc-macro1`, one digit away from the crate everybody has, whose build script downloaded and
  ran a program. The older versions had been yanked, so Cargo itself pointed to the bad one
  ([safedep](https://safedep.io/arrayref-proc-macro1-rust-build-time-malware/)). Compiling was
  enough.
- Build scripts and procedural macros run with all your rights. A sandbox is agreed on in
  principle and waits for somebody to build it
  ([Build Security](https://internals.rust-lang.org/t/build-security/24166)).
- A private registry does not help by itself: it hands out the same archive
  ([topic](https://users.rust-lang.org/t/141994)).
- Crates written by a model compile and look finished; whether anybody stands behind them cannot
  be seen from outside ([Wild growth of crates](https://users.rust-lang.org/t/141432),
  [What is the sentiment of vibe coded crates?](https://users.rust-lang.org/t/138748)).

## Rules here

1. **Wait a week.** Taken-over releases are usually found within days. Cargo 1.100 can leave out
   young versions (`global-min-publish-age` in [`.cargo/config.toml`](../../.cargo/config.toml)).
   An advisory for the version in use is the exception.
2. **`Cargo.lock` is committed and `--locked` is used everywhere**, so nothing changes by building.
3. **Advisories are checked by CI** ([`deny.toml`](../../deny.toml), cargo-deny): known
   vulnerabilities, yanked versions, other sources than crates.io. Every exception has a reason
   beside it.
4. **No new crate for what a screen of code does.** First look at what the tree has already, and at
   features nobody uses: leaving out axum's and reqwest's removed five crates and one advisory's
   cause.
5. Before adding one: who publishes it, how old is it, how many depend on it, does it bring a
   build script, does its repository hold the same code as the archive?

## The compiler is one, too

- 1.96.1, 1.97.1, 1.98.1 and 1.99.1 each fixed wrong code from the release before. A `.0` can wait
  for its `.1`, too.
- The musl that rustup ships had two CVEs fixed in 1.95. A static binary carries its libc:
  rebuilding is the update.
