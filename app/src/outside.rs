//! Files changed outside the app while it runs (`saving.md#file-checks`):
//! a look at the vault's files on a worker (av-vault's `look`), what it finds
//! taken into the index, the catalog and the page (`App::edit`). A watch on
//! its folders asks for one (`sys::FolderWatch`): its events differ by
//! platform, come incomplete and may be lost, so they only ring.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use av_utils::id::Id;
use av_vault::vault::{self, IndexControl, KnownFiles, Seen};

use crate::app::{App, Task};
use crate::sys::FolderWatch;

/// What a look found is taken in by this many files at a time, so the window
/// goes on in between.
const BATCH_SIZE: usize = 100;

/// After the watch rang, the look waits until it was quiet for this long ...
const QUIET: Duration = Duration::from_millis(500);
/// ... but no longer than this after the first ring ...
const LATEST: Duration = Duration::from_secs(2);
/// ... and, whatever rings, until this many times the last look's length has
/// passed since it: a slow drive isn't listed all the time.
const REST: u32 = 10;

// ----------------------------------------------------------------------------
/// The looks at the open vault's files (`App::outside`).
#[derive(Default)]
pub struct OutsideChanges {
    running: Option<Look>,
    /// Asked for a look while one ran, or while the vault was indexed: it
    /// follows.
    again: bool,
    /// The files a look left as they are (`Taken::left`).
    left: KnownFiles,
    /// The watch on the vault's folders (`watch`); none in tests.
    watch: Option<FolderWatch>,
    /// The watch rang: when it last did, and what waits for the look.
    rung: Option<(Arc<Mutex<Instant>>, Task)>,
    /// When the next look the watch asks for may start (`REST`).
    rested: Option<Instant>,
}

impl OutsideChanges {
    // ------------------------------------------------------------------------
    /// An entity left the vault: a file left as a copy of it may be its only
    /// one now, so the next look reads what was left again.
    pub fn entity_left(&mut self) {
        self.left.clear();
    }

    // ------------------------------------------------------------------------
    /// Whether a look runs.
    #[cfg(test)]
    pub fn is_looking(&self) -> bool {
        self.running.is_some()
    }

    // ------------------------------------------------------------------------
    /// The look `id`, unless another vault opened since.
    fn running(&mut self, id: Id) -> Option<&mut Look> {
        self.running.as_mut().filter(|look| look.id == id)
    }
}

