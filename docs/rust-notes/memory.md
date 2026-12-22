# Memory and allocators

**English** · [Polski](memory.pl.md) · [All notes](README.md)

Why a Rust process holds more memory than its data, and what helps.

## What others found

- **The heap and the process are different sizes.** Rust frees early, but to the allocator; giving
  pages back to Linux is the allocator's decision, and one small live allocation keeps its whole
  page ([Understanding memory releasing](https://users.rust-lang.org/t/141414)). A heap profiler
  sees neither that nor memory taken directly with `mmap`; `/proc/<pid>/maps` shows both
  ([Bevy's memory not in heap profilers](https://users.rust-lang.org/t/142109)).
- **Most "leaks" are something else**: buffers that grew to the largest request once and never
  shrink, maps without a limit, reference cycles, `Box::leak`. A straight line up is a leak; steps
  that level off are high-water marks
  ([Where to look for memory leaks](https://users.rust-lang.org/t/138992)).
- **musl's allocator is small and frugal, and slow under many threads.** One reported benchmark on
  many cores took 1.18 s instead of 0.17 s, with 200,000 context switches around its lock
  ([Default musl allocator considered harmful](https://nickb.dev/blog/default-musl-allocator-considered-harmful-to-performance/)).
  Moving a tokio service from glibc's allocator to jemalloc cut its median (de)serialisation time
  by more than half
  ([Allocator contention in a tokio service](https://dial9-rs.github.io/blog/allocator-contention-in-a-tokio-service/)).
- **Empty fields cost too.** A `String` takes 24 bytes even as `None`; boxing the structs that are
  mostly absent, and reading JSON differently, took one program from 895 MB to 420 MB
  ([Box to save memory](https://dystroy.org/blog/box-to-save-memory/)).
- **Data that is seldom read wants a compact form.** Brave put its ad filters into one FlatBuffer
  instead of `Vec`s and `HashMap`s: 75 % less memory, about 45 MB
  ([Brave](https://brave.com/privacy-updates/36-adblock-memory-reduction/)).

## In XFeeder

- Saved entries are kept as their JSON text, not as a tree of `Value`s (2.4 times smaller), and the
  delivery history as one string per feed (2.3 times smaller). Both are read only when a feed has
  news. The posts remembered for later edits likewise: 5.1 MB instead of 8.9 MB for 2,000.
- The static binary uses musl's allocator with two worker threads, so there is little to contend
  for. jemalloc was measured on 18 December: 22 % less CPU, but a peak of 62 MB instead of 39 MB.
  Since checks without news allocate very little now, the gain is smaller still.
- 293 feeds in a running worker: 35 MB resident, of it 10 MB of saved entries.

## Rules of thumb

1. Look at `VmRSS` and `VmHWM` over an hour of real work before changing anything.
2. For *where*, use DHAT (allocation sites) or massif (what is live at the peak).
3. Fewer allocations help every allocator; another allocator helps only the ones you kept.
4. Rust 1.100 made custom allocators for `Box` and `Vec` stable: an arena per parsed feed becomes
   possible once the minimum version allows it.
