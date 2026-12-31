//! Posts on their way (`Settings.SendJournal`, on unless `false`).
//!
//! An entry counts as sent once `cache.json` says so, which can only be
//! written after the post. When XFeeder was killed in between (`kill -9`, no
//! memory, no power), the next start posted the entry again; and with a disk
//! that took no more data every start did, a service restarted every five
//! seconds one post each time.
//!
//! What goes out next is therefore written down first, in a small file next
//! to `cache.json` (`cache.sending.json`): the channel, the destination and
//! the ids the history will get. When that fails, nothing is posted. What is
//! left in the file at a start was on its way when XFeeder ended: nobody can
//! tell whether it arrived, so it is kept as sent, like any post that was not
//! confirmed (`Settings.RetryUnconfirmed`).
//!
//! A post is on its way only while its request is: `http` notes it right
//! before (`Note::out`), after every wait for a rate limit, and takes the
//! note back when the answer says that nothing was posted (`Note::back`).
//! That one was confirmed is not written: its ids are in the history then,
//! and the next start sees that.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::state::write_atomic;

/// What is in a file of ours; nothing when there is no such file. One that is
/// damaged is kept as `NAME.damaged.json`, and `then` says what that means.
pub fn read_or_put_aside<T: serde::de::DeserializeOwned + Default>(path: &Path, then: &str) -> T {
    let read = std::fs::read(path)
        .and_then(|text| serde_json::from_slice(&text).map_err(std::io::Error::other));
    let error = match read {
        Ok(read) => return read,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return T::default(),
        Err(error) => error,
    };
    let aside = path.with_extension("damaged.json");
    let name = |path: &Path| path.file_name().unwrap_or_default().display().to_string();
    let kept = match std::fs::rename(path, &aside) {
        Ok(()) => format!("kept as {}", name(&aside)),
        Err(error) => format!("and could not be kept: {error}"),
    };
    crate::error!(
        "State",
        "{} cannot be read ({error}), {kept}; {then}",
        name(path)
    );
    T::default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Post {
    /// The channel's key in `cache.json`, and its name for the log.
    pub channel: String,
    pub label: String,
    /// `Target::kind`.
    pub target: String,
    pub title: String,
    /// The history of each entry (its feed) and the ids it gets.
    pub entries: Vec<(String, Vec<String>)>,
}

pub struct Journal {
    path: PathBuf,
    /// The posts on their way now, by a number of their own.
    posts: Mutex<BTreeMap<u64, Post>>,
    /// Writes one after the other, each with the state of its moment; how
    /// many posts were begun.
    writing: tokio::sync::Mutex<u64>,
}

impl Journal {
    pub fn new(cache: &Path) -> Self {
        let stem = cache
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("cache");
        Self {
            path: cache.with_file_name(format!("{stem}.sending.json")),
            posts: Mutex::new(BTreeMap::new()),
            writing: tokio::sync::Mutex::new(0),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What an earlier run left: posts that were on their way. A file that
    /// cannot be read is no empty one: it is put aside, and the log says so.
    pub fn left(&self) -> Vec<Post> {
        read_or_put_aside(
            &self.path,
            "a post that was on its way then can come once more",
        )
    }

    async fn write(&self) -> std::io::Result<()> {
        let posts: Vec<Post> = self.lock().values().cloned().collect();
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            if posts.is_empty() {
                return remove(&path);
            }
            let text = serde_json::to_vec(&posts)?;
            write_atomic(&path, &text, 0o600)
        })
        .await
        .unwrap_or_else(|error| Err(std::io::Error::other(error)))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Post>> {
        self.posts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// `post` goes out next. On an error it must not: nothing would say so.
    async fn begin(&self, post: Post) -> std::io::Result<u64> {
        let mut writing = self.writing.lock().await;
        *writing += 1;
        let number = *writing;
        self.lock().insert(number, post);
        let written = self.write().await;
        if written.is_err() {
            self.lock().remove(&number);
        }
        written.map(|()| number)
    }

    /// The post is over. `recorded`: the history has it. Otherwise it was
    /// not sent, and the file must not say that it was on its way.
    async fn end(&self, number: u64, recorded: bool) {
        self.lock().remove(&number);
        if recorded {
            return;
        }
        let _writing = self.writing.lock().await;
        if let Err(error) = self.write().await {
            crate::warn!("Cache", "Cannot write {}: {error}", self.path.display());
        }
    }

    /// Nothing is on its way any more (the end of a run, or what was left
    /// has been dealt with).
    pub async fn clear(&self) {
        let _writing = self.writing.lock().await;
        if self.lock().is_empty() {
            let _ = remove(&self.path);
        }
    }
}

tokio::task_local! {
    static NOTE: Arc<Note>;
}

/// The note of one post, from the worker down to its request.
pub struct Note {
    journal: Arc<Journal>,
    post: Post,
    /// Its number in the journal while it is on its way.
    number: Mutex<Option<u64>>,
}

impl Note {
    pub fn new(journal: Arc<Journal>, post: Post) -> Arc<Self> {
        Arc::new(Self {
            journal,
            post,
            number: Mutex::new(None),
        })
    }

    /// Runs `delivery`, whose requests are this post's.
    pub async fn during<F: Future>(self: &Arc<Self>, delivery: F) -> F::Output {
        NOTE.scope(self.clone(), delivery).await
    }

    fn number(&self) -> std::sync::MutexGuard<'_, Option<u64>> {
        self.number
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Its request goes out now. An error: it must not.
    pub async fn out(&self) -> Result<(), String> {
        if self.number().is_some() {
            return Ok(());
        }
        let number = self.journal.begin(self.post.clone()).await.map_err(|e| {
            format!(
                "cannot write {} ({e}); a post that is not noted there could go out twice",
                self.journal.path().display()
            )
        })?;
        *self.number() = Some(number);
        Ok(())
    }

    /// Nothing was posted.
    pub async fn back(&self) {
        let number = self.number().take();
        if let Some(number) = number {
            self.journal.end(number, false).await;
        }
    }

    /// The history has it.
    pub async fn recorded(&self) {
        let number = self.number().take();
        if let Some(number) = number {
            self.journal.end(number, true).await;
        }
    }
}

/// The note of the post whose request this is (`Note::during`).
pub fn current() -> Option<Arc<Note>> {
    NOTE.try_with(Arc::clone).ok()
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(id: &str) -> Post {
        Post {
            channel: "channels:abc".into(),
            label: "News".into(),
            target: "webhook".into(),
            title: format!("Entry {id}"),
            entries: vec![("https://a.example/feed::webhook".into(), vec![id.into()])],
        }
    }

    #[tokio::test]
    async fn a_note_is_there_only_while_its_request_is() {
        let dir = std::env::temp_dir().join(format!("xfeeder-note-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Arc::new(Journal::new(&dir.join("cache.json")));
        let note = Note::new(journal.clone(), post("1"));
        assert!(current().is_none());
        note.during(async {
            let note = current().expect("the note");
            assert!(journal.left().is_empty(), "waiting for the limit");
            note.out().await.unwrap();
            note.out().await.unwrap();
            assert_eq!(journal.left(), [post("1")]);
            // 429: not posted, waiting again.
            note.back().await;
            assert!(journal.left().is_empty());
            note.out().await.unwrap();
        })
        .await;
        assert_eq!(journal.left(), [post("1")]);
        journal.clear().await;
        assert_eq!(journal.left(), [post("1")], "not in the history yet");
        note.recorded().await;
        journal.clear().await;
        assert!(!journal.path().exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// It was the only thing that knew them: not overwritten, and no reason
    /// to stop.
    #[tokio::test]
    async fn a_damaged_file_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("xfeeder-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Journal::new(&dir.join("cache.json"));
        let aside = dir.join("cache.sending.damaged.json");
        for damaged in ["", "[{\"channel\":\"a\"", "{}", "\0\0\0"] {
            std::fs::write(journal.path(), damaged).unwrap();
            assert!(journal.left().is_empty(), "{damaged:?}");
            assert!(!journal.path().exists());
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), damaged);
            // And it goes on as after a start without the file.
            assert!(journal.left().is_empty());
            let one = journal.begin(post("1")).await.unwrap();
            assert_eq!(journal.left(), [post("1")]);
            journal.end(one, false).await;
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), damaged);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn the_file_says_what_is_on_its_way() {
        let dir = std::env::temp_dir().join(format!("xfeeder-flight-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Journal::new(&dir.join("cache.json"));
        assert_eq!(journal.path(), dir.join("cache.sending.json"));
        assert!(journal.left().is_empty());
        let one = journal.begin(post("1")).await.unwrap();
        assert_eq!(journal.left(), [post("1")]);
        let two = journal.begin(post("2")).await.unwrap();
        assert_eq!(journal.left(), [post("1"), post("2")]);
        // Recorded: the file may still say so. Failed: it must not.
        journal.end(one, true).await;
        assert_eq!(journal.left(), [post("1"), post("2")]);
        journal.end(two, false).await;
        assert!(journal.left().is_empty() && !journal.path().exists());
        let three = journal.begin(post("3")).await.unwrap();
        journal.clear().await;
        assert_eq!(journal.left(), [post("3")], "still on its way");
        journal.end(three, true).await;
        journal.clear().await;
        assert!(!journal.path().exists());
        // A folder that takes no files: not begun.
        let nowhere = Journal::new(&dir.join("missing").join("cache.json"));
        assert!(nowhere.begin(post("4")).await.is_err());
        assert!(nowhere.lock().is_empty());
        // A damaged file says nothing.
        std::fs::write(journal.path(), "[{\"chan").unwrap();
        assert!(journal.left().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
