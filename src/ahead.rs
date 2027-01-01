//! The feeds of a channel are read a few at a time (`Settings.MaxConcurrentFeeds`).
//!
//! One after another, a check of 70 feeds took over a minute, and a server
//! that does not answer held up every feed after it. What is new is still
//! posted one feed at a time and in the order of the config; only a feed that
//! takes long is overtaken. Feeds of one site take turns: to a site nothing
//! changes. One that waits for its turn takes no place meanwhile, so five feeds
//! of a silent site hold up nobody else.

use std::collections::{HashMap, VecDeque};
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{Instant, Sleep};

/// After this time a feed no longer keeps the ones behind it waiting.
pub const PATIENCE: Duration = Duration::from_secs(3);

/// So many feeds wait for the turn of their site, and the next one waits for
/// a place again: each of them takes some memory.
const QUEUE: usize = 32;

enum Slot<F: Future> {
    Reading(Pin<Box<F>>),
    Read(F::Output),
}

/// Futures that go on together, `at_once` of them, and are handed over in
/// their order.
pub struct Ahead<'a, I: Iterator<Item: Future>> {
    waiting: std::iter::Fuse<I>,
    slots: VecDeque<(Instant, Slot<I::Item>)>,
    at_once: usize,
    /// How many of those that are being read only wait for their turn.
    queued: Option<&'a AtomicUsize>,
    patience: Duration,
    /// Wakes the task when the patience with the first ones ends.
    alarm: Option<Pin<Box<Sleep>>>,
}

impl<'a, F: Future, I: Iterator<Item = F>> Ahead<'a, I> {
    pub fn new(readings: I, at_once: usize, patience: Duration) -> Self {
        Self {
            waiting: readings.fuse(),
            slots: VecDeque::new(),
            at_once,
            queued: None,
            patience,
            alarm: None,
        }
    }

    /// Who waits for the turn of its site takes no place.
    pub fn beside(mut self, sites: &'a Sites) -> Self {
        self.queued = Some(&sites.queued);
        self
    }

    /// Goes on with all that are being read and starts what has a place. Read
    /// ones that wait for a slow one before them take no place, up to as many
    /// again.
    fn advance(&mut self, cx: &mut Context<'_>) {
        let slots = match self.at_once {
            1 => 1,
            n => 2 * n,
        };
        let (mut at, mut reading) = (0, 0);
        loop {
            while let Some((_, slot)) = self.slots.get_mut(at) {
                if let Slot::Reading(future) = slot {
                    match future.as_mut().poll(cx) {
                        Poll::Ready(result) => *slot = Slot::Read(result),
                        Poll::Pending => reading += 1,
                    }
                }
                at += 1;
            }
            let queued = self
                .queued
                .map_or(0, |queued| queued.load(Ordering::Relaxed));
            let places = |count: usize| count.saturating_sub(queued);
            if places(reading) >= self.at_once || places(at) >= slots || queued >= QUEUE {
                return;
            }
            let Some(next) = self.waiting.next() else {
                return;
            };
            let slot = Slot::Reading(Box::pin(next));
            self.slots.push_back((Instant::now(), slot));
        }
    }

    /// The next one that is read; `None` when none is left.
    pub async fn next(&mut self) -> Option<F::Output> {
        poll_fn(|cx| {
            self.advance(cx);
            let read = |(_, slot): &(Instant, Slot<F>)| matches!(slot, Slot::Read(_));
            let Some(first) = self.slots.iter().position(read) else {
                return if self.slots.is_empty() {
                    Poll::Ready(None)
                } else {
                    Poll::Pending
                };
            };
            // Those before it have had their time.
            let before = self.slots.iter().take(first);
            if let Some(until) = before.map(|(since, _)| *since + self.patience).max() {
                let alarm = self
                    .alarm
                    .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(until)));
                if alarm.deadline() != until {
                    alarm.as_mut().reset(until);
                }
                if alarm.as_mut().poll(cx).is_pending() {
                    return Poll::Pending;
                }
            }
            match self.slots.remove(first) {
                Some((_, Slot::Read(result))) => Poll::Ready(Some(result)),
                _ => unreachable!("a slot that is read"),
            }
        })
        .await
    }

    /// Does `work` while the reading goes on. A request that nobody polls
    /// runs into its timeout, and `work` could wait for good for a permit
    /// that one of them holds.
    pub async fn during<W>(&mut self, work: impl Future<Output = W>) -> W {
        let mut work = pin!(work);
        poll_fn(|cx| {
            let done = work.as_mut().poll(cx);
            if done.is_pending() && self.at_once > 1 {
                self.advance(cx);
            }
            done
        })
        .await
    }
}

