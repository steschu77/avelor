//! The open vault's catalog on a thread of its own, for the app's life
//! (`vault.md#catalog`, One writer).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use av_store::catalog::{Catalog, FileRow, Rows};
use av_utils::error::Result;

use crate::sys;

/// How many bytes of texts and words may wait to be written before the rows
/// of an indexing wait as paths only (`put_later`): it reads far faster than
/// the catalog writes.
const FULL: usize = 64 << 20;
/// How many bytes of them are written at once: what is running when another
/// catalog opens, or the app ends, is waited for.
const PART: usize = 1 << 20;

/// What the catalog's thread runs, in the order queued.
type Job = Box<dyn FnOnce(&mut CatalogState) + Send>;

// ----------------------------------------------------------------------------
/// What the catalog's thread holds: the open vault's catalog, if it could be
/// opened, and whether a write to it failed since.
#[derive(Default)]
pub struct CatalogState {
    catalog: Option<Catalog>,
    behind: bool,
}

// ----------------------------------------------------------------------------
/// Why the catalog can't answer for the vault.
pub enum Unavailable {
    /// It couldn't be opened.
    Missing,
    /// A write failed since it opened: rows may be missing or old.
    Behind,
}

impl CatalogState {
    // ------------------------------------------------------------------------
    /// The catalog, while it holds every change asked of it.
    pub fn current(&self) -> std::result::Result<&Catalog, Unavailable> {
        match &self.catalog {
            None => Err(Unavailable::Missing),
            Some(_) if self.behind => Err(Unavailable::Behind),
            Some(catalog) => Ok(catalog),
        }
    }
}

// ----------------------------------------------------------------------------
/// The way to the catalog's thread. A clone is another way to the same
/// thread, which ends once the last one is dropped and what was queued has
/// run.
#[derive(Clone)]
pub struct CatalogThread {
    jobs: mpsc::Sender<Job>,
    /// How many catalogs were opened: a write queued before the last of them
    /// is dropped (`write`).
    opened: Arc<AtomicU64>,
    /// The bytes of the rows that wait to be written.
    waiting: Arc<AtomicUsize>,
}

