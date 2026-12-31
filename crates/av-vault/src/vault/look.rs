//! A look at the vault's files while the app runs (saving.md#file-checks):
//! what other programs changed, added, moved or deleted since the app last
//! read or wrote it, found by the files' stamps ([`look`], on a worker) and
//! taken into the index ([`Index::take_in`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use av_utils::fs::FileStamp;
use av_utils::id::Id;

use super::indexing::{IndexControl, Walk, walk};
use super::{Changes, Entry, Index, parse_file, read_file};

// ----------------------------------------------------------------------------
/// Files by vault-relative path, each with its stamp; `None` for one that has
/// none, as it is gone.
pub type KnownFiles = HashMap<PathBuf, Option<FileStamp>>;

// ----------------------------------------------------------------------------
/// What a look found of one file, `was` the stamp it was known with.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Seen {
    /// A file with another stamp than it was known with, or a new one, read.
    Read {
        entry: Entry,
        was: Option<FileStamp>,
    },
    /// A file that couldn't be read, by its vault-relative path.
    Unread {
        local: PathBuf,
        stamp: Option<FileStamp>,
    },
    Gone {
        local: PathBuf,
        was: Option<FileStamp>,
    },
}

// ----------------------------------------------------------------------------
/// What taking in what a look found came to ([`Index::take_in`]).
#[derive(Debug, Default)]
pub struct Taken {
    /// The files left as they are, with the stamp they have now: not to be
    /// read again until they change once more.
    pub left: KnownFiles,
    /// The entities whose file was left: the app wrote it, or the caller
    /// asked for it (`keep`).
    pub asked: Vec<Id>,
    /// Whether another look is needed: the app changed a file meanwhile.
    pub again: bool,
}

// ----------------------------------------------------------------------------
/// Look at the files of the vault `root`: those that aren't as the index has
/// them (`known`, [`Index::files`]) go to `on_seen`, the ones there first,
/// then those gone, until it answers `Stop`. Only a file that is new or has
/// another stamp is read, and none that is still as an earlier look `left` it
/// ([`Taken::left`]).
///
/// A file counts as gone only if its folder could be listed, and never when
/// no file is found at all: a drive that went away empties no vault.
///
/// Returns the folders it listed, to watch.
pub fn look(
    root: &Path,
    known: &KnownFiles,
    left: &KnownFiles,
    mut on_seen: impl FnMut(Seen) -> IndexControl,
) -> Vec<PathBuf> {
    let Walk {
        files,
        folders,
        failed,
    } = walk(root);
    for (path, error) in &failed {
        log::warn!("{path:?}: {error}");
    }
    if files.is_empty() && !known.is_empty() {
        log::info!("No file found in {root:?}: nothing taken in");
        return folders;
    }

    let there: HashSet<&Path> = files.iter().map(|found| found.local.as_path()).collect();
    let gone: Vec<(PathBuf, Option<FileStamp>)> = known
        .iter()
        .filter(|(local, _)| !there.contains(local.as_path()))
        .filter(|(local, _)| left.get(*local) != Some(&None))
        .filter(|(local, _)| {
            let path = root.join(local);
            // Asked again: a file replaced while its folder was listed may
            // be missing from the listing.
            !failed.iter().any(|(at, _)| path.starts_with(at))
                && matches!(FileStamp::read(&path), Ok(None))
        })
        .map(|(local, was)| (local.clone(), *was))
        .collect();

    for found in files {
        let was = known.get(&found.local);
        let unchanged = [was, left.get(&found.local)].contains(&Some(&found.stamp));
        if unchanged || found.local.to_str().is_none() {
            continue;
        }
        let seen = match read_file(&found.path) {
            Ok(file) => Seen::Read {
                entry: parse_file(found.path, found.local, found.readonly, found.format, file),
                was: was.copied().flatten(),
            },
            Err(err) => {
                log::warn!("{:?}: {err}", found.path);
                Seen::Unread {
                    local: found.local,
                    stamp: found.stamp,
                }
            }
        };
        if matches!(on_seen(seen), IndexControl::Stop) {
            return folders;
        }
    }
    for (local, was) in gone {
        if matches!(on_seen(Seen::Gone { local, was }), IndexControl::Stop) {
            return folders;
        }
    }
    folders
}

// ----------------------------------------------------------------------------
impl Index {
    // ------------------------------------------------------------------------
    /// The index's files, for a look at them ([`look`]).
    pub fn files(&self) -> KnownFiles {
        self.documents
            .iter()
            .filter(|entry| !entry.is_unsaved())
            .map(|entry| (entry.local.clone(), entry.doc.stamp()))
            .collect()
    }