// ----------------------------------------------------------------------------
struct Look {
    /// Names the look in its continuations.
    id: Id,
    task: Task,
    started: Instant,
    /// The entities whose files it found changed so far.
    changed: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// Watch the vault's folders from now on, those of the last look.
pub fn watch(app: &mut App) {
    let rings = app.progress(|app, ()| rung(app));
    app.outside.watch = Some(FolderWatch::new(move || rings.send(())));
}

// ----------------------------------------------------------------------------
/// The watch rang: a look follows once it is quiet (`look_at`).
fn rung(app: &mut App) {
    let first = Instant::now();
    if let Some((last, _)) = &app.outside.rung {
        *last.lock().unwrap() = first;
        return;
    }
    let last = Arc::new(Mutex::new(first));
    let rested = app.outside.rested;
    let ringing = Arc::clone(&last);
    let task = app.run(
        move |_| {
            loop {
                let at = look_at(first, *ringing.lock().unwrap(), rested);
                let wait = at.saturating_duration_since(Instant::now());
                if wait.is_zero() {
                    return;
                }
                std::thread::sleep(wait);
            }
        },
        |app, ()| {
            app.outside.rung = None;
            look(app);
        },
    );
    app.outside.rung = Some((last, task));
}

// ----------------------------------------------------------------------------
/// When to look, the watch having rung at `first` and lately at `last`.
fn look_at(first: Instant, last: Instant, rested: Option<Instant>) -> Instant {
    let quiet = (last + QUIET).min(first + LATEST);
    rested.map_or(quiet, |rested| rested.max(quiet))
}

// ----------------------------------------------------------------------------
/// Another vault opens: its indexing reads every file.
pub fn vault_opened(app: &mut App) {
    let before = std::mem::take(&mut app.outside);
    if let Some(look) = before.running {
        look.task.abort();
    }
    if let Some((_, task)) = before.rung {
        task.abort();
    }
    app.outside.watch = before.watch;
    set_watched(app, Vec::new());
}

// ----------------------------------------------------------------------------
/// Watch `folders`; whether one of them is new.
fn set_watched(app: &mut App, folders: Vec<PathBuf>) -> bool {
    let watch = app.outside.watch.as_mut();
    watch.is_some_and(|watch| watch.set(folders))
}

// ----------------------------------------------------------------------------
/// The vault is indexed: the look asked for meanwhile, if one was, or the one
/// that finds the folders to watch.
pub fn indexed(app: &mut App) {
    if app.outside.watch.is_some() {
        look(app);
    } else {
        look_again(app);
    }
}

// ----------------------------------------------------------------------------
fn look_again(app: &mut App) {
    if std::mem::take(&mut app.outside.again) {
        look(app);
    }
}

// ----------------------------------------------------------------------------
/// Look at the open vault's files, and take in what changed; after the
/// indexing or the look running, if one is.
pub fn look(app: &mut App) {
    let Some(root) = app.vault.root().map(|root| root.to_path_buf()) else {
        return;
    };
    if app.indexing() || app.outside.running.is_some() {
        app.outside.again = true;
        return;
    }
    app.outside.again = false;
    let known = app.vault.index().files();
    let left = app.outside.left.clone();
    let id = Id::generate();
    let task = app.run_with_progress(
        move |progress, cancel| {
            let mut batch = Vec::new();
            let folders = vault::look(&root, &known, &left, |seen| {
                batch.push(seen);
                if batch.len() >= BATCH_SIZE {
                    progress.send(std::mem::take(&mut batch));
                }
                if cancel.is_cancelled() {
                    IndexControl::Stop
                } else {
                    IndexControl::Continue
                }
            });
            if !batch.is_empty() {
                progress.send(batch);
            }
            folders
        },
        move |app, batch| take_in(app, id, batch),
        move |app, folders| ended(app, id, folders),
    );
    app.outside.running = Some(Look {
        id,
        task,
        started: Instant::now(),
        changed: Vec::new(),
    });
}

// ----------------------------------------------------------------------------
/// Take in what the look `id` found. A document in edit mode, and one the
/// conflict dialog asks about, are left to the page.
fn take_in(app: &mut App, id: Id, seen: Vec<Seen>) {
    if app.outside.running(id).is_none() {
        return;
    }
    let keep = app.documents.asked_or_editing();
    let result = app.edit(|index, changes| {
        let taken = index.take_in(seen, &keep, changes);
        let some_left = !changes.trashed.is_empty();
        let changed = [&changes.created, &changes.saved, &changes.trashed];
        Ok((taken, some_left, changed.map(Vec::as_slice).concat()))
    });
    let Ok((taken, some_left, mut changed)) = result else {
        return;
    };
    changed.extend(taken.asked);
    app.outside.again |= taken.again;
    if some_left && !taken.left.is_empty() {
        app.outside.again = true; // see `entity_left`
    } else {
        app.outside.left.extend(taken.left);
    }
    if let Some(look) = app.outside.running(id) {
        look.changed.extend(changed);
    }
}

// ----------------------------------------------------------------------------
/// The look `id` ended: the page hears which entities' files changed
/// (`files_changed`), once they are all taken in.
fn ended(app: &mut App, id: Id, folders: Vec<PathBuf>) {
    let Some(look) = app.outside.running.take_if(|look| look.id == id) else {
        return;
    };
    if !look.changed.is_empty() {
        log::info!("{} files changed outside the app", look.changed.len());
        app.post_event("files_changed", serde_json::json!({ "ids": look.changed }));
    }
    app.outside.rested = Some(Instant::now() + look.started.elapsed() * REST);
    if set_watched(app, folders) {
        // What changed in it before it was watched.
        app.outside.again = true;
    }
    look_again(app);
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use av_utils::id::Id;
    use serde_json::json;

    use crate::testing::{notes, shape};

    // ------------------------------------------------------------------------
    fn note(id: Id, body: &str) -> String {
        format!("---\ntitle: Theirs\ndocument: {{}}\navelor:\n  id: {id}\n---\n{body}\n")
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_look_waits_for_quiet_but_not_forever() {
        let first = Instant::now();
        let ms = |ms| first + Duration::from_millis(ms);
        assert_eq!(super::look_at(first, first, None), ms(500));
        assert_eq!(super::look_at(first, ms(1200), None), ms(1700));
        assert_eq!(super::look_at(first, ms(1900), None), ms(2000));
        assert_eq!(super::look_at(first, first, Some(ms(3000))), ms(3000));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_ring_is_followed_by_a_look() {
        let (mut h, ids) = notes("outside-ring", 1);
        fs::write(h.vault().join("Notes/n0.md"), note(ids[0], "Theirs")).unwrap();
        super::rung(&mut h.app);
        super::rung(&mut h.app);
        h.wait_for(|sent| sent.iter().any(|m| m.contains("files_changed")));
        assert!(h.app.outside.rung.is_none());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_look_takes_in_changed_new_moved_and_gone_files() {
        let (mut h, ids) = notes("outside-look", 3);
        let dir = h.vault().join("Notes");
        assert!(h.activate().is_empty(), "nothing changed");

        let new = Id::generate();
        fs::write(dir.join("n0.md"), note(ids[0], "Theirs")).unwrap();
        fs::rename(dir.join("n1.md"), dir.join("moved.md")).unwrap();
        fs::remove_file(dir.join("n2.md")).unwrap();
        fs::write(dir.join("new.md"), note(new, "New")).unwrap();

        let sent = h.activate();
        assert_eq!(sent.last().unwrap()["ev"], "files_changed");
        let told = sent.last().unwrap()["data"]["ids"].as_array().unwrap();
        assert_eq!(told.len(), 4, "{told:?}");
        let index = h.app.vault.index();
        assert_eq!(index.get(&ids[0]).unwrap().content(), "Theirs\n");
        assert!(index.entry(&ids[1]).unwrap().local().ends_with("moved.md"));
        assert!(index.entry(&ids[2]).is_none());
        assert_eq!(index.get(&new).unwrap().content(), "New\n");
        assert!(h.activate().is_empty(), "taken in once");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_file_is_found_by_the_words_in_its_text() {
        let (mut h, _) = notes("outside-search", 1);
        let new = Id::generate();
        let path = h.vault().join("Notes/new.md");
        fs::write(path, note(new, "A word: quincunx.")).unwrap();
        h.activate();
        for by in ["go_to", "filter"] {
            let sent = h.call_waiting("search", json!({ "text": "quincunx", "by": by }));
            let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
            assert_eq!(reply["ok"]["hits"][0]["id"], new.to_string(), "{by}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_over_the_apps_own_edit_waits_until_it_is_opened() {
        let (mut h, ids) = notes("outside-written", 1);
        let args = json!({ "id": ids[0], "markdown": "Ours\n" });
        h.call("save_doc_content", args);
        fs::write(h.vault().join("Notes/n0.md"), note(ids[0], "Theirs")).unwrap();

        let sent = h.activate();
        assert_eq!(shape(&sent), ["files_changed"], "the page may ask");
        assert_eq!(
            h.app.vault.index().get(&ids[0]).unwrap().content(),
            "Ours\n"
        );
        assert!(h.activate().is_empty(), "told once");
        let sent = h.call("load_doc_content", json!({ "id": ids[0] }));
        assert_eq!(sent[0]["ok"]["conflict"]["id"], ids[0].to_string());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_document_in_edit_mode_is_left_to_the_page() {
        let (mut h, ids) = notes("outside-editing", 1);
        h.call("set_editing", json!({ "ids": [ids[0]] }));
        fs::write(h.vault().join("Notes/n0.md"), note(ids[0], "Theirs")).unwrap();
        assert_eq!(shape(&h.activate()), ["files_changed"]);
        assert_eq!(
            h.app.vault.index().get(&ids[0]).unwrap().content(),
            "Body 0\n"
        );
        let sent = h.call("check_files", json!({ "ids": [ids[0]] }));
        assert_eq!(shape(&sent), ["entity", "content", "reply"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_look_asked_for_while_the_vault_is_read_follows() {
        let (mut h, ids) = notes("outside-indexing", 1);
        let root = h.vault();
        crate::vaults::switch_to(&mut h.app, root.clone());
        h.app.on_activated();
        assert!(!h.app.outside.is_looking());
        h.wait_indexed();
        assert!(h.app.outside.is_looking());
        fs::write(root.join("Notes/n0.md"), note(ids[0], "Theirs")).unwrap();
        h.wait_for(|_| true);
        crate::vaults::switch_to(&mut h.app, root);
        assert!(!h.app.outside.is_looking(), "the indexing reads them");
        h.wait_indexed();
        assert_eq!(
            h.app.vault.index().get(&ids[0]).unwrap().content(),
            "Theirs\n"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_copy_comes_in_once_its_original_left() {
        let (mut h, ids) = notes("outside-copy", 1);
        let dir = h.vault().join("Notes");
        fs::copy(dir.join("n0.md"), dir.join("copy.md")).unwrap();
        assert!(h.activate().is_empty(), "a copy stays out");

        h.call("delete_entity", json!({ "id": ids[0] }));
        assert!(h.app.vault.index().entry(&ids[0]).is_none());
        h.activate();
        let entry = h.app.vault.index().entry(&ids[0]).unwrap();
        assert!(entry.local().ends_with("copy.md"));
    }
}
