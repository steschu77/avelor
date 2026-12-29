//! A job's journal on this PC (`architecture.md#journal`): its work, then
//! what of it was begun and done, so that a job cut short by a close or a
//! crash goes on when its vault is open again. A file per job, a line per
//! step, each on the disk before the job goes on; ids and settings only,
//! never a text.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use av_store::catalog::name_hash;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_utils::is_false;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a journal's file name ends with.
const EXTENSION: &str = "jsonl";

// ----------------------------------------------------------------------------
/// A job's journal, its file locked while it is open.
pub struct Journal {
    id: Id,
    path: PathBuf,
    file: File,
}

// ----------------------------------------------------------------------------
/// A journal's first line: the work, and the journal whose job handed it on,
/// if one did (`App::hand_over`).
#[derive(Serialize, Deserialize)]
pub struct Head {
    pub work: Work,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Id>,
}

// ----------------------------------------------------------------------------
/// What a job does, as it began: its account, settings and items, in the
/// form of the job's feature, which writes and reads it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    Fetch(Value),
    Read(Value),
    Analysis(Value),
}

// ----------------------------------------------------------------------------
/// A line after the head.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Begun(Begun),
    Done(Done),
    /// The item was begun when the app ended without closing: written by
    /// the one going on.
    Crashed(String),
    Paused,
    Resumed,
    /// The app closed, or left the vault.
    Closed,
}

// ----------------------------------------------------------------------------
/// An item begun: its id (an entity's, or Gmail's), and the id Medium's
/// conversation about it gets, if it gets one.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Begun {
    pub item: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<Id>,
}

// ----------------------------------------------------------------------------
/// An item done, with what the jobs after it take: a fetch's email and the
/// attachments to read, whether a read wrote a text.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Done {
    pub item: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<Id>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub written: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub failed: bool,
}

impl Begun {
    // ------------------------------------------------------------------------
    pub fn of(item: impl ToString) -> Self {
        Self {
            item: item.to_string(),
            chat: None,
        }
    }
}

impl Done {
    // ------------------------------------------------------------------------
    pub fn of(item: impl ToString) -> Self {
        Self {
            item: item.to_string(),
            ..Self::default()
        }
    }
}

// ----------------------------------------------------------------------------
/// What a journal says is left of its work.
pub struct GoingOn {
    pub journal: Journal,
    /// The items done, as their lines say.
    pub done: Vec<Done>,
    /// The items begun and not done, each as it was begun last, those left
    /// out too.
    pub begun: Vec<Begun>,
    /// The items left out: twice the app ended without closing while one
    /// was begun.
    pub out: Vec<String>,
    /// The user paused the job.
    pub paused: bool,
}

impl GoingOn {
    // ------------------------------------------------------------------------
    /// Whether `item` is done or left out.
    pub fn handled(&self, item: &str) -> bool {
        self.done.iter().any(|done| done.item == item) || self.out.iter().any(|out| out == item)
    }

    // ------------------------------------------------------------------------
    /// `done` is done after all, as the vault shows, left out or not.
    pub fn mark_done(&mut self, done: Done) {
        self.journal.done(&done);
        self.begun.retain(|begun| begun.item != done.item);
        self.out.retain(|out| *out != done.item);
        self.done.push(done);
    }
}

