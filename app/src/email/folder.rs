//! The emails saved as files in a folder picked to import from once
//! (import.md#email-folder): searched as Fetch email searches an account, by a
//! filter of our own; `scans::email_folder_import` brings them in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use av_google::gmail::EmailFilter;
use av_store::catalog::Words;
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_vault::envelope::DocumentType;
use av_vault::schema::remote::{MESSAGE_ID, SHA256};
use serde::Deserialize;
use serde_json::json;

use super::MATCH_CAP;
use super::files::{Key, parse_file};
use super::preview::{HeaderInfo, MatchInfo, Matches, PREVIEW};
use crate::app::App;
use crate::protocol::Req;
use crate::search::{holds, terms_of};
use crate::sys;
use crate::texts::{self, Text};
use crate::watches::{self, FolderFile};

/// The files taken from a folder and its subfolders.
const PATTERN: &str = "*.eml";

// ----------------------------------------------------------------------------
/// A picked folder, kept until another vault is opened.
pub(super) struct EmailFolder {
    id: Id,
    path: PathBuf,
    /// Shared with the search running, so that what one read before it was
    /// superseded isn't read again.
    seen: Arc<Mutex<Seen>>,
}

// ----------------------------------------------------------------------------
/// The folder's files as they were read, by their name in it; `None` for one
/// that is no email.
type Seen = HashMap<String, (FileStamp, Option<Arc<SeenEmail>>)>;

// ----------------------------------------------------------------------------
/// What the filter and the list need of an email.
struct SeenEmail {
    key: Key,
    date: DateTime,
    from: String,
    /// To and Cc.
    to: String,
    attachment: bool,
    words: Words,
}

impl SeenEmail {
    // ------------------------------------------------------------------------
    fn read(file: &FolderFile) -> std::io::Result<Option<Self>> {
        let raw = std::fs::read(&file.path)?;
        Ok(parse_file(&raw).map(|(email, key)| {
            let to = format!("{}\n{}", email.to, email.cc);
            Self {
                key,
                date: email.date.unwrap_or(file.taken),
                attachment: email.attachments.iter().any(|a| !a.inline),
                words: Words {
                    title: email.subject.trim().to_string(),
                    labels: format!("{}\n{to}", email.from),
                    body: email.to_markdown(texts::text("email.attachments")),
                },
                from: email.from,
                to,
            }
        }))
    }

    // ------------------------------------------------------------------------
    /// Whether it meets `filter`, of which an account's own conditions (labels,
    /// starred, unread, important, sent) don't count; `terms` are its words.
    fn meets(&self, filter: &EmailFilter, terms: &[String]) -> bool {
        (!filter.attachment || self.attachment)
            && filter.after.is_none_or(|after| self.date >= after)
            && filter.before.is_none_or(|before| self.date < before)
            && names_one(&self.from, &filter.from)
            && names_one(&self.to, &filter.to)
            && holds(&self.words, terms)
    }
}

// ----------------------------------------------------------------------------
/// Whether `header` holds one of `wanted` (addresses, domains or names), in any
/// case; so does any header if none is wanted.
fn names_one(header: &str, wanted: &[String]) -> bool {
    let header = header.to_lowercase();
    let mut wanted = wanted
        .iter()
        .map(|one| one.trim().to_lowercase())
        .filter(|one| !one.is_empty())
        .peekable();
    wanted.peek().is_none() || wanted.any(|one| header.contains(&one))
}

// ----------------------------------------------------------------------------
/// `email_folder {title}`: let the user pick a folder of emails. Answers
/// `{folder: {id, name}}`, `id` for the commands below until another vault is
/// opened; null if the dialog was cancelled.
pub fn email_folder(app: &mut App, req: Req, title: String) {
    app.on_ui(
        move |owner| sys::pick_folder(owner, &title),
        move |app, picked| match picked {
            Some(path) => take(app, req, path),
            None => req.ok(json!({ "folder": null })),
        },
    );
}

// ----------------------------------------------------------------------------
/// Take the picked folder `path`; the one there is if it was picked before.
pub(super) fn take(app: &mut App, req: Req, path: PathBuf) {
    let folders = &mut app.email.folders;
    let known = folders.iter().find(|folder| folder.path == path);
    let id = known.map_or_else(Id::generate, |folder| folder.id);
    let name = watches::folder_name(&path.to_string_lossy());
    if known.is_none() {
        log::info!("Import emails from the folder {} as {id}", path.display());
        folders.push(EmailFolder {
            id,
            path,
            seen: Arc::default(),
        });
    }
    req.ok(json!({ "folder": { "id": id, "name": name } }));
}

// ----------------------------------------------------------------------------
fn folder_of(app: &App, id: Id) -> Result<&EmailFolder> {
    let mut folders = app.email.folders.iter();
    folders.find(|f| f.id == id).ok_or(Error::NotFound)
}

// ----------------------------------------------------------------------------
/// `email_folder_search`'s args.
#[derive(Deserialize)]
pub(crate) struct FolderSearch {
    folder: Id,
    filter: EmailFilter,
}