impl CatalogThread {
    // ------------------------------------------------------------------------
    pub fn start() -> Self {
        let (jobs, queued) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("avelor-catalog".to_string())
            .spawn(move || {
                let mut state = CatalogState::default();
                for job in queued {
                    job(&mut state);
                }
            });
        if let Err(e) = spawned {
            log::error!("Could not start the catalog's thread: {e}");
        }
        Self {
            jobs,
            opened: Arc::default(),
            waiting: Arc::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// Queue `job`; without the thread it is dropped.
    pub(crate) fn queue(&self, job: impl FnOnce(&mut CatalogState) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    // ------------------------------------------------------------------------
    /// Open the catalog of the vault at `root` in `dir` in place of the one
    /// open, with its `rows` kept or not. One that can't be opened is logged, and
    /// the vault goes without.
    pub fn open(&self, dir: PathBuf, root: PathBuf, rows: Rows) {
        self.opened.fetch_add(1, Ordering::Relaxed);
        self.queue(move |state| {
            // The old one first: it may be the same file.
            *state = CatalogState::default();
            // What the vault before held is freed now, what it left waiting
            // for the catalog too.
            sys::release_memory();
            match Catalog::open(&dir, &root, rows) {
                Ok(opened) => state.catalog = Some(opened),
                Err(err) => log::warn!("{}: no catalog: {err}", root.display()),
            }
        });
    }

    // ------------------------------------------------------------------------
    /// Queue `write`, unless the vault has no catalog. A failure is logged,
    /// and leaves the catalog behind until the vault opens again, which sets
    /// it right: a row left stale doesn't have its file's stamp. So a write
    /// still queued when another catalog opens is dropped: after the indexing
    /// of a large vault they take far longer than the indexing did, and the
    /// vault opened would wait for them.
    fn write(&self, write: impl FnOnce(&mut Catalog) -> Result<()> + Send + 'static) {
        let (opened, at) = (self.opened.clone(), self.opened.load(Ordering::Relaxed));
        self.queue(move |state| {
            if opened.load(Ordering::Relaxed) != at {
                return;
            }
            if let Some(catalog) = &mut state.catalog
                && let Err(err) = write(catalog)
            {
                log::warn!("The catalog couldn't be written: {err}");
                state.behind = true;
            }
        });
    }

    // ------------------------------------------------------------------------
    pub fn put(&self, rows: Vec<FileRow>) {
        for (bytes, rows) in in_parts(rows, bytes_of) {
            self.waiting.fetch_add(bytes, Ordering::Relaxed);
            self.write(move |catalog| catalog.put(&rows));
            let waiting = self.waiting.clone();
            self.queue(move |_| {
                waiting.fetch_sub(bytes, Ordering::Relaxed);
            });
        }
    }

    // ------------------------------------------------------------------------
    /// Whether so much waits to be written that more should wait as paths
    /// (`put_later`).
    pub fn is_full(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) >= FULL
    }

    // ------------------------------------------------------------------------
    /// `put`, the rows of `files`, each a path and its row's bytes, made by
    /// `read` on the catalog's thread once their turn comes. One that can't
    /// be read any more leaves no row.
    pub fn put_later(
        &self,
        files: Vec<(String, usize)>,
        read: impl Fn(&str) -> Result<FileRow> + Clone + Send + 'static,
    ) {
        for (_, files) in in_parts(files, |(_, bytes)| *bytes) {
            let read = read.clone();
            self.write(move |catalog| {
                let (mut rows, mut gone) = (Vec::new(), Vec::new());
                for (local, _) in &files {
                    match read(local) {
                        Ok(row) => rows.push(row),
                        Err(err) => {
                            log::info!("{local}: not kept in the catalog: {err}");
                            gone.push(local.as_str());
                        }
                    }
                }
                catalog.put(&rows)?;
                catalog.forget(gone)
            });
        }
    }

    // ------------------------------------------------------------------------
    pub fn forget(&self, locals: Vec<String>) {
        if !locals.is_empty() {
            self.write(move |catalog| catalog.forget(locals.iter().map(String::as_str)));
        }
    }

    // ------------------------------------------------------------------------
    pub fn keep_only(&self, locals: Vec<String>) {
        self.write(move |catalog| catalog.keep_only(&locals.iter().map(String::as_str).collect()));
    }

    // ------------------------------------------------------------------------
    /// For a worker, never the UI thread: run `f` on the catalog's thread
    /// once what was queued before has run, and wait for its answer; `None`
    /// without the thread.
    pub fn ask<T: Send + 'static>(
        &self,
        f: impl FnOnce(Option<&Catalog>) -> T + Send + 'static,
    ) -> Option<T> {
        let (answer, answered) = mpsc::sync_channel(1);
        self.queue(move |state| {
            let _ = answer.send(f(state.catalog.as_ref()));
        });
        answered.recv().ok()
    }

    // ------------------------------------------------------------------------
    /// Close the catalog once what was queued has run: its file can go then.
    pub fn close(&self) {
        self.queue(|state| *state = CatalogState::default());
    }

    // ------------------------------------------------------------------------
    /// The app ends: what waits to be written is dropped, as when another
    /// catalog opens, and the thread is waited for, at most `wait`. The
    /// process must not go while SQLite is at work.
    pub fn finish(&self, wait: Duration) {
        self.opened.fetch_add(1, Ordering::Relaxed);
        let (done, ended) = mpsc::sync_channel(1);
        self.queue(move |_| {
            let _ = done.send(());
        });
        if let Err(mpsc::RecvTimeoutError::Timeout) = ended.recv_timeout(wait) {
            log::warn!("The catalog is still at work as the app ends");
        }
    }

    // ------------------------------------------------------------------------
    /// `close`, and wait for it.
    #[cfg(test)]
    pub fn close_waiting(&self) {
        self.close();
        self.ask(|_| ());
    }

    // ------------------------------------------------------------------------
    /// The paths of the catalog's rows, sorted, once what was queued has run.
    #[cfg(test)]
    pub fn locals(&self) -> Vec<String> {
        let mut locals = self
            .ask(|catalog| catalog.map(|c| c.locals().unwrap()).unwrap_or_default())
            .unwrap();
        locals.sort();
        locals
    }

    // ------------------------------------------------------------------------
    /// The paths of the cached rows, those with a stamp, sorted.
    #[cfg(test)]
    pub fn cached(&self) -> Vec<String> {
        let cached = self
            .ask(|catalog| catalog.map(|c| c.cached().unwrap()).unwrap_or_default())
            .unwrap();
        let mut locals: Vec<String> = cached.into_iter().map(|file| file.local).collect();
        locals.sort();
        locals
    }
}

// ----------------------------------------------------------------------------
fn bytes_of(row: &FileRow) -> usize {
    row.text.len() + row.words.body.len()
}

// ----------------------------------------------------------------------------
/// `items` in their order, in parts of `PART` bytes, by `bytes` of each, and
/// at least one item; each with its bytes.
fn in_parts<T>(items: Vec<T>, bytes: impl Fn(&T) -> usize) -> Vec<(usize, Vec<T>)> {
    let mut parts: Vec<(usize, Vec<T>)> = Vec::new();
    for item in items {
        let more = bytes(&item);
        match parts.last_mut() {
            Some((sum, part)) if *sum + more <= PART => {
                *sum += more;
                part.push(item);
            }
            _ => parts.push((more, vec![item])),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use av_store::catalog::Words;
    use av_utils::error::Error;
    use av_utils::id::Id;

    use super::*;

    // ------------------------------------------------------------------------
    /// Whether the catalog answers, once what was queued has run.
    fn state_of(thread: &CatalogThread) -> &'static str {
        let (answer, answered) = mpsc::sync_channel(1);
        thread.queue(move |state| {
            let _ = answer.send(match state.current() {
                Ok(_) => "current",
                Err(Unavailable::Missing) => "missing",
                Err(Unavailable::Behind) => "behind",
            });
        });
        answered.recv().unwrap()
    }

    // ------------------------------------------------------------------------
    fn row(local: &str) -> FileRow {
        FileRow {
            local: local.to_string(),
            id: Id::generate(),
            text: String::new(),
            read: None,
            words: Words::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// A thread with a catalog open in a folder of its own, held until what
    /// is sent back is dropped.
    fn held(name: &str) -> (CatalogThread, mpsc::Sender<()>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("avelor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let thread = CatalogThread::start();
        thread.open(dir.join("catalog"), dir.join("vault"), Rows::Keep);
        let (release, held) = mpsc::channel::<()>();
        thread.queue(move |_| {
            let _ = held.recv();
        });
        (thread, release, dir)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rows_go_in_parts_of_a_size() {
        let half = PART / 2;
        let parts = in_parts(vec![half, half, 1, 3 * PART, 2], |bytes| *bytes);
        let want = [
            (PART, vec![half, half]),
            (1, vec![1]),
            (3 * PART, vec![3 * PART]),
            (2, vec![2]),
        ];
        assert_eq!(parts, want);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn too_much_waiting_is_full_until_it_is_written() {
        let (thread, release, dir) = held("catalog-full");
        let mut large = row("large.md");
        large.text = "x".repeat(FULL);
        thread.put(vec![row("small.md")]);
        assert!(!thread.is_full());
        thread.put(vec![large]);
        assert!(thread.is_full());
        drop(release);
        assert_eq!(thread.locals(), ["large.md", "small.md"]);
        assert!(!thread.is_full());
        thread.close_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_row_put_later_is_read_at_its_turn_and_one_gone_leaves_none() {
        let (thread, release, dir) = held("catalog-later");
        thread.put(vec![row("gone.md")]);
        let files = ["gone.md", "here.md"].map(|local| (local.to_string(), PART));
        thread.put_later(files.into(), |local| match local {
            "gone.md" => Err(Error::NotFound),
            _ => Ok(row(local)),
        });
        drop(release);
        assert_eq!(thread.locals(), ["here.md"]);
        assert_eq!(state_of(&thread), "current");
        thread.close_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn at_the_end_what_waits_is_dropped_and_what_runs_is_waited_for() {
        let (thread, release, dir) = held("catalog-finish");
        thread.put(vec![row("queued.md")]);
        // Not longer than it is told to.
        thread.finish(Duration::from_millis(1));
        let ended = std::thread::spawn({
            let thread = thread.clone();
            move || thread.finish(Duration::from_secs(5))
        });
        std::thread::sleep(Duration::from_millis(20));
        assert!(!ended.is_finished());
        drop(release);
        ended.join().unwrap();
        assert!(thread.locals().is_empty());
        thread.close_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_failed_write_leaves_the_catalog_behind_until_it_opens_again() {
        let dir =
            std::env::temp_dir().join(format!("avelor-catalog-behind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let thread = CatalogThread::start();
        assert_eq!(state_of(&thread), "missing");
        thread.open(dir.join("catalog"), dir.join("vault"), Rows::Keep);
        assert_eq!(state_of(&thread), "current");
        thread.write(|_| Err(Error::NotFound));
        assert_eq!(state_of(&thread), "behind");
        thread.open(dir.join("catalog"), dir.join("vault"), Rows::Keep);
        assert_eq!(state_of(&thread), "current");
        thread.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_is_queued_for_a_vault_is_dropped_once_another_opens() {
        let dir = std::env::temp_dir().join(format!("avelor-catalog-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let thread = CatalogThread::start();
        thread.open(dir.join("catalog"), dir.join("left"), Rows::Keep);
        thread.put(vec![row("written.md")]);
        assert_eq!(thread.locals(), ["written.md"]);

        let (release, held) = mpsc::channel::<()>();
        thread.queue(move |_| {
            let _ = held.recv();
        });
        thread.put(vec![row("queued.md")]);
        thread.open(dir.join("catalog"), dir.join("opened"), Rows::Keep);
        thread.put(vec![row("opened.md")]);
        drop(release);
        assert_eq!(thread.locals(), ["opened.md"]);

        thread.open(dir.join("catalog"), dir.join("left"), Rows::Keep);
        assert_eq!(thread.locals(), ["written.md"]);
        thread.close_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
