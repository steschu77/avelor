//! A contact's photo (vault.md#contact): a JPEG beside the contact's file,
//! named in `contact.photo`. It moves, is renamed and goes to the trash
//! with its contact as a document's original does ([`original_file`]); a
//! step keeps the photo it wrote over or removed, in memory, for Undo.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use av_utils::fs::write_atomic;
use av_utils::id::Id;

use super::{Changes, Entry, FileStep, Index, OnConflict, SaveOutcome, original_file};
use crate::envelope::DocumentType;

// ----------------------------------------------------------------------------
/// A contact's photo as a step keeps it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Photo {
    /// No photo, or none where the contact says.
    Absent,
    /// The photo file's bytes.
    File(Vec<u8>),
}

impl Photo {
    // ------------------------------------------------------------------------
    /// `entry`'s photo as it is on disk.
    pub(super) fn of(entry: &Entry) -> Result<Self> {
        let Some(path) = photo_path(entry) else {
            return Ok(Photo::Absent);
        };
        match fs::read(&path) {
            Ok(bytes) => Ok(Photo::File(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Photo::Absent),
            Err(e) => Err(e.into()),
        }
    }
}

// ----------------------------------------------------------------------------
impl Index {
    // ------------------------------------------------------------------------
    /// Where the photo of the contact `id` is, beside its file; `None`
    /// without one.
    pub fn photo_path(&self, id: &Id) -> Option<PathBuf> {
        photo_path(self.exact(id)?)
    }

    // ------------------------------------------------------------------------
    /// Set the photo of the contact `id` to `jpeg`, written over the one it
    /// has or beside its file with its name and `.jpg`, and named in
    /// `contact.photo`; `None` removes it. A conflict writes nothing. Its
    /// step holds the photo before and after.
    pub fn set_photo(
        &mut self,
        id: &Id,
        jpeg: Option<Vec<u8>>,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        self.check_writable(id)?;
        let entry = self.exact(id).ok_or(Error::NotFound)?;
        if entry.doc.kind() != DocumentType::Contact {
            return Err(Error::WrongKind);
        }
        if entry.changed_on_disk()? {
            return Ok(SaveOutcome::Conflict(*id));
        }
        let was = Photo::of(entry)?;
        let at = photo_path(entry);
        let before = entry.doc.snapshot();
        let outcome = match &jpeg {
            Some(bytes) => {
                let name = match at.as_deref().and_then(Path::file_name) {
                    Some(name) => name.to_string_lossy().into_owned(),
                    None => photo_name(&entry.local).ok_or(Error::NotFound)?,
                };
                let path = entry.path.with_file_name(&name);
                if at.is_none() && path.try_exists()? {
                    return Err(Error::FileExists { path });
                }
                write_atomic(&path, bytes)?;
                let written =
                    self.write_change(id, OnConflict::Refuse, |d| name_photo(d, Some(name)));
                if !matches!(
                    written,
                    Ok((SaveOutcome::Saved | SaveOutcome::Unchanged, _))
                ) {
                    match &was {
                        Photo::File(bytes) => write_atomic(&path, bytes)?,
                        Photo::Absent => remove_photo(&path)?,
                    }
                }
                written?.0
            }
            None => {
                let (outcome, _) =
                    self.write_change(id, OnConflict::Refuse, |d| name_photo(d, None))?;
                if let (SaveOutcome::Saved | SaveOutcome::Unchanged, Some(at)) = (outcome, &at) {
                    remove_photo(at)?;
                }
                outcome
            }
        };
        let now = match jpeg {
            Some(bytes) => Photo::File(bytes),
            None => Photo::Absent,
        };
        if matches!(outcome, SaveOutcome::Conflict(_))
            || (outcome, &was) == (SaveOutcome::Unchanged, &now)
        {
            return Ok(outcome);
        }
        if outcome == SaveOutcome::Saved {
            changes.saved.push(*id);
        }
        changes.photos.push(*id);
        let entry = self.exact(id).ok_or(Error::NotFound)?;
        let step = FileStep::saved(*id, entry.local.clone(), before, entry.doc.snapshot());
        changes.wrote(step.with_photo(was, now));
        Ok(SaveOutcome::Saved)
    }

    // ------------------------------------------------------------------------
    /// Put `photo`, a step's, as `id`'s: written to the file its contact
    /// names, or the file it named before, at `was`, removed.
    pub(super) fn put_photo(
        &self,
        id: &Id,
        was: Option<PathBuf>,
        photo: &Photo,
        changes: &mut Changes,
    ) -> Result<()> {
        match photo {
            Photo::File(bytes) => {
                let path = self.photo_path(id).ok_or(Error::NotFound)?;
                write_atomic(&path, bytes)?;
            }
            Photo::Absent => {
                if let Some(was) = was {
                    remove_photo(&was)?;
                }
            }
        }
        changes.photos.push(*id);
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// Where `entry`'s photo is, if it is a contact naming one.
pub(super) fn photo_path(entry: &Entry) -> Option<PathBuf> {
    if entry.doc.original().is_some() {
        return None;
    }
    Some(entry.path.with_file_name(original_file(&entry.doc)?))
}

// ----------------------------------------------------------------------------
/// The name of a photo of the contact whose file is `local`: its own with
/// `jpg` for its extension, so the two sort together and the photo follows
/// the contact's name (`filename::original_renamed`).
fn photo_name(local: &Path) -> Option<String> {
    Some(format!("{}.jpg", local.file_stem()?.to_str()?))
}

// ----------------------------------------------------------------------------
fn name_photo(doc: &mut crate::document::Document, name: Option<String>) {
    let mut contact = doc.roles().contact.clone().unwrap_or_default();
    contact.photo = name;
    doc.set_contact(Some(contact));
}

// ----------------------------------------------------------------------------
/// Remove the photo file at `path`, if it is there.
fn remove_photo(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
