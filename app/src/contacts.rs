//! Two contacts made one (`contacts_merge`). The other goes to the trash
//! and its id becomes an alias of the kept contact (`contact.merged`,
//! vault.md#contact), which the index's lookup follows. Their photos are
//! `photos`'.

use serde::Deserialize;

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::{Contact, DocumentType, IdDocument, Labeled, Remote, Source};
use av_vault::schema::remote::{ETAG, RESOURCE_NAME};
use av_vault::vault::{Changes, Index, SaveOutcome};

use crate::app::App;
use crate::protocol::Req;
use crate::structure::{answer, named};
use crate::texts::Text;

pub mod photos;

// ----------------------------------------------------------------------------
/// `contacts_merge`: `other` merged into `keep`, as the page's review chose.
#[derive(Debug, Deserialize)]
pub struct MergeRequest {
    keep: Id,
    other: Id,
    /// The other's name, where it was picked.
    #[serde(default)]
    title: Option<String>,
    /// The other's entries that join and its fields that are taken; its
    /// type is ignored.
    #[serde(default)]
    take: Contact,
    /// Whether the kept contact takes the other's photo.
    #[serde(default)]
    photo: bool,
}

// ----------------------------------------------------------------------------
/// What the other contact brings along whatever the review chose.
struct Other {
    id: Id,
    merged: Vec<Id>,
    projects: Vec<Id>,
    labels: Vec<String>,
    id_documents: Vec<IdDocument>,
    text: String,
    source: Option<Source>,
}

impl Other {
    fn of(doc: &Document) -> Self {
        let roles = doc.roles();
        Other {
            id: doc.id(),
            merged: roles
                .contact
                .as_ref()
                .map(|c| c.merged.clone())
                .unwrap_or_default(),
            projects: doc.projects().to_vec(),
            labels: doc.labels().to_vec(),
            id_documents: roles.id_documents.clone().unwrap_or_default(),
            text: doc.content().to_string(),
            source: doc.source().cloned(),
        }
    }
}

// ----------------------------------------------------------------------------
/// Merge `other` into `keep` as one step: `keep` takes what it is sent and
/// what `other` brings along ([`Other`]), and its photo if `photo` says
/// so, then `other` goes to the trash. A conflict on `keep` writes nothing.
pub fn contacts_merge(app: &mut App, req: Req, request: MergeRequest) {
    let MergeRequest {
        keep,
        other,
        title,
        take,
        photo,
    } = request;
    let result = match check(app.vault.index(), &keep, &other) {
        Ok(()) => {
            let step = Text::new("undo.contacts_merge")
                .arg("other", named(app, &other, ""))
                .arg("title", named(app, &keep, ""));
            app.step(&req, step, |index, changes| {
                merge(index, changes, keep, other, title, take, photo)
            })
        }
        Err(e) => Err(e),
    };
    answer(app, req, result, Some(keep));
}

// ----------------------------------------------------------------------------
/// Both are contacts of their own, two of them, and `other` can go to the
/// trash: checked before `keep` is written.
fn check(index: &Index, keep: &Id, other: &Id) -> Result<()> {
    if keep == other {
        return Err(Error::InvalidArgument {
            arg: "other".into(),
        });
    }
    for id in [keep, other] {
        match index.entry(id) {
            Some(entry) if entry.doc().id() != *id => return Err(Error::NotFound),
            Some(entry) if entry.doc().kind() != DocumentType::Contact => {
                return Err(Error::WrongKind);
            }
            Some(_) => {}
            None => return Err(Error::NotFound),
        }
    }
    match index.entry(other) {
        Some(entry) if !entry.is_writable() => Err(Error::NotWritable {
            path: entry.local().to_path_buf(),
        }),
        _ => Ok(()),
    }
}