    // ------------------------------------------------------------------------
    /// Take in what a look found, `changes` getting what became of the
    /// entities:
    /// - a file changed or gone that the app had only read: as it is now;
    /// - a new file: its entity, unless the vault has one of its `id` (a
    ///   copy, which an indexing leaves out too);
    /// - a file moved: its entity at the new path;
    /// - a file whose entity is as it was: only its stamp.
    ///
    /// Left alone, for the user to decide ([`Index::refresh`]): a file that
    /// changed after the app wrote its own edits to it, and those of the
    /// entities `keep`. So is a file the app wrote since the look began.
    pub fn take_in(&mut self, seen: Vec<Seen>, keep: &[Id], changes: &mut Changes) -> Taken {
        let at = self.documents.iter().filter(|entry| !entry.is_unsaved());
        let at = at.map(|entry| (entry.local.clone(), entry.doc.id()));
        let mut round = Round {
            keep,
            at: at.collect(),
            taken: Taken::default(),
        };
        for seen in seen {
            match seen {
                Seen::Read { entry, was } => {
                    self.take_in_file(entry, was, &mut round, changes);
                }
                Seen::Unread { local, stamp } => {
                    round.taken.left.insert(local, stamp);
                }
                Seen::Gone { local, was } => self.take_in_gone(local, was, &mut round, changes),
            }
        }
        round.taken
    }

    // ------------------------------------------------------------------------
    fn take_in_gone(
        &mut self,
        local: PathBuf,
        was: Option<FileStamp>,
        round: &mut Round,
        changes: &mut Changes,
    ) {
        // None there: it was moved, or the app itself moved or trashed it.
        let id = round.at.get(&local).copied();
        let Some((id, entry)) = id.and_then(|id| Some((id, self.exact(&id)?))) else {
            return;
        };
        if entry.doc.stamp() != was {
            round.taken.again = true;
        } else if entry.written || round.keep.contains(&id) {
            round.leave(local, None, Some(id));
        } else {
            self.leave(&id, changes);
        }
    }

    // ------------------------------------------------------------------------
    fn take_in_file(
        &mut self,
        fresh: Entry,
        was: Option<FileStamp>,
        round: &mut Round,
        changes: &mut Changes,
    ) {
        let (local, stamp) = (fresh.local.clone(), fresh.doc.stamp());
        // The entity whose file this is: at its path, or moved from another.
        let id = round.at.get(&local).copied();
        let known_here = id.is_some();
        let own = fresh.doc.id();
        if fresh.doc.adopted() && id != Some(own) {
            let other = self.by_id.get(&own).map(|&i| &self.documents[i]);
            let other = other.map(|entry| entry.local.clone());
            if self.make_way(&own, changes)
                && let Some(other) = other
                && let Some(id) = changes.created.last()
            {
                round.at.insert(other, *id);
            }
        }
        let id = id.unwrap_or_else(|| fresh.doc.id());
        if !known_here && !matches!(FileStamp::read(&fresh.path), Ok(now) if now == stamp) {
            // Changed again, or the app moved or trashed it since.
            round.taken.again = true;
            return;
        }
        let Some(&i) = self.by_id.get(&id) else {
            round.at.insert(local, id);
            self.insert(fresh);
            changes.created.push(id);
            return;
        };
        let entry = &mut self.documents[i];
        let moved = entry.local != local;
        if moved && !matches!(FileStamp::read(&entry.path), Ok(None)) {
            log::warn!("{local:?}: {id} is in the vault already");
            return round.leave(local, stamp, None);
        }
        if !moved && entry.doc.stamp() != was {
            round.taken.again = true;
            return;
        }
        let same = entry.doc.holds_same(&fresh.doc);
        if !same && (entry.written || round.keep.contains(&id)) {
            return round.leave(local, stamp, Some(id));
        }
        if moved {
            entry.path = fresh.path.clone();
            let before = std::mem::replace(&mut entry.local, local.clone());
            round.at.remove(&before);
            round.at.insert(local.clone(), id);
            changes.trashed_files.push(before);
            changes.renamed.push(id);
        }
        if same {
            entry.doc.stamp_as(stamp);
            (entry.bom, entry.crlf, entry.readonly) = (fresh.bom, fresh.crlf, fresh.readonly);
            if moved {
                changes.saved.push(id);
            }
        } else if self.replace(&id, fresh, changes).is_none() {
            round.leave(local, stamp, None);
        }
    }
}

// ----------------------------------------------------------------------------
/// One call of [`Index::take_in`].
struct Round<'a> {
    keep: &'a [Id],
    /// The entity of each file.
    at: HashMap<PathBuf, Id>,
    taken: Taken,
}

impl Round<'_> {
    // ------------------------------------------------------------------------
    /// Leave the file at `local`, stamped `stamp`, as it is: `asked`, its
    /// entity, if the user decides about it.
    fn leave(&mut self, local: PathBuf, stamp: Option<FileStamp>, asked: Option<Id>) {
        self.taken.left.insert(local, stamp);
        self.taken.asked.extend(asked);
    }
}
