//! An email and its attachments as entities: the pure mapping of a downloaded
//! message.

use av_utils::datetime::DateTime;
use av_utils::glob::glob_match;
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::email;
use av_vault::envelope::{Email, Remote, Roles, Source};
use av_vault::schema::remote::{GMAIL_ID, MESSAGE_ID};
use av_vault::shared::OneOrMany;

use crate::feature_settings::AttachmentSettings;
use crate::texts;

// ----------------------------------------------------------------------------
/// A downloaded email, parsed and converted, ready to be written.
pub(super) struct Downloaded {
    pub(super) message_id: String,
    pub(super) subject: String,
    pub(super) from: String,
    pub(super) to: Vec<String>,
    pub(super) cc: Vec<String>,
    pub(super) date: DateTime,
    pub(super) body: String,
    /// The attached files to save (`Keep`).
    pub(super) attachments: Vec<email::Attachment>,
}

impl Downloaded {
    // ------------------------------------------------------------------------
    /// The email `raw` (RFC 822) as it is written: its headers, its body as
    /// markdown, dated `date`; with the attachments `keep` wants.
    pub(super) fn parse(raw: &[u8], date: DateTime, keep: &Keep) -> Self {
        Self::of(email::parse(raw), date, keep)
    }

    // ------------------------------------------------------------------------
    /// `parse`, of an email parsed already.
    pub(super) fn of(email: email::ParsedEmail, date: DateTime, keep: &Keep) -> Self {
        let body = email.to_markdown(texts::text("email.attachments"));
        let attachments = email
            .attachments
            .into_iter()
            .filter(|part| keep.wants(part))
            .collect();
        Self {
            body,
            to: email::split_addresses(&email.to),
            cc: email::split_addresses(&email.cc),
            message_id: email.message_id,
            subject: email.subject,
            from: email.from,
            date,
            attachments,
        }
    }
}

// ----------------------------------------------------------------------------
/// Which of an email's files are saved; of those its sender attached, never an
/// image the HTML shows.
#[derive(Clone)]
pub(crate) enum Keep {
    Nothing,
    All,
    /// Those matching one of the patterns, within the size.
    Matching(AttachmentSettings),
}

impl Keep {
    // ------------------------------------------------------------------------
    fn wants(&self, part: &email::Attachment) -> bool {
        let wanted = match self {
            Keep::Nothing => false,
            Keep::All => true,
            Keep::Matching(settings) => {
                let max = u64::from(settings.max_size) * 1024 * 1024;
                part.bytes.len() as u64 <= max
                    && settings
                        .patterns
                        .iter()
                        .any(|p| glob_match(p, &part.filename))
            }
        };
        wanted && !part.inline
    }
}

// ----------------------------------------------------------------------------
/// The email an attachment came with, as its document names it.
pub(super) struct AttachedTo<'a> {
    /// The email's entity.
    pub(super) email: Id,
    /// Its source.
    pub(super) remote: &'a Remote,
    pub(super) date: DateTime,
}

// ----------------------------------------------------------------------------
/// A new document for an attached file (email.md#attachments): dated as its
/// email, attached to it, its source the email's. Its original, which names it,
/// is set when it is written (`Index::create_with_original`).
pub(super) fn attachment_entity(to: &AttachedTo) -> Document {
    let roles = Roles {
        document: Some(Default::default()),
        ..Default::default()
    };
    let source = Source::Remote(to.remote.clone());
    let mut doc = Document::create(
        roles,
        source,
        String::new(),
        Vec::new(),
        FileFormat::Markdown,
    );
    doc.set_date(to.date);
    doc.set_attached_to(to.email);
    doc
}

// ----------------------------------------------------------------------------
/// The `remote:` block of a fetched email's entities (vault.md#remote): its
/// account, Message-ID (if it has one) and Gmail id.
pub(super) fn email_remote(account: Id, gmail_id: &str, message_id: &str) -> Remote {
    let mut remote = Remote {
        account: Some(account),
        ..Remote::default()
    };
    if !message_id.is_empty() {
        remote.set(MESSAGE_ID, message_id);
    }
    remote.set(GMAIL_ID, gmail_id);
    remote
}

// ----------------------------------------------------------------------------
/// A new email entity for `email`, its source `remote`, in `topics`.
pub(super) fn email_entity(remote: Remote, topics: Vec<Id>, email: Downloaded) -> Document {
    let addresses = |list: Vec<String>| {
        if list.is_empty() {
            OneOrMany::None
        } else {
            OneOrMany::Many(list)
        }
    };
    let roles = Roles {
        email: Some(Email {
            subject: Some(email.subject.trim().to_string()).filter(|s| !s.is_empty()),
            from: Some(email.from).filter(|f| !f.is_empty()),
            to: addresses(email.to),
            cc: addresses(email.cc),
            ..Email::default()
        }),
        ..Default::default()
    };

    let mut doc = Document::create(
        roles,
        Source::Remote(remote),
        String::new(),
        topics,
        FileFormat::Markdown,
    );
    doc.set_date(email.date);
    doc.set_content(email.body);
    doc
}
