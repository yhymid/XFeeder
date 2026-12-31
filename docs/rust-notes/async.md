# Async Rust with tokio

**English** · [Polski](async.pl.md) · [All notes](README.md)

What goes wrong between two `.await`s, and the rules XFeeder follows because of it.

## Cancellation

- **A future that is dropped simply stops**, at the `.await` it was waiting at. `timeout`,
  `select!`, `try_join!` and an aborted task all drop futures. Rain's
  [Cancelling async Rust](https://sunshowers.io/posts/cancelling-async-rust/) separates two
  questions: is a future *safe* to cancel (nothing is lost in it), and is the *program* still
  correct when it happens?
- **The classic loss:** `timeout(5s, tx.send(msg))`. On a full channel the message is dropped
  together with the future. Reserve a place first (`tx.reserve()`), then send.
- `write_all` does not tell how much it wrote when it is dropped; `write_all_buf` keeps the
  position.
- Work that has to finish goes into its own task: dropping a `JoinHandle` does not stop it.
- To find out about your own function, look at its `.await`s: is it correct if it ends at any of
  them ([topic](https://users.rust-lang.org/t/138050))?

## `select!` and futurelock

- `select!` drops the branches that lost, *but only the ones it owns*. With `&mut future` in a
  branch the future stays alive and is no longer polled. If it holds a place in the queue of a
  fair lock (tokio's `Mutex`, a semaphore, a full channel) and another branch waits for the same
  lock, everything stands still. Oxide calls it
  [futurelock](https://rfd.shared.oxide.computer/rfd/0609); an unfair lock only makes it rarer.
- The rule that comes out of it: in a `select!` with `&mut future`, or while a
  `FuturesUnordered` holds unfinished work, do not `.await` anything that may need what those
  futures hold ([Alice Ryhl's answer](https://users.rust-lang.org/t/137188)).
- One `&mut future` that is still wanted afterwards is fine when the branch that won goes on
  polling it.

## Several futures in one task

- `buffered(n)` reads ahead only while the loop waits for its next item. While the loop's body runs,
  nobody polls the others: requests run into their timeouts, servers hang up on handshakes that
  nobody finishes ([futures-rs #2387](https://github.com/rust-lang/futures-rs/issues/2387)), and a
  body that waits for something one of them holds never ends. Boats draws it in
  [poll_progress](https://without.boats/blog/poll-progress/), Jack O'Connor calls it
  [snoozing](https://jacko.io/snooze.html).
- Two ways out: a task for each (`spawn`, so everything owned and `'static`), or a loop that polls
  the others while its body runs. The second is a few lines of `poll_fn` and needs no crate.
- Results in order mean that the slowest one sets the pace, because the places fill up with results
  that wait for it. Count only what is still running against the limit, and let the others pass one
  that takes too long.
- `iter().map(|url| async { … })` over references inside a spawned future ends in "implementation
  of `FnOnce` is not general enough". That is a limit of the compiler
  ([#110338](https://github.com/rust-lang/rust/issues/110338)); going over the indices avoids it.

## One behind the other

- A queue with one place is as slow as its slowest member. XFeeder checks one channel at a time; with
  20 feeds of a site that takes requests and never answers in one channel (three attempts of 15
  seconds each), the channel behind it was not checked once in ten minutes. A second place only
  needs a second channel of that kind.
- What helped: whoever has been waiting for three seconds no longer counts for the limit, and a second,
  small limit for those keeps the memory in bounds. The entries behind the slow channel came after 35
  seconds (median), as without the trouble.
- Trying again at once is for accidents. When a site has failed twice in a row through all attempts,
  the next addresses get one attempt until it answers again: 154 requests instead of 450 for 50
  feeds with HTTP 503. Not asking at all would have missed the few answers there were: one in six
  from YouTube on 26 December 2026.
- More at once shows what was right only one at a time. Two tasks saw the same last place in the
  limit of a webhook, and a solver that opens a browser for each page got two of them. Before raising
  such a number, list what the old order kept apart by itself.

## Smaller things

- `Notify::notify_one` leaves a permit when nobody waits yet; `notify_waiters` does not, but wakes
  every `notified()` that was already created, polled or not
  ([topic](https://users.rust-lang.org/t/137716)).
- `block_in_place` with a `block_on` inside gains nothing: the inner future is cooperative or it is
  not ([topic](https://users.rust-lang.org/t/139327)). Long computations go to `spawn_blocking`.
- Yielding more often improves latency, batching improves throughput; a long poll that nobody waits
  for is harmless. Every `tokio::fs` call is a trip to the blocking pool; tiny tasks do not pay
  ([dial9](https://dial9-rs.github.io/blog/principles-for-fast-tokio-applications/)).
- A future is as large as everything that lives across its `.await`s
  ([Async Rust never left the MVP state](https://tweedegolf.nl/en/blog/237/async-rust-never-left-the-mvp-state)).

## In XFeeder

- Every `select!` was read for futurelock on 22 December: none waits for a lock in a branch while
  another future of the same task may hold a place in its queue.
- A channel reads several feeds at once in its own task (`ahead.rs`): in the order of the config, one
  per site, and the posts of one feed go out while the next ones are read. On 23 December a round
  of 666 sources took 160 s one by one and 81 s with four at a time; channels with many sites went
  from 82 to 20 s and from 28 to 10 s, the one with 203 feeds of one site stayed as it was.
- Stopping has two stages. `stop` ends the schedule, a post on its way may finish (up to the
  shutdown grace); `cancel` ends everything. A post cut off in between would be neither sent nor
  not sent, see [Delivering messages](delivery.md).
- The two files a crash must not damage are written by `spawn_blocking`, and the lock for the
  order of writes is taken before the state is read: read first, a writer that waited would write
  older state over newer.
- `std::sync::Mutex` for data, held for a few lines and never over an `.await`; tokio's `Mutex` only
  where the order of whole operations matters.
