//! What an operation did, and its step: what each file it wrote held before
//! and after, to undo and redo (`saving.md#undo`, [`Index::replay`]).

use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use av_utils::fs::FileStamp;
use av_utils::id::Id;

use super::photos::{Photo, photo_path};
use super::{Index, SaveOutcome};
use crate::document::Document;
use crate::envelope::Envelope;
use crate::shared::ContactRef;

// ----------------------------------------------------------------------------
/// What an operation did to the entities, an edit or taking in a change made
/// outside the app ([`Index::reload`]), so the caller can push exactly the
/// changed ones. Filled in as the operation goes, so it is accurate even when
/// the operation fails part-way.
#[derive(Debug, Default)]
pub struct Changes {
    /// Who the operation is by, given: a new entity's source names them
    /// (`Index::create`).
    pub by: Option<ContactRef>,
    /// Entities new in the index: made in the app, each written to its own
    /// new file, restored from the trash ([`Index::restore`]), or found in a
    /// file changed outside the app.
    pub created: Vec<Id>,
    /// Entities whose file was rewritten, or read again.
    pub saved: Vec<Id>,
    /// Entities that left the index: their file was moved to `.trash`, or is
    /// gone.
    pub trashed: Vec<Id>,
    /// The vault-relative paths their files had, and the one a file had
    /// before a save renamed it.
    pub trashed_files: Vec<PathBuf>,
    /// Entities whose file a save gave a new name (vault.md#filenames).
    pub renamed: Vec<Id>,
    /// Entities of `saved` whose body the write changed, so a view showing
    /// the old body can load the new one.
    pub content: Vec<Id>,
    /// Contacts whose photo file was written or removed, so a view showing
    /// the old photo can load the new one.
    pub photos: Vec<Id>,
    /// What each written file held before and after, in the order written:
    /// the operation's step, to undo and redo ([`Index::replay`]).
    pub files: Vec<FileStep>,
}

impl Changes {
    // ------------------------------------------------------------------------
    /// Keep `step`, a file's part in the operation's step.
    pub(super) fn wrote(&mut self, step: FileStep) {
        FileStep::join(&mut self.files, step);
    }
}

// ----------------------------------------------------------------------------
/// Which way a step is taken (`saving.md#undo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Back: each file as it was before the step.
    Undo,
    /// Forth again: each file as the step left it.
    Redo,
}

// ----------------------------------------------------------------------------
/// A file's part in a step (`saving.md#undo`): where the file of `id`, at
/// `local` in the vault (vault-relative), was before the step, and after.
#[derive(Debug, Clone, PartialEq)]
pub struct FileStep {
    pub(super) id: Id,
    pub(super) local: PathBuf,
    pub(super) before: Place,
    pub(super) after: Place,
}

// ----------------------------------------------------------------------------
/// Where a step's file is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Place {
    /// In the vault, holding a state.
    Vault(FileState),
    /// In the trash, where a move put it; `None` before any did, for a file
    /// the step made.
    Trash(Option<InTrash>),
}

// ----------------------------------------------------------------------------
/// Where a step's file is in the trash: its path, vault-relative (in
/// `.trash/`), and its stamp, which it keeps while nothing changes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InTrash {
    pub(super) at: PathBuf,
    pub(super) stamp: Option<FileStamp>,
}

impl FileStep {
    // ------------------------------------------------------------------------
    /// The file of `id` rewritten from `before` to `after`, as
    /// `Document::snapshot` takes them.
    pub(super) fn saved(
        id: Id,
        local: PathBuf,
        before: (Option<Envelope>, String),
        after: (Option<Envelope>, String),
    ) -> Self {
        let body_changed = before.1 != after.1;
        let state = |(envelope, body): (Option<Envelope>, String)| FileState {
            envelope: envelope.map(Box::new),
            body: body_changed.then_some(body),
            photo: None,
        };
        FileStep {
            id,
            local,
            before: Place::Vault(state(before)),
            after: Place::Vault(state(after)),
        }
    }

    // ------------------------------------------------------------------------
    /// This step, which wrote the file's photo from `before` to `after`.
    pub(super) fn with_photo(mut self, before: Photo, after: Photo) -> Self {
        for (place, photo) in [(&mut self.before, before), (&mut self.after, after)] {
            if let Place::Vault(state) = place {
                state.photo = Some(photo);
            }
        }
        self
    }

    // ------------------------------------------------------------------------
    /// The file of `doc` made at `local`.
    pub(super) fn created(local: PathBuf, doc: &Document) -> Self {
        FileStep {
            id: doc.id(),
            local,
            before: Place::Trash(None),
            after: Place::Vault(FileState::of(doc)),
        }
    }

    // ------------------------------------------------------------------------
    /// The file of `id`, at `local` and holding `state`, moved to the trash
    /// at `trashed`.
    pub(super) fn trashed(id: Id, local: PathBuf, state: FileState, trashed: InTrash) -> Self {
        FileStep {
            id,
            local,
            before: Place::Vault(state),
            after: Place::Trash(Some(trashed)),
        }
    }