/// The sites of a channel, each asked by one feed at a time.
pub struct Sites {
    turns: HashMap<String, Mutex<()>>,
    /// Feeds that wait for their turn.
    queued: AtomicUsize,
}

/// One of them, for as long as it is there.
struct Queued<'a>(&'a AtomicUsize);

impl Drop for Queued<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Sites {
    pub fn of(urls: &[String]) -> Self {
        let turns = urls.iter().map(|url| (site(url), Mutex::default()));
        Self {
            turns: turns.collect(),
            queued: AtomicUsize::new(0),
        }
    }

    /// Waits until the feeds of the same site before this one are read.
    pub async fn turn(&self, url: &str) -> Option<MutexGuard<'_, ()>> {
        let turn = self.turns.get(&site(url))?;
        if let Ok(turn) = turn.try_lock() {
            return Some(turn);
        }
        self.queued.fetch_add(1, Ordering::Relaxed);
        let _queued = Queued(&self.queued);
        Some(turn.lock().await)
    }
}

/// `blog.example.com` and `example.com` are one site, `a.com.pl` and `b.com.pl`
/// are two; an address without a name is its own. Sources that are no
/// web address (`steampics://`, `rsshub://`) are one site per kind.
fn site(url: &str) -> String {
    let Ok(parsed) = url::Url::parse(url) else {
        return String::new();
    };
    match parsed.host() {
        Some(url::Host::Domain(name)) if parsed.scheme().starts_with("http") => {
            let labels: Vec<&str> = name.rsplit('.').take(3).collect();
            // Second names under a country's that are nobody's own.
            const SHARED: [&str; 12] = [
                "ac", "co", "com", "edu", "go", "gov", "info", "me", "ne", "net", "or", "org",
            ];
            let country = labels[0].len() == 2;
            let shared = labels.len() == 3 && country && SHARED.contains(&labels[1]);
            let parts = if shared { 3 } else { 2 };
            let own: Vec<&str> = labels.into_iter().take(parts).rev().collect();
            own.join(".")
        }
        Some(address) if parsed.scheme().starts_with("http") => address.to_string(),
        _ => parsed.scheme().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn run<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    async fn after<T>(ms: u64, value: T) -> T {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        value
    }

    async fn rest<F: Future, I: Iterator<Item = F>>(ahead: &mut Ahead<'_, I>) -> Vec<F::Output> {
        let mut rest = Vec::new();
        while let Some(value) = ahead.next().await {
            rest.push(value);
        }
        rest
    }

    #[test]
    fn handed_over_in_order_and_together() {
        run(async {
            for (at_once, times) in [(1, 180..260), (4, 80..160)] {
                let list = [(80, "a"), (20, "b"), (79, "c"), (1, "d")];
                let started = Instant::now();
                let readings = list.map(|(ms, name)| after(ms, name));
                let mut ahead = Ahead::new(readings.into_iter(), at_once, PATIENCE);
                assert_eq!(rest(&mut ahead).await, ["a", "b", "c", "d"]);
                let took = started.elapsed().as_millis();
                assert!(times.contains(&took), "{at_once} at once: {took} ms");
                assert_eq!(ahead.next().await, None);
            }
        });
    }

    #[test]
    fn a_slow_one_is_overtaken() {
        run(async {
            let list = [(500, "dead"), (10, "b"), (30, "c"), (1, "d")];
            let started = Instant::now();
            let readings = list.map(|(ms, name)| after(ms, name));
            let mut ahead = Ahead::new(readings.into_iter(), 2, Duration::from_millis(80));
            assert_eq!(ahead.next().await, Some("b"));
            let took = started.elapsed().as_millis();
            assert!((80..300).contains(&took), "it had its time: {took} ms");
            // One place was taken by it, the others were read in the other.
            assert_eq!(rest(&mut ahead).await, ["c", "d", "dead"]);
        });
    }

    #[test]
    fn no_more_than_allowed_are_read_or_kept() {
        run(async {
            for (at_once, kept) in [(1, 1), (2, 4), (3, 6)] {
                let (now, most, begun) = (Cell::new(0), Cell::new(0), Cell::new(0));
                let readings = (0..20).map(|n| {
                    let (now, most, begun) = (&now, &most, &begun);
                    async move {
                        begun.set(begun.get() + 1);
                        now.set(now.get() + 1);
                        most.set(most.get().max(now.get()));
                        after(if n == 0 { 60 } else { 1 }, ()).await;
                        now.set(now.get() - 1);
                        n
                    }
                });
                let mut ahead = Ahead::new(readings, at_once, PATIENCE);
                assert_eq!(ahead.next().await, Some(0));
                assert_eq!(begun.get(), kept, "{at_once} at once");
                // Nothing new is begun for a channel that reads one by one.
                ahead.during(after(20, ())).await;
                let during = if at_once == 1 { 1 } else { kept + 1 };
                assert_eq!(begun.get(), during, "{at_once} at once, posting");
                assert_eq!(rest(&mut ahead).await, Vec::from_iter(1..20));
                assert_eq!(most.get(), at_once);
            }
        });
    }

    #[test]
    fn reading_goes_on_during_other_work() {
        run(async {
            let gate = Mutex::new(());
            let readings = [0, 1].map(|n| {
                let gate = &gate;
                async move {
                    if n == 1 {
                        // Holds what the work needs; it has to go on for that.
                        let _held = gate.lock().await;
                        after(50, ()).await;
                    }
                    n
                }
            });
            let mut ahead = Ahead::new(readings.into_iter(), 2, PATIENCE);
            assert_eq!(ahead.next().await, Some(0));
            let work = async {
                let _mine = gate.lock().await;
                7
            };
            let done = tokio::time::timeout(Duration::from_secs(5), ahead.during(work));
            assert_eq!(done.await, Ok(7));
            assert_eq!(ahead.next().await, Some(1));
        });
    }

    #[test]
    fn a_site_is_asked_by_one_feed_at_a_time() {
        let urls = [
            "https://blog.one.example/feed",
            "https://one.example/rss",
            "https://two.example/rss",
            "https://ONE.example/atom",
        ]
        .map(str::to_string);
        run(async {
            let sites = Sites::of(&urls);
            let asked = RefCell::new(Vec::new());
            let readings = urls.iter().map(|url| {
                let (sites, asked) = (&sites, &asked);
                async move {
                    let _turn = sites.turn(url).await;
                    asked.borrow_mut().push(format!("{url} begins"));
                    after(if url.contains("two") { 1 } else { 10 }, ()).await;
                    asked.borrow_mut().push(format!("{url} ends"));
                    url.as_str()
                }
            });
            let mut ahead = Ahead::new(readings, 4, PATIENCE);
            assert_eq!(rest(&mut ahead).await, urls);
            let mut asked = asked.take();
            asked.retain(|line| !line.contains("two"));
            let one_by_one = [&urls[0], &urls[1], &urls[3]];
            let one_by_one = one_by_one.map(|url| [format!("{url} begins"), format!("{url} ends")]);
            assert_eq!(asked, one_by_one.concat());
        });
    }

    /// Eight feeds of a site that takes its time before four of others.
    async fn behind_a_slow_site(beside: bool) -> (Vec<usize>, usize, usize) {
        let url = |n: usize| match n {
            0..8 => format!("https://slow.example/{n}"),
            _ => format!("https://quick{n}.example/"),
        };
        let urls: Vec<String> = (0..12).map(url).collect();
        let sites = Sites::of(&urls);
        let (now, most, slow) = (Cell::new(0), Cell::new(0), Cell::new(0));
        let readings = (0..12).map(|n| {
            let (sites, urls, now, most, slow) = (&sites, &urls, &now, &most, &slow);
            async move {
                let _turn = sites.turn(&urls[n]).await;
                now.set(now.get() + 1);
                most.set(most.get().max(now.get()));
                if n < 8 {
                    slow.set(slow.get() + 1);
                }
                after(if n < 8 { 40 } else { 5 }, ()).await;
                now.set(now.get() - 1);
                n
            }
        });
        let mut ahead = Ahead::new(readings, 3, Duration::from_millis(60));
        if beside {
            ahead = ahead.beside(&sites);
        }
        let mut first = Vec::new();
        while first.iter().filter(|n| **n >= 8).count() < 4 {
            first.push(ahead.next().await.expect("more"));
        }
        let begun = slow.get();
        let mut all = first.clone();
        all.extend(rest(&mut ahead).await);
        all.sort_unstable();
        assert_eq!(all, Vec::from_iter(0..12), "each once");
        assert_eq!(sites.queued.load(Ordering::Relaxed), 0);
        (first, begun, most.get())
    }

    #[test]
    fn who_waits_for_his_turn_takes_no_place() {
        run(async {
            // The last of the slow site has begun before the first other one
            // is through.
            let (first, begun, _) = behind_a_slow_site(false).await;
            assert!(begun >= 6, "{begun} of the slow site first: {first:?}");
            let (first, begun, most) = behind_a_slow_site(true).await;
            assert!(begun <= 4, "{begun} of the slow site first: {first:?}");
            assert_eq!(most, 3, "never more at once than are allowed");
        });
    }

    #[test]
    fn the_queue_has_an_end() {
        run(async {
            let urls: Vec<String> = (0..100)
                .map(|n| format!("https://one.example/{n}"))
                .collect();
            let sites = Sites::of(&urls);
            let begun = Cell::new(0);
            let readings = urls.iter().map(|url| {
                let (sites, begun) = (&sites, &begun);
                async move {
                    begun.set(begun.get() + 1);
                    let _turn = sites.turn(url).await;
                    after(1, url.as_str()).await
                }
            });
            let mut ahead = Ahead::new(readings, 4, PATIENCE).beside(&sites);
            assert_eq!(ahead.next().await, Some(urls[0].as_str()));
            assert!(begun.get() <= QUEUE + 2, "{} begun", begun.get());
            // In their order, as one site answers one at a time.
            assert_eq!(rest(&mut ahead).await, urls[1..]);
        });
    }

    #[test]
    fn what_a_site_is() {
        for (url, expected) in [
            ("https://blog.jetbrains.com/feed/", "jetbrains.com"),
            ("https://jetbrains.com/feed/", "jetbrains.com"),
            ("http://a.co.uk/feed", "a.co.uk"),
            ("http://news.b.com.pl/feed", "b.com.pl"),
            ("http://sport.wp.pl/feed", "wp.pl"),
            ("http://wp.pl/feed", "wp.pl"),
            ("http://a.com/feed", "a.com"),
            ("http://localhost/feed", "localhost"),
            ("http://localhost:1200/x", "localhost"),
            ("http://127.0.0.2:1200/x", "127.0.0.2"),
            ("http://[::1]:1200/x", "[::1]"),
            ("steampics://570", "steampics"),
            ("rsshub://bilibili/x", "rsshub"),
            ("no address", ""),
        ] {
            assert_eq!(site(url), expected, "{url}");
        }
    }
}
