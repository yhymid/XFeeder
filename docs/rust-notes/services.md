# Running as a service

**English** · [Polski](services.pl.md) · [All notes](README.md)

A worker that runs for months is started, watched and stopped by something else: systemd, Docker, a
person. What they need to know and how a Rust program tells them without a library.

## Telling systemd

- With `Type=notify` systemd waits for the word that the service is ready, and `$NOTIFY_SOCKET`
  names where to send it: one datagram with lines like `READY=1`. An address that begins with `@`
  is an abstract socket (a zero byte instead of the `@`); without the variable there is nobody to
  tell and nothing to do
  ([sd_notify(3)](https://www.freedesktop.org/software/systemd/man/259/sd_notify.html)). The page
  also has two short versions of its own to copy, in C and Python.
- In Rust the standard library is enough: `UnixDatagram::unbound()`, `send_to` for a path and
  `SocketAddr::from_abstract_name` for the other kind. Who prefers a crate finds
  [sd-notify](https://docs.rs/sd-notify), which has no dependencies. Its function that also removes
  the variable is `unsafe`, as every change of the environment is since the 2024 edition: call it
  before the runtime starts its threads.
- Also useful: `STATUS=` (a line for `systemctl status`), `STOPPING=1`, `EXTEND_TIMEOUT_USEC=` when
  a start or a stop takes longer than the unit allows, `WATCHDOG=trigger` to report an error at once.
- A helper that sends the word and ends right away may not be heard: systemd looks up who sent it,
  and by then nobody is there. The process itself should send it.
- Going back to a version that does not know the protocol needs `Type=simple` again, or systemd
  ends it after the start's time limit. Worth a line in the release notes.

## A heartbeat has to mean something

- With `WatchdogSec=` systemd restarts a service that has not sent `WATCHDOG=1` in time. The usual
  helper sends it from a timer task, a loop of a few lines
  ([one of many](https://docs.rs/crate/fsmon/0.4.6/source/src/watchdog.rs)). That shows that the
  runtime still turns timers. A worker whose only useful task waits for ever on a lock or an answer
  passes such a check.
- Two ideas that go further: a thread outside of tokio that looks whether tasks finish
  ([nano-watchdog](https://docs.rs/crate/nano-watchdog/latest)), and asking tokio which of its
  threads neither runs a task nor sleeps: that one is stuck
  ([tokio#6370](https://github.com/tokio-rs/tokio/pull/6370)).
- What works for a feed worker is to count what it is there for. XFeeder's own thread sends the
  heartbeat only while the scheduler goes round and, when channels are being checked, some request,
  answer or post has happened in the last half hour. Quiet hours without any work are no fault, so
  the clock only counts while something is under way.
- Half of `WatchdogSec` between two heartbeats leaves room for one that comes late.

## Docker without a shell

- `HEALTHCHECK CMD curl …` runs through `/bin/sh`, and a distroless or `scratch` image has neither
  that nor curl ([how to](https://guidebook.devops.uis.cam.ac.uk/howtos/containers/write-a-healthcheck-for-a-distroless-image/)).
  The form with brackets starts a program directly.
- Which program? One can add a small one, from
  [some 75 KB in C](https://hub.docker.com/r/tarampampam/microcheck) to
  [1.2 MB in Rust with TLS](https://github.com/cryptaliagy/httpget); curl and what it needs are
  6 MB. Better is one that is there: a subcommand of the application itself
  ([a list of preferences](https://oneuptime.com/blog/post/2026-07-29-chainguard-healthcheck-no-curl-shell/view)).
- A worker has no port to ask. XFeeder writes its state into a file anyway, for
  the dashboard; `xfeeder health` reads it and says in a line what is wrong, with exit code 0 or 1.
- A process with number 1 gets no default action for SIGTERM: without a handler `docker stop` waits
  ten seconds and kills it.

## Locks and kills

- An advisory lock (`flock`, `File::try_lock` since Rust 1.89) goes with the process that holds it,
  also after `kill -9`, so a lock file never has to be cleaned up.
- But not in the same instant: a killed process lets go of its files when the kernel gets to it. A
  new worker started right after the kill found the lock taken, in one of 30 chance runs with
  60 steps each. It now tries for two seconds before it says that another one is running.
- What has to survive a kill is written before the step it describes: a note "this post is going
  out" stands in a file while the request runs. The next start finds it and knows that nobody can
  say whether the post arrived ([Delivering messages](delivery.md)).

## In XFeeder

- `src/alive.rs`: the protocol and the check, 175 lines, no dependency. `Type=simple` works as
  before.
- `xfeeder health` in the images' `HEALTHCHECK`, once a minute.
- Stops: SIGTERM ends the waits at once, lets a post under way finish and writes the state.
