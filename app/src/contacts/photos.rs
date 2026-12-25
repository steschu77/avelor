//! Contacts' photos (vault.md#contact): chosen in the system's file picker,
//! dropped or pasted on the page, or Google's (`google::contacts`); each
//! made a JPEG of at most `SIZE` pixels a side, upright, as the scans'
//! previews are (`sys::preview`), and written beside the contact as a step
//! to undo. The page gets them as `data:` URLs (`contact_photos`).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

use av_utils::base64::{from_base64, to_base64};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::envelope::DocumentType;
use av_vault::vault::SaveOutcome;
use serde::Deserialize;

use crate::app::App;
use crate::protocol::Req;
use crate::structure::{answer, named};
use crate::sys;
use crate::texts::{self, Text};

/// A photo's longest side, in pixels.
pub const SIZE: u32 = 512;

/// What the file picker offers: the formats both platforms read, HEIC
/// where its codec is installed.
const IMAGES: &str = "*.jpg;*.jpeg;*.png;*.gif;*.bmp;*.webp;*.tif;*.tiff;*.heic";

// ----------------------------------------------------------------------------
/// `contact_photo_set`: an image file the page has, dropped or pasted.
#[derive(Deserialize)]
pub struct PhotoRequest {
    id: Id,
    /// The file's bytes, in base64.
    data: String,
}

// ----------------------------------------------------------------------------
/// `contact_photos {ids}`: the photos of those contacts that have one, as
/// JPEG `data:` URLs by id.
pub fn contact_photos(app: &mut App, req: Req, ids: Vec<Id>) {
    let index = app.vault.index();
    let mut photos = BTreeMap::new();
    for id in ids {
        let Some(path) = index.photo_path(&id) else {
            continue;
        };
        match fs::read(&path) {
            Ok(bytes) => {
                let url = format!("data:image/jpeg;base64,{}", to_base64(&bytes));
                photos.insert(id, url);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => log::warn!("{path:?}: {e}"),
        }
    }
    req.ok(photos);
}

// ----------------------------------------------------------------------------
/// `contact_photo_choose {id}`: a photo for the contact `id` chosen in the
/// system's file picker, then as `contact_photo_set`; answered without an
/// id if the dialog was cancelled.
pub fn contact_photo_choose(app: &mut App, req: Req, id: Id) {
    if let Err(e) = check(app, &id) {
        return answer(app, req, Err(e), None);
    }
    app.on_ui(
        |owner| {
            let title = texts::text("contact_photo.pick");
            sys::pick_file(owner, title, texts::text("contact_photo.images"), IMAGES)
        },
        move |app, picked| match picked {
            Some(path) => write(app, req, id, move || sys::preview(&path, SIZE, SIZE)),
            None => answer(app, req, Ok(SaveOutcome::Unchanged), None),
        },
    );
}

// ----------------------------------------------------------------------------
/// `contact_photo_set {id, data}`: the image `data` made the photo of the
/// contact `id`, written over the one it has, as a step.
pub fn contact_photo_set(app: &mut App, req: Req, request: PhotoRequest) {
    let PhotoRequest { id, data } = request;
    if let Err(e) = check(app, &id) {
        return answer(app, req, Err(e), None);
    }
    let bytes = from_base64(&data);
    write(app, req, id, move || sys::preview_bytes(&bytes, SIZE, SIZE));
}

// ----------------------------------------------------------------------------
/// `contact_photo_remove {id}`: the photo of the contact `id` removed, as a
/// step.
pub fn contact_photo_remove(app: &mut App, req: Req, id: Id) {
    let step = Text::new("undo.contact_photo_remove").arg("title", named(app, &id, ""));
    let result = app.step(&req, step, |index, changes| {
        index.set_photo(&id, None, changes)
    });
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// The photo `make` makes on a worker written as the contact `id`'s; an
/// image it can't read is said so.
fn write(app: &mut App, req: Req, id: Id, make: impl FnOnce() -> Result<Vec<u8>> + Send + 'static) {
    app.run(
        move |_| {
            let _thread = sys::ImageThread::new();
            make()
        },
        move |app, made| match made {
            Ok(jpeg) => {
                let step = Text::new("undo.contact_photo_set").arg("title", named(app, &id, ""));
                let result = app.step(&req, step, |index, changes| {
                    index.set_photo(&id, Some(jpeg), changes)
                });
                answer(app, req, result, Some(id));
            }
            Err(e) => {
                log::info!("A photo of {id} not read: {e}");
                req.fail(e, Text::new("contact_photo.unreadable"));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `id` is a contact whose photo can be written.
fn check(app: &App, id: &Id) -> Result<()> {
    match app.vault.index().entry(id) {
        Some(entry) if entry.doc().kind() != DocumentType::Contact => Err(Error::WrongKind),
        Some(entry) if !entry.is_writable() => Err(Error::NotWritable {
            path: entry.local().to_path_buf(),
        }),
        Some(_) => Ok(()),
        None => Err(Error::NotFound),
    }
}