impl Journal {
    // ------------------------------------------------------------------------
    /// A new journal in `dir` of the job `id` on the vault at `root`, with
    /// its `head`.
    pub fn create(dir: &Path, root: &Path, id: Id, head: &Head) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join(file_name(root, id));
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .create_new(true)
            .open(&path)?;
        file.try_lock().map_err(locked)?;
        let mut journal = Self { id, path, file };
        if let Err(e) = journal.append(head) {
            journal.remove();
            return Err(e);
        }
        Ok(journal)
    }

    // ------------------------------------------------------------------------
    /// The id of the job it was made for, which its file is named after.
    pub fn id(&self) -> Id {
        self.id
    }

    // ------------------------------------------------------------------------
    pub fn begun(&mut self, begun: &Begun) {
        self.write(&Line::Begun(begun.clone()));
    }

    // ------------------------------------------------------------------------
    pub fn done(&mut self, done: &Done) {
        self.write(&Line::Done(done.clone()));
    }

    // ------------------------------------------------------------------------
    /// The user paused the job (`paused`), or resumed it.
    pub fn paused(&mut self, paused: bool) {
        self.write(&if paused { Line::Paused } else { Line::Resumed });
    }

    // ------------------------------------------------------------------------
    /// The job's work is over: its file goes.
    pub fn remove(self) {
        let Self { id, path, file } = self;
        drop(file);
        if let Err(e) = fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("Journal {id}: could not be removed: {e}");
        }
    }

    // ------------------------------------------------------------------------
    /// The app closes, or leaves the vault: the file stays for when the vault
    /// is open again.
    pub fn close(mut self) {
        self.write(&Line::Closed);
    }

    // ------------------------------------------------------------------------
    /// Append `line`, on the disk before this returns; a failure is logged,
    /// and costs the job only its going on after a crash.
    fn write(&mut self, line: &impl Serialize) {
        if let Err(e) = self.append(line) {
            log::warn!("Journal {}: could not be written: {e}", self.id);
        }
    }

    // ------------------------------------------------------------------------
    fn append(&mut self, line: &impl Serialize) -> Result<()> {
        let mut text = serde_json::to_string(line)?;
        text.push('\n');
        self.file.write_all(text.as_bytes())?;
        self.file.sync_data()?;
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// The file of the job `id` on the vault at `root`.
fn file_name(root: &Path, id: Id) -> String {
    format!("{}-{id}.{EXTENSION}", name_hash(root))
}

// ----------------------------------------------------------------------------
/// Whether `name` is a journal's file, of any vault (`kept.rs`).
pub fn is_journal_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(&format!(".{EXTENSION}")) else {
        return false;
    };
    stem.split_once('-').is_some_and(|(hash, id)| {
        let hex = hash.bytes().all(|b| b.is_ascii_hexdigit());
        hash.len() == 16 && hex && Id::parse(id).is_ok()
    })
}

// ----------------------------------------------------------------------------
fn locked(e: TryLockError) -> Error {
    match e {
        TryLockError::WouldBlock => Error::Unsupported {
            what: "a journal another Avelor holds".to_string(),
        },
        TryLockError::Error(e) => e.into(),
    }
}

// ----------------------------------------------------------------------------
/// A journal found, whose job didn't end.
pub struct Left {
    pub work: Work,
    journal: Journal,
    lines: Vec<Line>,
}

impl Left {
    // ------------------------------------------------------------------------
    /// Its work as its feature keeps it, and what is left of it, noted as
    /// going on. None if the work can't be read: the journal goes.
    pub fn take<T: DeserializeOwned>(self) -> Option<(T, GoingOn)> {
        let id = self.journal.id;
        let (Work::Fetch(work) | Work::Read(work) | Work::Analysis(work)) = self.work;
        let work = match serde_json::from_value(work) {
            Ok(work) => work,
            Err(e) => {
                log::warn!("Journal {id}: its work can't be read, removed: {e}");
                self.journal.remove();
                return None;
            }
        };
        let going_on = going_on(self.journal, self.lines);
        let (done, out) = (going_on.done.len(), going_on.out.len());
        log::info!("Journal {id}: going on, {done} done, {out} left out");
        Some((work, going_on))
    }
}

// ----------------------------------------------------------------------------
/// What the journals in `dir` of the vault at `root` say is left, in the
/// order their jobs began. A journal that another names as the one it
/// followed goes (`Head::after`): its job ended, and handed its work on. One
/// that another Avelor holds is left to it.
pub fn left(dir: &Path, root: &Path) -> Vec<Left> {
    let found = open_all(dir, root);
    let followed: HashSet<Id> = found.iter().filter_map(|(_, head, _)| head.after).collect();
    let (gone, mut found): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|(journal, ..)| followed.contains(&journal.id));
    for (journal, ..) in gone {
        log::info!("Journal {}: handed on", journal.id);
        journal.remove();
    }
    found.sort_by_key(|(journal, ..)| journal.id);
    let left = found.into_iter().map(|(journal, head, lines)| Left {
        work: head.work,
        journal,
        lines,
    });
    left.collect()
}

// ----------------------------------------------------------------------------
/// The journals in `dir` of the vault at `root` that no other Avelor holds,
/// each locked, with their heads and lines. A line cut off at the end is
/// ignored, and cut from the file; a line that can't be read ends what is
/// read; a file whose head can't be read is removed.
fn open_all(dir: &Path, root: &Path) -> Vec<(Journal, Head, Vec<Line>)> {
    let prefix = format!("{}-", name_hash(root));
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let names = entries.flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        (name.starts_with(&prefix) && is_journal_file(&name)).then_some(name)
    });
    let mut found = Vec::new();
    for name in names {
        let path = dir.join(&name);
        match open(&path, &name) {
            Ok(Some(journal)) => found.push(journal),
            Ok(None) => log::info!("Journal {name}: held by another Avelor"),
            Err(e) => {
                log::warn!("Journal {name}: can't be read, removed: {e}");
                let _ = fs::remove_file(&path);
            }
        }
    }
    found
}