    // ------------------------------------------------------------------------
    /// The file of `id`, in the trash at `trashed`, moved back to `local`
    /// and holding `state`.
    pub(super) fn restored(id: Id, local: PathBuf, trashed: InTrash, state: FileState) -> Self {
        FileStep {
            id,
            local,
            before: Place::Trash(Some(trashed)),
            after: Place::Vault(state),
        }
    }

    // ------------------------------------------------------------------------
    /// The entity whose file it is.
    pub fn id(&self) -> &Id {
        &self.id
    }

    // ------------------------------------------------------------------------
    /// Whether the step made the file.
    pub fn is_making(&self) -> bool {
        self.before == Place::Trash(None)
    }

    // ------------------------------------------------------------------------
    /// The file was renamed since, to `local` (vault-relative): a step
    /// replayed puts it there.
    pub fn renamed(&mut self, local: &Path) {
        self.local = local.to_path_buf();
    }

    // ------------------------------------------------------------------------
    /// Where `op` expects the file, and where it leaves it.
    pub(super) fn transition(&self, op: Op) -> (&Place, &Place) {
        match op {
            Op::Undo => (&self.after, &self.before),
            Op::Redo => (&self.before, &self.after),
        }
    }

    // ------------------------------------------------------------------------
    /// Where `op` leaves the file, to note where in the trash it went.
    fn target_mut(&mut self, op: Op) -> &mut Place {
        match op {
            Op::Undo => &mut self.before,
            Op::Redo => &mut self.after,
        }
    }

    // ------------------------------------------------------------------------
    /// The steps `files` and `later` as one step: a file written in both
    /// goes from what it held before the first to what it held after the
    /// last, in the place of the first.
    pub fn joined(mut files: Vec<FileStep>, later: Vec<FileStep>) -> Vec<FileStep> {
        for step in later {
            FileStep::join(&mut files, step);
        }
        files
    }

    // ------------------------------------------------------------------------
    /// Add `step` to `files`: after the step of its file if `files` has one
    /// (`then`), else as one of its own.
    fn join(files: &mut Vec<FileStep>, step: FileStep) {
        match files.iter_mut().find(|file| file.id == step.id) {
            Some(first) => first.then(step),
            None => files.push(step),
        }
    }

    // ------------------------------------------------------------------------
    /// This step of a file followed by `later`, the same file's.
    fn then(&mut self, later: FileStep) {
        self.local = later.local;
        // A body or a photo the first left alone was then what the later
        // found.
        if let (Place::Vault(was), Place::Vault(found)) = (&mut self.before, later.before) {
            was.body = was.body.take().or(found.body);
            was.photo = was.photo.take().or(found.photo);
        }
        match (&mut self.after, later.after) {
            (Place::Vault(then), Place::Vault(last)) => {
                then.envelope = last.envelope;
                then.body = last.body.or(then.body.take());
                then.photo = last.photo.or(then.photo.take());
            }
            (then, last) => *then = last,
        }
    }
}

// ----------------------------------------------------------------------------
/// What a step keeps of a file: its frontmatter, and its body and a contact's
/// photo only where the step changed them, so undoing a title keeps the text
/// written since. The frontmatter's source block, the bookkeeping of the
/// writer the file came from (a calendar sync's `remote` properties), is no
/// part of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FileState {
    envelope: Option<Box<Envelope>>,
    pub(super) body: Option<String>,
    photo: Option<Photo>,
}

