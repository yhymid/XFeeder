# A program that replaces itself

**English** · [Polski](self-update.pl.md) · [All notes](README.md)

XFeeder updates itself since January 2027 (`src/update.rs`). What others say about that, what was met
on the way, and how it is done here.

## Finding one's own file

- `std::env::current_exe()` reads the link `/proc/self/exe`. When the file was replaced while the
  program runs, by a package manager or by `install`, the link says `/opt/xfeeder/xfeeder (deleted)`,
  and a path with these words leads nowhere. Starting `/proc/self/exe` itself works: the system opens
  the program that runs, moved or deleted
  ([topic](https://users.rust-lang.org/t/poc-for-a-self-reloading-rust-program-that-modifies-itself/138339)).
- Met here: the dashboard starts `xfeeder preview` for its button "Test". After a new program was
  moved over the old one the button did nothing until the next restart, and "installed 3 s ago" had
  become "installed –". `update::running()` is the program that runs, `update::installed()` the path
  it had at the start; nothing else in the source asks for either.

## Changing the file

- The new file is written next to the old one and renamed over it: a rename within one file system is
  done at once, so nobody ever finds half a program. Writing into a running program is refused
  (`ETXTBSY`).
- Who can replace the program owns the process, so in the topic above somebody asks for an installer
  apart from the application. Here the new program goes into `updates/`, a folder of the user that
  XFeeder runs as, the systemd units may stay without the right to write where it is installed, and
  a program in that folder is only started when nobody but this user and root can have put it there.
- A file that a package manager owns is better left to it
  ([podup](https://docs.rs/crate/podup/1.1.0/source/internal/update/install.rs) refuses, and names the
  package manager).

## Going on as the new program

- `exec` keeps the process: the same PID, so systemd notices nothing and no unit has to change. What
  is not marked close-on-exec is kept, too: the dashboard hands its listening socket over by number in
  a variable, and who connects in between waits in its queue. 63 requests during a change were all
  answered, the slowest after 0.05 s.
- Rust opens files and sockets with close-on-exec; one that is to live on has to lose the mark
  (`fcntl(F_SETFD)`), and the next program has to put it back.
- Threads end with the `exec`, without running any `Drop`. So the worker stops first as it does on a
  signal: the post that is under way is finished and the state written.
- Variables go along, too, and on to every program started later. What was a word to the next
  program only (the number of the socket, the path of the installed program) is taken out of the
  environment as soon as it is read, before there is a second thread.

## When the new one does not work

- "It compiled" and "it starts" are not enough. A program is told to check the real `config.json`
  before it is used, and counts as good after two minutes of running.
- Somebody has to give it up who does not crash with it. The installed program has the first word at
  each start: it counts the starts of the new one before it lets it take over, so also one that
  cannot even begin is given up after three.
- The way back is the old file, which is kept, not a download.
- Whoever installs another program by hand means it: the note that names the update says for which
  installed program it was made, and is void for another.

## Compiling on the server

- Optimising across crates (LTO) costs most and brings a feed reader next to nothing. On two cores:

| Profile | From nothing | The next time | Memory | 530 feeds (CPU time) |
| --- | --- | --- | --- | --- |
| as the releases (LTO, musl) | 224 s | 224 s | 1.8 GB | 2.4 s |
| without LTO | 195 s | 118 s | 1.7 GB | 1.6 s |
| `opt-level = 1`, 256 units | 117 s | 50 s | 1.3 GB | 2.2 s |

- The two without LTO are faster because of glibc's allocator: with the same one LTO brings 3 %
  ([CPU time](cpu.md)). XFeeder takes the second row, and the third where less than 2.5 GB are free.
- A compiler is a large guest: lowest priority for processor and disk, `oom_score_adj` at its highest,
  so that it is what the system ends when memory runs out, and never the worker.
- A program made there uses glibc's allocator instead of musl's, with a heap for each thread. One
  heap and a fixed limit for large pieces (`mallopt`) brought it from 107 to 62 MB
  ([Memory](memory.md)).