// ----------------------------------------------------------------------------
/// The journal at `path`, locked: none if another holds it.
fn open(path: &Path, name: &str) -> Result<Option<(Journal, Head, Vec<Line>)>> {
    // Not `append`: on Windows a file opened so can't be cut.
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let whole = text.rfind('\n').map_or(0, |end| end + 1);
    if whole < text.len() {
        file.set_len(whole as u64)?;
        file.seek(SeekFrom::Start(whole as u64))?;
    }
    let mut rows = text[..whole].lines();
    let head: Head = serde_json::from_str(rows.next().unwrap_or_default())?;
    let mut lines = Vec::new();
    for row in rows {
        match serde_json::from_str(row) {
            Ok(line) => lines.push(line),
            Err(e) => {
                log::warn!("Journal {name}: a line can't be read, the rest is left: {e}");
                break;
            }
        }
    }
    let stem = name.trim_end_matches(&format!(".{EXTENSION}"));
    let id = stem.split_once('-').and_then(|(_, id)| Id::parse(id).ok());
    let id = id.ok_or(Error::InvalidData {
        msg: format!("{name}: no id"),
    })?;
    let path = path.to_path_buf();
    Ok(Some((Journal { id, path, file }, head, lines)))
}

// ----------------------------------------------------------------------------
/// What `lines` say is left. An item begun since the last close, or the
/// last going on, and not done was under way when the app ended without
/// closing: that is written down, and an item it happened to twice is left
/// out, as it may be what ended the app.
fn going_on(mut journal: Journal, lines: Vec<Line>) -> GoingOn {
    let mut done: Vec<Done> = Vec::new();
    let mut begun: HashMap<String, Begun> = HashMap::new();
    let mut since: Vec<String> = Vec::new();
    let mut crashed: HashMap<String, u32> = HashMap::new();
    let mut paused = false;
    for line in lines {
        match line {
            Line::Begun(item) => {
                if !since.contains(&item.item) {
                    since.push(item.item.clone());
                }
                begun.insert(item.item.clone(), item);
            }
            Line::Done(item) => {
                since.retain(|one| *one != item.item);
                begun.remove(&item.item);
                done.push(item);
            }
            Line::Crashed(item) => {
                since.clear();
                *crashed.entry(item).or_default() += 1;
            }
            Line::Paused => paused = true,
            Line::Resumed => paused = false,
            Line::Closed => since.clear(),
        }
    }
    for item in since {
        journal.write(&Line::Crashed(item.clone()));
        *crashed.entry(item).or_default() += 1;
    }
    let mut out: Vec<String> = (crashed.into_iter())
        .filter(|(item, times)| *times >= 2 && begun.contains_key(item))
        .map(|(item, _)| item)
        .collect();
    out.sort();
    let mut begun: Vec<Begun> = begun.into_values().collect();
    begun.sort_by(|a, b| a.item.cmp(&b.item));
    GoingOn {
        journal,
        done,
        begun,
        out,
        paused,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("avelor-journal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    // ------------------------------------------------------------------------
    fn head(after: Option<Id>) -> Head {
        Head {
            work: Work::Analysis(serde_json::json!({ "emails": ["a", "b"] })),
            after,
        }
    }

    // ------------------------------------------------------------------------
    /// What `open_all` finds of the vault at `root` in `dir`, as going on
    /// sees it.
    fn found(dir: &Path, root: &Path) -> Vec<(Head, GoingOn)> {
        let found = open_all(dir, root).into_iter();
        found
            .map(|(journal, head, lines)| (head, going_on(journal, lines)))
            .collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn its_lines_say_what_is_done_and_what_is_left() {
        let dir = dir("lines");
        let root = Path::new("/vaults/home");
        let id = Id::generate();
        let mut journal = Journal::create(&dir, root, id, &head(None)).unwrap();
        journal.begun(&Begun {
            item: "a".into(),
            chat: None,
        });
        let mut done = Done::of("a");
        done.written = true;
        journal.done(&done);
        let chat = Id::generate();
        journal.begun(&Begun {
            item: "b".into(),
            chat: Some(chat),
        });
        journal.paused(true);
        journal.close();
        let name = file_name(root, id);
        assert!(is_journal_file(&name), "{name}");
        let text = fs::read_to_string(dir.join(&name)).unwrap();
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                r#"{"begun":{"item":"a"}}"#,
                r#"{"done":{"item":"a","written":true}}"#,
                &format!(r#"{{"begun":{{"item":"b","chat":"{chat}"}}}}"#),
                r#""paused""#,
                r#""closed""#,
            ]
        );

        let found = found(&dir, root);
        assert_eq!(found.len(), 1);
        let (_, going_on) = &found[0];
        assert_eq!(going_on.journal.id(), id);
        assert!(going_on.handled("a") && !going_on.handled("b"));
        assert!(going_on.done[0].written);
        assert_eq!(going_on.begun[0].chat, Some(chat));
        assert!(going_on.paused && going_on.out.is_empty());
        assert!(found_none(&dir, Path::new("/vaults/other")));
        let _ = fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    fn found_none(dir: &Path, root: &Path) -> bool {
        open_all(dir, root).is_empty()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_line_cut_off_is_ignored_and_cut() {
        let dir = dir("cut");
        let root = Path::new("/vaults/home");
        let id = Id::generate();
        let mut journal = Journal::create(&dir, root, id, &head(None)).unwrap();
        journal.done(&Done::of("a"));
        drop(journal);
        let path = dir.join(file_name(root, id));
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(br#"{"done":{"ite"#).unwrap();
        drop(file);

        let (_, mut going_on) = found(&dir, root).pop().unwrap();
        assert_eq!(going_on.done.len(), 1);
        going_on.journal.done(&Done::of("b"));
        drop(going_on);
        let (_, going_on) = found(&dir, root).pop().unwrap();
        let done: Vec<&str> = going_on.done.iter().map(|d| d.item.as_str()).collect();
        assert_eq!(done, ["a", "b"]);
        let _ = fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_item_under_way_at_two_crashes_is_left_out() {
        let dir = dir("crashes");
        let root = Path::new("/vaults/home");
        let id = Id::generate();
        let mut journal = Journal::create(&dir, root, id, &head(None)).unwrap();
        let begin = |journal: &mut Journal, item: &str| {
            journal.begun(&Begun {
                item: item.into(),
                chat: None,
            })
        };
        begin(&mut journal, "a");
        drop(journal); // a crash

        let (_, mut going_on) = found(&dir, root).pop().unwrap();
        assert!(going_on.out.is_empty(), "once");
        begin(&mut going_on.journal, "a");
        going_on.journal.close();
        let (_, mut going_on) = found(&dir, root).pop().unwrap();
        assert!(going_on.out.is_empty(), "a close isn't a crash");
        begin(&mut going_on.journal, "a");
        begin(&mut going_on.journal, "b");
        drop(going_on); // a crash

        let (_, going_on) = found(&dir, root).pop().unwrap();
        assert_eq!(going_on.out, ["a"]);
        assert!(going_on.handled("a") && !going_on.handled("b"));
        assert_eq!(going_on.begun.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_journal_another_avelor_holds_is_left() {
        let dir = dir("held");
        let root = Path::new("/vaults/home");
        let first = Id::generate();
        let held = Journal::create(&dir, root, first, &head(None)).unwrap();
        assert!(found_none(&dir, root), "another Avelor holds it");
        drop(held);
        let second = Id::generate();
        let next = Journal::create(&dir, root, second, &head(Some(first))).unwrap();
        drop(next);
        let found = found(&dir, root);
        let heads: Vec<Option<Id>> = found.iter().map(|(head, _)| head.after).collect();
        assert_eq!(heads.len(), 2);
        assert!(heads.contains(&Some(first)));
        let _ = fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn work_that_cant_be_read_goes_with_its_journal() {
        #[derive(Deserialize)]
        struct Other {
            #[allow(dead_code)]
            account: Id,
        }
        let dir = dir("work");
        let root = Path::new("/vaults/home");
        for _ in 0..2 {
            drop(Journal::create(&dir, root, Id::generate(), &head(None)).unwrap());
        }
        let mut left = left(&dir, root).into_iter();
        let (first, second) = (left.next().unwrap(), left.next().unwrap());
        let kept = second.journal.id;
        assert!(first.take::<Other>().is_none());
        let (work, going_on) = second.take::<Value>().unwrap();
        assert_eq!(work["emails"][0], "a");
        assert_eq!(going_on.journal.id(), kept);
        drop(going_on);
        let found = open_all(&dir, root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.id, kept);
        let _ = fs::remove_dir_all(&dir);
    }
}
