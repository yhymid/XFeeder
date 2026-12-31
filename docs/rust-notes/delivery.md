# Delivering messages

**English** · [Polski](delivery.pl.md) · [All notes](README.md)

A post must not come twice and should not get lost. Nobody can promise both; this is what is left.

## Twice or never

- After a request went out and no answer came back, **nobody can know** whether it arrived.
  Sending again risks a second post, not sending loses one. Pick one on purpose, for each step.
- What does *not* leave that doubt: the connection was never made, or an error status came back.
  hyper tells the two apart; a timeout alone does not.
- An idempotency key would settle it, where the other side has one. Discord has `nonce` with
  `enforce_nonce` for bots. **Webhooks ignore it**: two posts with the same nonce became two
  messages (tried on 22 December 2026). Telegram has nothing like it.
- A review of a webhook service in the forum lists the usual gaps: one bad delivery that takes the
  whole service down (`expect` on the way), no limit for payloads and queue, waking up by polling
  ([HookForge](https://users.rust-lang.org/t/143990)).

## Files

- Atomic replacement: a new file in the same directory (created with `create_new` and its final
  mode), write, `fsync`, `rename`, `fsync` of the directory. Leaving out one step loses the file
  in some crash.
- A file that has everything and is replaced after every item costs items times size. The first check
  of 300 feeds recorded each of them next to 2.8 MB of histories and wrote 1,441 MB. Databases let
  several changes wait for one `fsync` ([group commit](https://docs.rs/crate/fsys/0.9.8)). What may
  wait is what the next run would find out again; a post that went out is saved at once, and what
  waited goes along: 17 MB.
- The largest group among 44 security problems found in the Rust coreutils in 2026: a path checked
  in one call and used in the next. Close to it: permissions set after the file was there
  ([Bugs Rust won't catch](https://corrode.dev/blog/bugs-rust-wont-catch/)).
- Errors on disk can be tested: a library with its own `write` or `fsync`, loaded with
  `LD_PRELOAD`, fails when the test wants it to ([topic](https://users.rust-lang.org/t/140017)).

## What Discord really takes (measured on 22 December 2026)

| Rule | Limit | What happens beyond |
| --- | --- | --- |
| Text of a message, all fields together | 4000 characters (code points) | 400 |
| The whole message, addresses included | about 10,240 bytes of UTF-8 | 413; an edit gets a 500 |
| Address of a button | 512 characters | 400 for the whole post |
| Address of a picture | 2048 characters | 400 for the whole post |
| Host | letters, digits and inner hyphens, an ending of two letters or more, `localhost`, an IP | 400 for the whole post |
| A space in an address | not taken, `%20` is | 400 for the whole post |

- 4000 characters of Chinese, Japanese or Korean are 12,000 bytes: too large.
- The 400 for a message in Components V2 says only `{"components":["0"]}`, not which address it
  was. So a refused post is sent once more as its text.
- Discord fetches pictures itself, one to two seconds after the post. `loading_state` of the
  stored message says how it went: 2 loaded, 3 not; 2 with a width of 0 is not loaded either. It
  shows JPEG, PNG, WebP, GIF, AVIF, MP4 and WebM, not SVG, ICO, TIFF, BMP, HEIC, JPEG 2000 or PSD.
- A thread that does not exist: 400 with code 10003. A message that does not exist: 404 with 10008.
- `x-ratelimit-remaining` and `x-ratelimit-reset-after` come with every answer: twelve posts in a
  row paced by them met no 429. That is enough for one sender. Several with the same webhook have to
  count the posts on their way, too: the answer that says how many are left comes a quarter of a
  second after the next one has looked. Of 150 posts from five channels at once 76 were refused, and
  none once each post took its place before it went.
- A second limit belongs to the channel (or thread), for all webhooks together, and no header
  announces it: 30 posts at once and one more every 2 s. Measured with 1,200 posts on
  23 December 2026: 44 taken in the first 30 s, then 15 in every 30 s. A refusal says
  `x-ratelimit-scope: shared`, with calls left in the webhook's own bucket, and the body's
  `retry_after` is the wait in seconds (`x-ratelimit-reset-after` is still the webhook's). Whoever
  tries again after a second meets it again and again: half of all requests were refused. A bucket
  kept on this side (30 places, one back every 2 s, corrected by each refusal) meets it once.

## In XFeeder

- A post without an answer counts as sent (`Settings.RetryUnconfirmed` turns that round).
- History is written after each confirmed post, before the next one, so a crash can repeat one
  post at most.
- One worker per `cache.json`, held by a lock file.


## Beta audit: two recovery rules to fix

The static review of Beta found two places where the implementation does not fully follow the model above:

- `Journal::left()` currently treats every read or JSON parse error as an empty journal. Startup then reaches `journal.clear()`. A missing journal is normal; a malformed or unreadable journal is not. Until this is fixed, corruption can discard the only record of an ambiguous send. See [Beta source audit](../BETA_SOURCE_AUDIT_2026-12.md#p1--delivery-journal-treats-corruption-as-nothing-in-flight).
- Discord shared-resource waits longer than the in-request wait budget can fall back to the webhook bucket reset or a 15-second body cap. Discord defines `retry_after` in seconds; it must not be shortened. See [Beta source audit](../BETA_SOURCE_AUDIT_2026-12.md#p1--discord-shared-429-handling-can-retry-too-early).

These are source-review findings, not runtime reproductions. No tests were run during the audit.
