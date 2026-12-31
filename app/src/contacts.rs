//! Two contacts made one (`contacts_merge`). The other goes to the trash
//! and its id becomes an alias of the kept contact (`contact.merged`,
//! vault.md#contact), which the index's lookup follows, until
//! `contacts_tidy` names the kept contact wherever the alias was. Their
//! photos are `photos`'.

use std::collections::{HashMap, HashSet};

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::{Contact, DocumentType, IdDocument, Labeled, Remote, Source};
use av_vault::schema::remote::{ETAG, RESOURCE_NAME};
use av_vault::vault::{Changes, Entry, Index, SaveOutcome};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::edits::{Conflict, answer, named};
use crate::me;
use crate::protocol::Req;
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
    // ------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
/// What `contacts_tidy` did, or would do: the entries that name the kept
/// contacts now, the aliases dropped, and those kept, still named by an
/// entry it can't write; or the entry that changed outside the app, where
/// it stopped.
#[derive(Default, Serialize)]
pub struct Tidied {
    rewritten: usize,
    dropped: usize,
    kept: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<Conflict>,
}

// ----------------------------------------------------------------------------
/// `contacts_tidy`; with `dry`, what it would do, the vault left as it is.
#[derive(Debug, Deserialize)]
pub struct TidyRequest {
    #[serde(default)]
    dry: bool,
}

// ----------------------------------------------------------------------------
/// `contacts_tidy`: every entry names the kept contact where it named one
/// merged into it, and each alias no entry names any more leaves its
/// contact's `merged`, as one step; `me` follows, outside it. An alias an
/// unwritable entry names stays, as do those of a kept contact that can't
/// be written. An alias that is an entity's id again (restored from the
/// trash) is only dropped: what names it names that entity.
pub fn contacts_tidy(app: &mut App, req: Req, request: TidyRequest) {
    let plan = Plan::of(app.vault.index());
    if request.dry {
        req.ok(plan.tidied());
        return;
    }
    let step = Text::new("undo.contacts_tidy");
    match app.step(&req, step, |index, changes| tidy(index, changes, &plan)) {
        Ok((mut tidied, changed)) => {
            tidied.conflict = changed.map(|id| Conflict::of(app, id));
            me::follow(app, &plan.aliases);
            req.ok(tidied);
        }
        Err(err) => answer(app, req, Err(err), None),
    }
}

// ----------------------------------------------------------------------------
/// What `contacts_tidy` finds: the aliases to rename, those that are an
/// entity's id again, the writable entries that name an alias and which,
/// and the aliases that stay.
struct Plan {
    aliases: HashMap<Id, Id>,
    own: HashMap<Id, Id>,
    naming: Vec<(Id, HashSet<Id>)>,
    kept: HashSet<Id>,
}

impl Plan {
    // ------------------------------------------------------------------------
    fn of(index: &Index) -> Plan {
        let (own, aliases): (HashMap<Id, Id>, HashMap<Id, Id>) = index
            .aliases()
            .iter()
            .map(|(alias, keep)| (*alias, *keep))
            .partition(|(alias, _)| index.exact(alias).is_some());
        let mut kept = HashSet::new();
        let mut naming = Vec::new();
        for entry in index.all() {
            let named = entry.doc().named_aliases(&aliases);
            if named.is_empty() {
            } else if entry.is_writable() {
                naming.push((entry.doc().id(), named));
            } else {
                kept.extend(named);
            }
        }
        for (alias, keep) in aliases.iter().chain(&own) {
            if !index.exact(keep).is_some_and(Entry::is_writable) {
                kept.insert(*alias);
            }
        }
        Plan {
            aliases,
            own,
            naming,
            kept,
        }
    }

    // ------------------------------------------------------------------------
    /// The answer of a dry run.
    fn tidied(&self) -> Tidied {
        Tidied {
            rewritten: self.naming.len(),
            dropped: self.aliases.len() + self.own.len() - self.kept.len(),
            kept: self.kept.len(),
            conflict: None,
        }
    }

    // ------------------------------------------------------------------------
    /// The writable contacts the aliases name.
    fn keeping(&self, index: &Index) -> HashSet<Id> {
        let keeps = self.aliases.values().chain(self.own.values());
        keeps
            .filter(|keep| index.exact(keep).is_some_and(Entry::is_writable))
            .copied()
            .collect()
    }

    // ------------------------------------------------------------------------
    /// The aliases of `keep` to drop, as none of `kept`.
    fn gone(&self, keep: Id, kept: &HashSet<Id>) -> Vec<Id> {
        let aliases = self.aliases.iter().chain(&self.own);
        aliases
            .filter(|&(alias, k)| *k == keep && !kept.contains(alias))
            .map(|(alias, _)| *alias)
            .collect()
    }
}

// ----------------------------------------------------------------------------
/// The step of `contacts_tidy`. Each entry is written once, a kept contact's
/// references and its `merged` together, as an undo checks every file of a
/// step against the state the step left it in. Those that only name an
/// alias go first: one that stays as it was keeps what it names, and a
/// conflict among them drops none.
fn tidy(index: &mut Index, changes: &mut Changes, plan: &Plan) -> Result<(Tidied, Option<Id>)> {
    let keeping = plan.keeping(index);
    let mut kept = plan.kept.clone();
    let mut tidied = Tidied::default();
    for (id, named) in plan.naming.iter().filter(|(id, _)| !keeping.contains(id)) {
        match index.edit(id, changes, |doc| {
            doc.rename_refs(&plan.aliases);
        })? {
            SaveOutcome::Saved => tidied.rewritten += 1,
            SaveOutcome::Unchanged => kept.extend(named),
            SaveOutcome::Conflict(changed) => return Ok((tidied, Some(changed))),
        }
    }
    for keep in keeping {
        let gone = plan.gone(keep, &kept);
        let mut renamed = false;
        let outcome = index.edit(&keep, changes, |doc| {
            renamed = !doc.rename_refs(&plan.aliases).is_empty();
            drop_aliases(doc, &gone);
        })?;
        match outcome {
            SaveOutcome::Saved => {
                tidied.rewritten += usize::from(renamed);
                tidied.dropped += gone.len();
            }
            SaveOutcome::Unchanged => {}
            SaveOutcome::Conflict(changed) => return Ok((tidied, Some(changed))),
        }
    }
    tidied.kept = kept.len();
    Ok((tidied, None))
}

// ----------------------------------------------------------------------------
/// `doc`'s contact without the aliases `gone`.
fn drop_aliases(doc: &mut Document, gone: &[Id]) {
    if let Some(mut contact) = doc.roles().contact.clone() {
        contact.merged.retain(|alias| !gone.contains(alias));
        doc.set_contact(Some(contact));
    }
}

#[cfg(test)]
mod tests;
