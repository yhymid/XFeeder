# What new Rust brought

**English** · [Polski](rust-releases.pl.md) · [All notes](README.md)

XFeeder builds with Rust 1.88 or later and is released with the current stable. From the
[release notes](https://github.com/rust-lang/rust/blob/master/RELEASES.md) of 1.89 to 1.100, what
matters here.

## Comes by itself with a newer compiler

| Version | What | For XFeeder |
| --- | --- | --- |
| 1.90 | `lld` links on `x86_64-unknown-linux-gnu` | faster test builds |
| 1.93 | musl 1.2.5 instead of 1.2.3 | the static binary's resolver falls back to TCP for long DNS answers |
| 1.95 | musl with fixes for two CVEs | reason enough to rebuild a static binary |
| 1.97 | new symbol names (v0) | readable generic names in profiles |
| 1.96.1, 1.97.1, 1.98.1, 1.99.1 | each fixes a miscompilation | release with a `.1` when there is one |
| 1.100 | Cargo leaves out versions that are too young | on, see [Dependencies](dependencies.md) |
| 1.100 | Cargo lint for unused dependencies | `[lints.cargo]`, worth trying before a release |

## Would need a higher minimum version

| Version | What | Where it would help |
| --- | --- | --- |
| 1.89 | `File::lock` | the lock on `cache.json`, now through `libc` |
| 1.91 | `str::floor_char_boundary` | cutting texts at a byte limit |
| 1.91 | `strict_add` and others | arithmetic that must not wrap, said in the code |
| 1.94 | `<[T]>::array_windows` | looking for short byte patterns |
| 1.95 | `if let` guards in `match` | the long matches in the parsers |
| 1.96 | `assert_matches!` | tests of errors |
| 1.98 | `String::from_utf16le` | feeds in UTF-16, now through `encoding_rs` |
| 1.100 | `Allocator` for `Vec` and `Box` | an arena per parsed feed |
| 1.100 | `DropGuard` | cleaning up a temporary file on every way out |

None of these is worth shutting out whoever builds with the compiler of a stable distribution.
Already in use at 1.88: `let` chains, `LazyLock`, `is_none_or`, async closures.