// ----------------------------------------------------------------------------
fn merge(
    index: &mut Index,
    changes: &mut Changes,
    keep: Id,
    other: Id,
    title: Option<String>,
    take: Contact,
    photo: bool,
) -> Result<SaveOutcome> {
    let gone = Other::of(index.get(&other).ok_or(Error::NotFound)?);
    let jpeg = match index.photo_path(&other).filter(|_| photo) {
        Some(path) => Some(std::fs::read(path)?),
        None => None,
    };
    match index.edit(&keep, changes, |doc| join(doc, gone, title, take))? {
        SaveOutcome::Conflict(id) => Ok(SaveOutcome::Conflict(id)),
        SaveOutcome::Saved | SaveOutcome::Unchanged => {
            if let Some(jpeg) = jpeg
                && let SaveOutcome::Conflict(id) = index.set_photo(&keep, Some(jpeg), changes)?
            {
                return Ok(SaveOutcome::Conflict(id));
            }
            index.delete(&other, changes)
        }
    }
}

// ----------------------------------------------------------------------------
/// `doc` takes `take` and what `other` brings along: its projects, labels
/// and ID documents, its text below, its id and its aliases, its Google
/// links.
fn join(doc: &mut Document, other: Other, title: Option<String>, take: Contact) {
    let mut contact = doc.roles().contact.clone().unwrap_or_default();
    contact.circle = take.circle.or(contact.circle);
    join_contact(&mut contact, take);
    for id in std::iter::once(other.id).chain(other.merged) {
        if !contact.merged.contains(&id) {
            contact.merged.push(id);
        }
    }
    doc.set_contact(Some(contact));
    if let Some(title) = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
    {
        doc.set_title(title);
    }
    for project in other.projects {
        doc.join_project(project);
    }
    let mut labels = doc.labels().to_vec();
    for label in other.labels {
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    doc.set_labels(labels);
    let mut documents = doc.roles().id_documents.clone().unwrap_or_default();
    for document in other.id_documents {
        if !documents.contains(&document) {
            documents.push(document);
        }
    }
    if !documents.is_empty() {
        doc.set_id_documents(Some(documents));
    }
    let text = other.text.trim();
    if !text.is_empty() {
        let mine = doc.content().trim_end();
        let joined = match mine.is_empty() {
            true => format!("{text}\n"),
            false => format!("{mine}\n\n{text}\n"),
        };
        doc.set_content(joined);
    }
    join_links(doc, other.source);
}

// ----------------------------------------------------------------------------
/// `doc` takes the other's Google links of its own account (a
/// `resource-name` with its `etag` each), so an import finds it by either;
/// a contact made in the app becomes the other's account's, `by` staying,
/// as the import's merge makes it. A link of another account is dropped.
fn join_links(doc: &mut Document, other: Option<Source>) {
    let Some(Source::Remote(theirs)) = other else {
        return;
    };
    let links = theirs.groups(RESOURCE_NAME, ETAG);
    if links.is_empty() {
        return;
    }
    let mut remote = match doc.source() {
        None | Some(Source::Created(_)) => Remote {
            account: theirs.account,
            by: doc.source().and_then(Source::by).cloned(),
            ..Remote::default()
        },
        Some(Source::Remote(mine)) if mine.account == theirs.account => mine.clone(),
        Some(_) => return,
    };
    for (resource, etag) in links {
        remote.set_in_group(RESOURCE_NAME, resource, ETAG, etag);
    }
    doc.set_source(Some(Source::Remote(remote)));
}

// ----------------------------------------------------------------------------
/// `contact` takes `add`'s entries it lacks and the fields `add` sets; the
/// type and the circle are the caller's, and the photo is a file's
/// (`photos`).
pub fn join_contact(contact: &mut Contact, add: Contact) {
    join_entries(&mut contact.email, add.email);
    join_entries(&mut contact.phone, add.phone);
    join_entries(&mut contact.address, add.address);
    contact.called = add.called.or(contact.called.take());
    contact.org = add.org.or(contact.org.take());
    contact.role = add.role.or(contact.role.take());
    contact.birthday = add.birthday.or(contact.birthday.take());
    contact.iban = add.iban.or(contact.iban.take());
}

// ----------------------------------------------------------------------------
/// Add the entries `list` lacks, by their text in any case.
fn join_entries(list: &mut Vec<Labeled>, added: Vec<Labeled>) {
    for entry in added {
        let value = entry.value.trim().to_lowercase();
        if !value.is_empty() && !list.iter().any(|e| e.value.trim().to_lowercase() == value) {
            list.push(entry);
        }
    }
}

#[cfg(test)]
mod tests;
