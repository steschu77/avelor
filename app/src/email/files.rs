//! An email saved as a file (`.eml`), written into the vault as a fetched one
//! is, but without an account (import.md#files).

use av_utils::datetime::DateTime;
use av_utils::error::Result;
use av_utils::id::Id;
use av_utils::sha256::sha256_hex;
use av_vault::email;
use av_vault::envelope::{DocumentType, Remote};
use av_vault::schema::remote::{MESSAGE_ID, SHA256};

use super::apply::{Saved, create_email, save_attachments};
use super::entities::{AttachedTo, Downloaded, Keep, email_entity};
use crate::app::App;

// ----------------------------------------------------------------------------
/// An email file, parsed, ready to be written.
pub(crate) struct EmailFile {
    email: Downloaded,
    key: Key,
}

// ----------------------------------------------------------------------------
/// What an email file is known by in the vault: a property of its `remote:`
/// block and its value, the Message-ID, else the file's SHA-256.
pub(super) type Key = (&'static str, String);

// ----------------------------------------------------------------------------
/// The email in the file `raw`, with its key; `None` if none of the headers
/// every email has is there.
pub(super) fn parse_file(raw: &[u8]) -> Option<(email::ParsedEmail, Key)> {
    let email = email::parse(raw);
    let named = [&email.from, &email.subject, &email.message_id];
    if email.date.is_none() && named.iter().all(|header| header.is_empty()) {
        return None;
    }
    let key = if email.message_id.is_empty() {
        (SHA256, sha256_hex(raw))
    } else {
        (MESSAGE_ID, email.message_id.clone())
    };
    Some((email, key))
}

impl EmailFile {
    // ------------------------------------------------------------------------
    /// The email in the file `raw`, dated by itself, else as its file
    /// (`taken`), with the attachments `keep` wants; `None` if it is none
    /// (`parse_file`).
    pub(crate) fn parse(raw: &[u8], taken: DateTime, keep: &Keep) -> Option<Self> {
        let (email, key) = parse_file(raw)?;
        let date = email.date.unwrap_or(taken);
        Some(Self {
            email: Downloaded::of(email, date, keep),
            key,
        })
    }
}

// ----------------------------------------------------------------------------
/// Write `file` as a new email in `topics`, with its attachments, linked to
/// it: its id, and what became of them. Of an email in the vault already, from
/// an account too, only the id.
pub(crate) fn write_email(
    app: &mut App,
    topics: &[Id],
    file: EmailFile,
) -> Result<(Id, Option<Saved>)> {
    let EmailFile { mut email, key } = file;
    let (name, value) = (key.0, key.1.as_str());
    let index = app.vault.index();
    if let Some(id) = index.find_remote(DocumentType::Email, None, name, value) {
        return Ok((id, None));
    }
    let mut remote = Remote::default();
    remote.set(name, value);
    let parts = std::mem::take(&mut email.attachments);
    let date = email.date;
    let doc = email_entity(remote.clone(), topics.to_vec(), email);
    let id = create_email(app, doc)?;
    let to = AttachedTo {
        email: id,
        remote: &remote,
        date,
    };
    Ok((id, Some(save_attachments(app, &to, parts))))
}