impl FileState {
    // ------------------------------------------------------------------------
    /// All `doc` holds: its frontmatter and its body.
    pub(super) fn of(doc: &Document) -> Self {
        let (envelope, body) = doc.snapshot();
        FileState {
            envelope: envelope.map(Box::new),
            body: Some(body),
            photo: None,
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `doc` holds this state, whatever its source block.
    fn held_by(&self, doc: &Document) -> bool {
        sourceless(doc.envelope()) == sourceless(self.envelope.as_deref())
            && self.body.as_ref().is_none_or(|body| body == doc.content())
    }

    // ------------------------------------------------------------------------
    /// Put this state into `doc`; its body stays where the state has none,
    /// and its source block as it is, unless the step was an import, which
    /// gave it.
    fn put(&self, doc: &mut Document) {
        let body = self
            .body
            .clone()
            .unwrap_or_else(|| doc.content().to_string());
        let envelope = self.envelope.as_deref().map(|envelope| {
            let mut envelope = envelope.clone();
            if envelope.foreign.is_none() && !doc.is_foreign() {
                envelope.source = doc.envelope().and_then(|now| now.source.clone());
            }
            envelope
        });
        doc.restore((envelope, body));
    }
}

// ----------------------------------------------------------------------------
/// `envelope` without its source block (`FileState`).
fn sourceless(envelope: Option<&Envelope>) -> Option<Envelope> {
    envelope.map(|envelope| Envelope {
        source: None,
        ..envelope.clone()
    })
}

// ----------------------------------------------------------------------------
impl Index {
    // ------------------------------------------------------------------------
    /// Keep the step of the write of `id` in `changes`: from what it held
    /// `before` (`Document::snapshot`) to what it holds now.
    pub(super) fn keep_step(
        &self,
        id: &Id,
        before: Option<(Option<Envelope>, String)>,
        changes: &mut Changes,
    ) {
        let (Some(entry), Some(before)) = (self.exact(id), before) else {
            return;
        };
        let local = entry.local.clone();
        changes.wrote(FileStep::saved(*id, local, before, entry.doc.snapshot()));
    }

    // ------------------------------------------------------------------------
    /// Take a step, the files an operation wrote (`saving.md#undo`), back
    /// (`Op::Undo`, the last written first) or forth again (`Op::Redo`).
    /// Nothing is written unless every file is where the step expects it and
    /// holds what it held, on disk too; else the first that isn't is the
    /// conflict. Where a file goes in the trash is noted in `files`, for the
    /// way back.
    pub fn replay(
        &mut self,
        files: &mut [FileStep],
        op: Op,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        // Every file checked before any is written: a conflict writes nothing.
        for file in files.iter() {
            let (expected, target) = file.transition(op);
            if !self.holds(file, expected, target)? {
                return Ok(SaveOutcome::Conflict(file.id));
            }
        }
        let mut order: Vec<&mut FileStep> = files.iter_mut().collect();
        if op == Op::Undo {
            order.reverse();
        }
        let mut outcome = SaveOutcome::Unchanged;
        for file in order {
            match self.move_file(file, op, changes)? {
                SaveOutcome::Saved => outcome = SaveOutcome::Saved,
                SaveOutcome::Unchanged => {}
                conflict => return Ok(conflict),
            }
        }
        Ok(outcome)
    }

    // ------------------------------------------------------------------------
    /// Whether `file` is at `place`, to go to `target`: in the vault holding
    /// its state, in memory and on disk, and writable, or deletable for the
    /// trash; or in the trash as it went in, its place in the vault free.
    pub(super) fn holds(&self, file: &FileStep, place: &Place, target: &Place) -> Result<bool> {
        match place {
            Place::Vault(state) => {
                let Some(entry) = self.exact(&file.id) else {
                    return Ok(false);
                };
                let may = match target {
                    // An import that was undone is done again.
                    Place::Vault(_) => entry.is_writable() || entry.is_importable(),
                    Place::Trash(_) => entry.is_deletable(),
                };
                if !may {
                    return Err(Error::NotWritable {
                        path: entry.local.clone(),
                    });
                }
                let photo_held = match &state.photo {
                    Some(photo) => Photo::of(entry)? == *photo,
                    None => true,
                };
                Ok(state.held_by(&entry.doc) && photo_held && !entry.changed_on_disk()?)
            }
            Place::Trash(Some(trashed)) => Ok(self.in_trash(trashed)
                && self.exact(&file.id).is_none()
                && !self.root.join(&file.local).exists()
                && self.original_free(trashed, &file.local)),
            Place::Trash(None) => Ok(false),
        }
    }

    // ------------------------------------------------------------------------
    /// Move `file` from where `op` finds it to where it leaves it: within
    /// the vault, into the trash or out of it.
    fn move_file(
        &mut self,
        file: &mut FileStep,
        op: Op,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        let id = file.id;
        let moved = match file.transition(op) {
            (Place::Vault(_), Place::Vault(state)) => self.put_state(&id, state, changes),
            (Place::Trash(Some(trashed)), Place::Vault(state)) => {
                let state = state.clone();
                self.out_of_trash(&id, trashed, &file.local, changes)?;
                // Joined to a step before its move to the trash, it may
                // have held something else then.
                let put = self.put_state(&id, &state, changes)?;
                Ok(SaveOutcome::Saved.and(put))
            }
            (Place::Vault(_), Place::Trash(_)) => {
                let trashed = self.move_to_trash(&id, changes)?;
                *file.target_mut(op) = Place::Trash(Some(trashed));
                Ok(SaveOutcome::Saved)
            }
            (Place::Trash(None), Place::Vault(_)) => Err(Error::NotFound),
            (Place::Trash(_), Place::Trash(_)) => Ok(SaveOutcome::Unchanged),
        };
        // The save may have renamed it, and a step being replayed is out of
        // the history, which follows renames.
        if let Some(entry) = self.exact(&id) {
            file.renamed(&entry.local);
        }
        moved
    }

    // ------------------------------------------------------------------------
    /// Put `state` into `id`'s file, and its photo beside it.
    fn put_state(
        &mut self,
        id: &Id,
        state: &FileState,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        let was = self.exact(id).and_then(photo_path);
        let put = self.update(id, changes, |d| state.put(d))?;
        match (&state.photo, put) {
            (_, SaveOutcome::Conflict(_)) | (None, _) => Ok(put),
            (Some(photo), _) => {
                self.put_photo(id, was, photo, changes)?;
                Ok(SaveOutcome::Saved)
            }
        }
    }
}
