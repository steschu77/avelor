//! A folder picked to import from once (import.md#files): the scan commands
//! take it as they take a watch, but know its files by their content.

use std::collections::HashMap;
use std::path::PathBuf;

use av_utils::cancel::Cancel;
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_utils::sha256::sha256_hex;
use serde::Deserialize;
use serde_json::json;

use super::refuse_statements;
use crate::app::App;
use crate::feature_settings::WatchKind;
use crate::protocol::Req;
use crate::sys;
use crate::watches::{Collect, FolderFile, WatchSettings};

// ----------------------------------------------------------------------------
/// `scan_folder`'s args: the dialog's title, and what a watch of the type
/// takes, filled in by the page.
#[derive(Deserialize)]
pub(crate) struct FolderRequest {
    title: String,
    #[serde(rename = "type")]
    kind: WatchKind,
    #[serde(default)]
    patterns: Vec<String>,
    #[serde(default)]
    collect: Option<Collect>,
}

// ----------------------------------------------------------------------------
/// `scan_folder {title, type, patterns?, collect?}`: let the user pick a
/// folder to import from once. Answers `{watch}`, the folder as the `watch`
/// event has one, whose `id` the scan commands take until another vault is
/// opened; null if the dialog was cancelled.
pub fn scan_folder(app: &mut App, req: Req, request: FolderRequest) {
    if request.kind == WatchKind::Statements {
        return refuse_statements(req);
    }
    let title = request.title.clone();
    app.on_ui(
        move |owner| sys::pick_folder(owner, &title),
        move |app, picked| match picked {
            Some(path) => take(app, req, request, path),
            None => req.ok(json!({ "watch": null })),
        },
    );
}

// ----------------------------------------------------------------------------
/// Take the folder `path` as `request` says, its files always kept beside
/// their documents.
pub(super) fn take(app: &mut App, req: Req, request: FolderRequest, path: PathBuf) {
    let mut settings = WatchSettings::new(request.kind, sys::collapse_env(&path));
    settings.patterns = request.patterns;
    settings.collect = request.collect;
    settings.keep_original = true;
    let watch = app.watches.pick(settings);
    log::info!(
        "Import from the folder {} as {}",
        path.display(),
        watch.id()
    );
    req.ok(json!({ "watch": watch.meta() }));
}

// ----------------------------------------------------------------------------
/// The SHA-256 of each of `files`, by its path; those `known` for the file as
/// it is now aren't read again. One that can't be read has none.
pub(super) fn hash_files(
    files: &[FolderFile],
    mut known: HashMap<PathBuf, (FileStamp, String)>,
    cancel: &Cancel,
) -> HashMap<PathBuf, (FileStamp, String)> {
    let mut hashes = HashMap::new();
    for file in files {
        if cancel.is_cancelled() {
            break;
        }
        let stamp = file.stamp();
        let before = known.remove(&file.path).filter(|(of, _)| *of == stamp);
        let hash = match before {
            Some((_, hash)) => hash,
            None => match std::fs::read(&file.path) {
                Ok(bytes) => sha256_hex(&bytes),
                Err(e) => {
                    log::warn!("Could not read {}: {e}", file.path.display());
                    continue;
                }
            },
        };
        hashes.insert(file.path.clone(), (stamp, hash));
    }
    hashes
}

// ----------------------------------------------------------------------------
/// Those of `files`, of the watch or picked folder `watch`, that are in the
/// vault, by name, each with its document: a watch's by their name, a picked
/// folder's by their content.
pub(super) fn in_vault<'a>(app: &App, watch: Id, files: &'a [FolderFile]) -> HashMap<&'a str, Id> {
    let index = app.vault.index();
    let names = files.iter().map(|file| file.name.as_str());
    if app.watches.is_picked(watch) {
        let hashes = index.scan_hashes();
        let ids = files
            .iter()
            .map(|file| hashes.get(app.scans.hash(file)?).copied());
        names
            .zip(ids)
            .filter_map(|(name, id)| Some((name, id?)))
            .collect()
    } else {
        let origins = index.scan_origins(&watch);
        names
            .filter_map(|name| Some((name, *origins.get(name)?)))
            .collect()
    }
}