// ----------------------------------------------------------------------------
/// `email_folder_search {folder, filter}`: the emails in the folder and its
/// subfolders that meet the filter, newest first, as `email_search` answers,
/// but with the headers of all; an `id` is the file's name in the folder. A
/// file that is no email is left out. Files as they were read before aren't
/// read again. Supersedes any preview request still running.
pub fn email_folder_search(app: &mut App, req: Req, request: FolderSearch) {
    let FolderSearch { folder, filter } = request;
    let (path, seen) = match folder_of(app, folder) {
        Ok(folder) => (folder.path.clone(), Arc::clone(&folder.seen)),
        Err(e) => return req.err(e),
    };
    let work = move |cancel: &Cancel| -> Result<_> {
        let emails = read_folder(&path, &seen, cancel)?;
        let terms = terms_of(&filter.words);
        let mut found: Vec<(String, Arc<SeenEmail>)> = emails
            .into_iter()
            .filter(|(_, email)| email.meets(&filter, &terms))
            .collect();
        found.sort_by(|(a, one), (b, two)| two.date.cmp(&one.date).then_with(|| a.cmp(b)));
        let truncated = found.len() > MATCH_CAP;
        found.truncate(MATCH_CAP);
        Ok((found, truncated))
    };
    let op = Id::generate().to_string();
    app.run_superseding(PREVIEW, &op, work, move |app, result| {
        let (found, truncated) = match result {
            Ok(found) => found,
            Err(Error::FileNotFound { path }) => {
                let text = Text::new("watch.no_folder").arg("path", path.display().to_string());
                return req.fail(Error::FileNotFound { path }, text);
            }
            Err(e) => {
                log::warn!("Could not list the emails of the folder {folder}: {e}");
                return req.fail(e, Text::new("watch.list_failed"));
            }
        };
        let known = KnownKeys::of(app);
        let in_vault = |email: &SeenEmail| known.has(&email.key);
        req.ok(Matches {
            matches: found
                .iter()
                .map(|(name, email)| MatchInfo {
                    id: name,
                    in_vault: in_vault(email),
                })
                .collect(),
            truncated,
            headers: found
                .iter()
                .map(|(name, email)| HeaderInfo {
                    id: name.clone(),
                    date: email.date,
                    from: email.from.clone(),
                    subject: email.words.title.clone(),
                    in_vault: in_vault(email),
                })
                .collect(),
        });
    });
}

// ----------------------------------------------------------------------------
/// The emails in the folder `root`, by their files' names; those in `seen` as
/// their file is now aren't read again. A file that can't be read is logged
/// and left out.
fn read_folder(
    root: &Path,
    seen: &Mutex<Seen>,
    cancel: &Cancel,
) -> Result<Vec<(String, Arc<SeenEmail>)>> {
    let files = watches::list_folder(root, &[PATTERN.to_string()], true)?;
    let lock = || seen.lock().unwrap_or_else(PoisonError::into_inner);
    let names: HashSet<&str> = files.iter().map(|file| file.name.as_str()).collect();
    lock().retain(|name, _| names.contains(name.as_str()));
    let mut emails = Vec::new();
    for file in &files {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let stamp = file.stamp();
        let before = lock()
            .get(&file.name)
            .filter(|(of, _)| *of == stamp)
            .map(|(_, email)| email.clone());
        let email = match before {
            Some(email) => email,
            None => match SeenEmail::read(file) {
                Ok(email) => {
                    let email = email.map(Arc::new);
                    lock().insert(file.name.clone(), (stamp, email.clone()));
                    email
                }
                Err(e) => {
                    log::warn!("Could not read {}: {e}", file.path.display());
                    continue;
                }
            },
        };
        match email {
            Some(email) => emails.push((file.name.clone(), email)),
            None => log::debug!("No email: {}", file.path.display()),
        }
    }
    Ok(emails)
}

// ----------------------------------------------------------------------------
/// The keys of the emails in the vault, from anywhere.
struct KnownKeys {
    message_ids: HashSet<String>,
    hashes: HashSet<String>,
}

impl KnownKeys {
    // ------------------------------------------------------------------------
    fn of(app: &App) -> Self {
        let values = |key| {
            let index = app.vault.index();
            index.remote_values(DocumentType::Email, None, key)
        };
        Self {
            message_ids: values(MESSAGE_ID),
            hashes: values(SHA256),
        }
    }

    // ------------------------------------------------------------------------
    fn has(&self, (name, value): &Key) -> bool {
        let known = match *name {
            SHA256 => &self.hashes,
            _ => &self.message_ids,
        };
        known.contains(value)
    }
}

// ----------------------------------------------------------------------------
/// The paths of the emails `files`, named as the last search did, in the
/// picked folder `folder`; `NotFound` if one wasn't among them.
pub(crate) fn folder_paths(app: &App, folder: Id, files: &[String]) -> Result<Vec<PathBuf>> {
    let folder = folder_of(app, folder)?;
    let seen = folder.seen.lock().unwrap_or_else(PoisonError::into_inner);
    if !files.iter().all(|name| seen.contains_key(name)) {
        return Err(Error::NotFound);
    }
    Ok(files.iter().map(|name| folder.path.join(name)).collect())
}
