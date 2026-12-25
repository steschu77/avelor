//! Importing a Google account's contacts (accounts.md#contacts): read
//! once (`contacts_read`), reviewed on the page, written on Import
//! (`contacts_import`) as one step to undo. The page matches Google's
//! contacts with the vault's and picks what is written; nothing goes back
//! to Google. Google's photos are downloaded on Import, for the contacts
//! that take them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use av_google::auth::ScopeAccess;
use av_google::people::{self, Address, ContactGroup, Person, Typed};
use av_utils::cancel::Cancel;
use av_utils::datetime::{Date, DateTime};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Circle, Contact, ContactType, DocumentType, Labeled, Remote};
use av_vault::envelope::{Roles, Source};
use av_vault::schema::layout;
use av_vault::schema::remote::{ETAG, RESOURCE_NAME};
use av_vault::shared::ContactRef;
use av_vault::vault::{Changes, Index, SaveOutcome};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::contacts::join_contact;
use crate::contacts::photos::SIZE;
use crate::google::accounts::ContactsImport;
use crate::google::refuse_account;
use crate::protocol::Req;
use crate::sys;
use crate::texts::Text;

/// How many photos are downloaded at once.
const PHOTOS_AT_ONCE: usize = 4;

// ----------------------------------------------------------------------------
/// What `contacts_read` answers.
#[derive(Serialize)]
struct Read {
    read: DateTime,
    /// The user's labels that hold a contact, by name.
    labels: Vec<String>,
    people: Vec<Found>,
    /// The circles the last import kept (`ContactsImport`).
    circles: BTreeMap<String, Circle>,
    no_label: Option<Circle>,
}

// ----------------------------------------------------------------------------
/// One of Google's contacts in the vault's shape.
#[derive(Debug, PartialEq, Serialize)]
struct Found {
    resource: String,
    etag: String,
    /// Empty for a contact without a name, which the page leaves out.
    title: String,
    contact: Contact,
    /// Google's note.
    text: String,
    /// Its labels' names.
    labels: Vec<String>,
    /// Each phone number's E.164 form, by the number as written, where
    /// Google could read it.
    e164: BTreeMap<String, String>,
    /// Google holds a birthday without a year, which isn't taken.
    birthday_without_year: bool,
    /// The URL of its own photo, not the letter Google draws.
    photo: Option<String>,
    /// The contact an earlier import of this account wrote.
    in_vault: Option<Id>,
}

// ----------------------------------------------------------------------------
/// `contacts_read {account}`: the account's contacts and labels, mapped to
/// the vault's contacts, with the circles the last import kept.
pub fn contacts_read(app: &mut App, req: Req, account: Id) {
    let client = match app.google.connected(account) {
        Ok(client) => client,
        Err(e) => return refuse_account(req, e),
    };
    if client.scope().contacts == ScopeAccess::None {
        let what = "a contacts import without contacts access".to_string();
        return req.fail(
            Error::Unsupported { what },
            Text::new("contacts_import.no_access"),
        );
    }
    log::info!("Reading the contacts of {account}");
    app.run(
        move |cancel| {
            let groups = people::list_groups(&client, cancel)?;
            Ok((groups, people::list_people(&client, cancel)?))
        },
        move |app, result: Result<(Vec<ContactGroup>, Vec<Person>)>| {
            let (groups, list) = match result {
                Ok(read) => read,
                Err(e) => return refuse_read(req, e),
            };
            let names: HashMap<&str, &str> = groups
                .iter()
                .map(|g| (g.resource_name.as_str(), g.name.as_str()))
                .collect();
            let imported = imported(app, account);
            let mut people: Vec<Found> = list.iter().map(|p| found(p, &names)).collect();
            for found in &mut people {
                found.in_vault = imported.get(&found.resource).copied();
            }
            let mut labels: Vec<String> = people.iter().flat_map(|f| f.labels.clone()).collect();
            labels.sort_by_key(|name| name.to_lowercase());
            labels.dedup();
            let kept = app
                .google
                .get(account)
                .ok()
                .and_then(|a| a.file.google.contacts.clone())
                .unwrap_or_default();
            log::info!("{} contacts of {account}", people.len());
            req.ok(Read {
                read: DateTime::now(),
                labels,
                people,
                circles: kept.circles,
                no_label: kept.no_label,
            });
        },
    );
}

// ----------------------------------------------------------------------------
/// A failed read, said as a People API that is off or a sign-in without
/// contacts access where Google says so; anything else as it is.
fn refuse_read(req: Req, error: Error) {
    match refusal(&error) {
        Some(text) => req.fail(error, text),
        None => req.err(error),
    }
}

// ----------------------------------------------------------------------------
/// The text of a read Google refused for a People API that is off, or for
/// a sign-in without contacts access.
fn refusal(error: &Error) -> Option<Text> {
    let Error::Http {
        status: 403,
        reason,
        ..
    } = error
    else {
        return None;
    };
    match reason.as_str() {
        "SERVICE_DISABLED" | "accessNotConfigured" => Some(Text::new("contacts_import.api_off")),
        "ACCESS_TOKEN_SCOPE_INSUFFICIENT" | "insufficientPermissions" => {
            Some(Text::new("contacts_import.no_access"))
        }
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// The contacts an earlier import of `account` wrote, by Google's ids, a
/// merged contact by each of its own. An undone merge leaves the other's
/// link on the kept contact (an undo keeps the source block,
/// `saving.md#undo`); the contact that has a link first wins.
fn imported(app: &App, account: Id) -> HashMap<String, Id> {
    let index = app.vault.index();
    let contacts = index.all().iter().map(|e| e.doc());
    let contacts = contacts.filter(|doc| doc.kind() == DocumentType::Contact);
    let mut found: HashMap<String, (usize, Id)> = HashMap::new();
    for doc in contacts {
        let Some(remote) = doc.remote_from(Some(&account)) else {
            continue;
        };
        for (at, resource) in remote.values(RESOURCE_NAME).enumerate() {
            let held = found.entry(resource.to_string()).or_insert((at, doc.id()));
            if at < held.0 {
                *held = (at, doc.id());
            }
        }
    }
    found.into_iter().map(|(r, (_, id))| (r, id)).collect()
}

// ----------------------------------------------------------------------------
/// `person` as a contact of the vault: the display name, the first
/// nickname, the first organization; a contact with only an organization is
/// one.
fn found(person: &Person, groups: &HashMap<&str, &str>) -> Found {
    let first = |list: &[String]| list.iter().find(|s| !s.is_empty()).cloned();
    let names: Vec<String> = person.names.iter().map(name_of).collect();
    let nicknames: Vec<String> = person.nicknames.iter().map(|n| trimmed(&n.value)).collect();
    let orgs = person.organizations.first();
    let org_name = orgs.map(|o| trimmed(&o.name)).filter(|n| !n.is_empty());
    let role = orgs.map(|o| trimmed(&o.title)).filter(|r| !r.is_empty());

    let (title, contact_type, org, role) = match (first(&names), org_name) {
        (Some(name), org) => (name, ContactType::Person, org, role),
        (None, Some(org)) => (org, ContactType::Org, None, None),
        (None, None) => (String::new(), ContactType::Person, None, role),
    };
    let dated = person.birthdays.iter().filter_map(|b| b.date);
    let birthday = dated
        .clone()
        .filter(|d| d.year > 0)
        .find_map(|d| Date::from_ymd(d.year, d.month, d.day).ok())
        .map(|date| DateTime { date, time: None });
    let contact = Contact {
        contact_type: Some(contact_type),
        called: first(&nicknames),
        org: org.map(ContactRef::Name),
        role,
        email: entries(person.email_addresses.iter().map(typed)),
        phone: entries(person.phone_numbers.iter().map(typed)),
        address: entries(person.addresses.iter().map(address)),
        birthday,
        ..Contact::default()
    };
    let note = person
        .biographies
        .iter()
        .find(|b| b.content_type != "TEXT_HTML");
    let mut labels: Vec<String> = person
        .groups()
        .filter_map(|g| groups.get(g).map(|name| name.to_string()))
        .collect();
    labels.dedup();
    Found {
        resource: person.resource_name.clone(),
        etag: person.etag.clone(),
        title,
        contact,
        text: note.map(|b| b.value.trim().to_string()).unwrap_or_default(),
        labels,
        e164: person
            .phone_numbers
            .iter()
            .filter(|p| !p.canonical_form.is_empty())
            .map(|p| (trimmed(&p.value), p.canonical_form.clone()))
            .collect(),
        birthday_without_year: birthday.is_none() && dated.clone().any(|d| d.year <= 0),
        photo: person.photo().map(str::to_string),
        in_vault: None,
    }
}

// ----------------------------------------------------------------------------
fn trimmed(s: &str) -> String {
    s.trim().to_string()
}

// ----------------------------------------------------------------------------
fn name_of(name: &people::Name) -> String {
    let display = name.display_name.trim();
    if !display.is_empty() {
        return display.to_string();
    }
    let parts = [name.given_name.trim(), name.family_name.trim()];
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

// ----------------------------------------------------------------------------
/// The entries with a value, each once.
fn entries(list: impl Iterator<Item = Labeled>) -> Vec<Labeled> {
    let mut seen = HashSet::new();
    list.filter(|e| !e.value.is_empty() && seen.insert(e.value.to_lowercase()))
        .collect()
}

// ----------------------------------------------------------------------------
/// An email or a phone number with its label: `home`, `work` and `mobile`
/// as they are, none for `other`, Google's own words for any other type.
fn typed(entry: &Typed) -> Labeled {
    labeled(trimmed(&entry.value), &entry.kind, &entry.formatted_type)
}

// ----------------------------------------------------------------------------
/// An address on one line: Google's formatted text, else its parts.
fn address(entry: &Address) -> Labeled {
    let formatted = entry.formatted_value.trim();
    let parts: Vec<String> = if formatted.is_empty() {
        let town = format!("{} {}", entry.postal_code.trim(), entry.city.trim());
        let parts = [
            entry.street_address.trim(),
            entry.extended_address.trim(),
            town.trim(),
            entry.region.trim(),
            entry.country.trim(),
        ];
        parts.iter().map(|part| part.to_string()).collect()
    } else {
        formatted.lines().map(trimmed).collect()
    };
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    labeled(parts.join(", "), &entry.kind, &entry.formatted_type)
}

// ----------------------------------------------------------------------------
fn labeled(value: String, kind: &str, formatted: &str) -> Labeled {
    let label = match kind {
        "home" | "work" | "mobile" => Some(kind.to_string()),
        "" | "other" => None,
        _ if formatted.trim().is_empty() => Some(kind.to_string()),
        _ => Some(formatted.trim().to_string()),
    };
    Labeled {
        value,
        label,
        extra: Default::default(),
    }
}

// ----------------------------------------------------------------------------
/// `contacts_import`: what the page picked of an account's contacts.
#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    account: Id,
    /// The circle each label puts its contacts in, kept for the next time.
    #[serde(default)]
    circles: BTreeMap<String, Circle>,
    #[serde(default)]
    no_label: Option<Circle>,
    #[serde(default)]
    create: Vec<NewContact>,
    #[serde(default)]
    merge: Vec<Merge>,
}

// ----------------------------------------------------------------------------
/// A new contact from Google.
#[derive(Debug, Deserialize)]
struct NewContact {
    resource: String,
    #[serde(default)]
    etag: Option<String>,
    title: String,
    contact: Contact,
    /// Google's note, the contact's text.
    #[serde(default)]
    text: String,
    /// Google's photo, the URL `contacts_read` gave.
    #[serde(default)]
    photo: Option<String>,
}

// ----------------------------------------------------------------------------
/// A contact of the vault taking what Google adds.
#[derive(Debug, Deserialize)]
struct Merge {
    id: Id,
    resource: String,
    #[serde(default)]
    etag: Option<String>,
    /// Google's name, where it was picked over the vault's.
    #[serde(default)]
    title: Option<String>,
    /// The entries added and the fields set; its type and circle are
    /// ignored.
    #[serde(default)]
    add: Contact,
    /// Google's note, taken only by a contact without a text.
    #[serde(default)]
    text: String,
    /// Google's photo, taken only by a contact without one.
    #[serde(default)]
    photo: Option<String>,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Serialize)]
struct Imported {
    created: usize,
    merged: usize,
    /// The photos taken, by new contacts and merged ones, for the log.
    #[serde(skip)]
    photos: usize,
    /// The contacts that couldn't be written, by Google's id.
    failed: Vec<String>,
}

// ----------------------------------------------------------------------------
/// `contacts_import {account, circles, no_label, create, merge}`: the new
/// contacts made and the merges written, with Google's photos, as one step
/// to undo; the circles kept in the account's file. A contact an earlier
/// import wrote isn't made twice. The photos are downloaded first, on
/// workers.
pub fn contacts_import(app: &mut App, req: Req, request: ImportRequest) {
    if let Err(e) = app.google.get(request.account) {
        return req.err(e);
    }
    let creates = request.create.iter().map(|new| &new.photo);
    let merges = request.merge.iter().map(|merge| &merge.photo);
    let urls: Vec<String> = creates.chain(merges).flatten().cloned().collect();
    if urls.is_empty() {
        return write_import(app, req, request, HashMap::new());
    }
    log::info!("Downloading {} photos of contacts", urls.len());
    app.run(
        move |cancel| photos(&urls, cancel),
        move |app, photos| write_import(app, req, request, photos),
    );
}

// ----------------------------------------------------------------------------
/// Google's photos at `urls`, each made a photo of the vault
/// (`contacts::photos`), by URL; one that fails is left out, in the log.
fn photos(urls: &[String], cancel: &Cancel) -> HashMap<String, Vec<u8>> {
    let chunk = urls.len().div_ceil(PHOTOS_AT_ONCE).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> = urls
            .chunks(chunk)
            .map(|urls| {
                scope.spawn(move || {
                    let _thread = sys::ImageThread::new();
                    let mut photos = Vec::new();
                    for url in urls.iter().take_while(|_| !cancel.is_cancelled()) {
                        let photo = people::photo(url, SIZE, cancel)
                            .and_then(|bytes| sys::preview_bytes(&bytes, SIZE, SIZE));
                        match photo {
                            Ok(jpeg) => photos.push((url.clone(), jpeg)),
                            Err(e) => log::info!("A contact's photo not taken: {e}"),
                        }
                    }
                    photos
                })
            })
            .collect();
        let done = workers.into_iter().map(|w| w.join().unwrap_or_default());
        done.flatten().collect()
    })
}

// ----------------------------------------------------------------------------
/// `contacts_import`'s step, with the `photos` downloaded, by URL.
fn write_import(
    app: &mut App,
    req: Req,
    request: ImportRequest,
    mut photos: HashMap<String, Vec<u8>>,
) {
    let ImportRequest {
        account,
        circles,
        no_label,
        create,
        merge,
    } = request;
    let known = imported(app, account);
    let n = create.len() + merge.len();
    let step = Text::new("undo.contacts_import").arg("n", n);
    let written = app.step(&req, step, |index, changes| {
        let mut done = Imported::default();
        let folder = Path::new(layout::CONTACTS);
        for new in create {
            let resource = new.resource.clone();
            if known.contains_key(&resource) {
                log::info!("Contact {resource}: in the vault already, not made again");
                continue;
            }
            let photo = new.photo.as_ref().and_then(|url| photos.remove(url));
            match new_contact(account, new) {
                Some(doc) => match index.create(doc, folder, changes) {
                    Ok(id) => {
                        done.created += 1;
                        done.photos += take_photo(index, changes, &id, photo);
                    }
                    Err(e) => {
                        log::warn!("Contact {resource}: not made ({e})");
                        done.failed.push(resource);
                    }
                },
                None => done.failed.push(resource),
            }
        }
        for merge in merge {
            let resource = merge.resource.clone();
            let id = merge.id;
            if index.get(&id).map(Document::kind) != Some(DocumentType::Contact) {
                log::warn!("Contact {resource}: {id} is no contact");
                done.failed.push(resource);
                continue;
            }
            let photo = merge.photo.as_ref().and_then(|url| photos.remove(url));
            let photo = photo.filter(|_| index.photo_path(&id).is_none());
            match index.edit(&id, changes, |doc| merge_into(doc, account, merge)) {
                Ok(SaveOutcome::Conflict(_)) => {
                    log::info!("Contact {resource}: changed outside, not merged");
                    done.failed.push(resource);
                }
                Ok(outcome) => {
                    let photo = take_photo(index, changes, &id, photo);
                    if outcome == SaveOutcome::Saved || photo > 0 {
                        done.merged += 1;
                    }
                    done.photos += photo;
                }
                Err(e) => {
                    log::warn!("Contact {resource}: not merged ({e})");
                    done.failed.push(resource);
                }
            }
        }
        Ok(done)
    });
    let done = match written {
        Ok(done) => done,
        Err(e) => return req.err(e),
    };
    keep_circles(app, account, circles, no_label);
    log::info!(
        "Contacts of {account}: {} made, {} merged, {} photos, {} failed",
        done.created,
        done.merged,
        done.photos,
        done.failed.len()
    );
    req.ok(done);
}

// ----------------------------------------------------------------------------
/// Write `photo`, if there is one, as the contact `id`'s: how many photos
/// were taken. One that can't be written is left out, in the log.
fn take_photo(index: &mut Index, changes: &mut Changes, id: &Id, photo: Option<Vec<u8>>) -> usize {
    let Some(jpeg) = photo else {
        return 0;
    };
    match index.set_photo(id, Some(jpeg), changes) {
        Ok(SaveOutcome::Saved) => 1,
        Ok(_) => 0,
        Err(e) => {
            log::warn!("Contact {id}: its photo not written ({e})");
            0
        }
    }
}

// ----------------------------------------------------------------------------
/// The entity of a new contact, or none without a name.
fn new_contact(account: Id, new: NewContact) -> Option<Document> {
    let NewContact {
        resource,
        etag,
        title,
        mut contact,
        text,
        ..
    } = new;
    let title = title.trim().to_string();
    if title.is_empty() || resource.is_empty() {
        return None;
    }
    contact.contact_type.get_or_insert(ContactType::Person);
    contact.photo = None;
    if contact.circle == Some(Circle::Known) {
        contact.circle = None;
    }
    let mut remote = Remote {
        account: Some(account),
        ..Remote::default()
    };
    set_ids(&mut remote, &resource, etag.as_deref());
    let roles = Roles {
        contact: Some(contact),
        ..Roles::default()
    };
    let source = Source::Remote(remote);
    let mut doc = Document::create(roles, source, title, Vec::new(), FileFormat::Markdown);
    if !text.trim().is_empty() {
        doc.set_content(text);
    }
    Some(doc)
}

// ----------------------------------------------------------------------------
/// Write `merge` into the contact `doc`: its entries added where the vault
/// lacks them, its fields set, its note into an empty text. A contact made
/// in the app becomes the account's (`remote`), as an event does when first
/// pushed to Google, by whom it was staying; one from elsewhere keeps its
/// source.
fn merge_into(doc: &mut Document, account: Id, merge: Merge) {
    let Merge {
        resource,
        etag,
        title,
        add,
        text,
        ..
    } = merge;
    let mut contact = doc.roles().contact.clone().unwrap_or_default();
    join_contact(&mut contact, add);
    doc.set_contact(Some(contact));
    if let Some(title) = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
    {
        doc.set_title(title);
    }
    if doc.content().trim().is_empty() && !text.trim().is_empty() {
        doc.set_content(text);
    }
    let remote = match doc.source() {
        None | Some(Source::Created(_)) => Remote {
            account: Some(account),
            by: doc.source().and_then(Source::by).cloned(),
            ..Remote::default()
        },
        Some(Source::Remote(remote)) if remote.account == Some(account) => remote.clone(),
        Some(_) => return,
    };
    let mut remote = remote;
    set_ids(&mut remote, &resource, etag.as_deref());
    doc.set_source(Some(Source::Remote(remote)));
}

// ----------------------------------------------------------------------------
/// Set `etag` as the version of the link `resource`, added if the contact
/// lacks it; a contact merged with another holds several
/// (vault.md#remote).
fn set_ids(remote: &mut Remote, resource: &str, etag: Option<&str>) {
    let etag = etag.filter(|e| !e.is_empty());
    remote.set_in_group(RESOURCE_NAME, resource, ETAG, etag);
}

// ----------------------------------------------------------------------------
/// Keep the circles of an import in the account's file; a failed save is
/// logged, the contacts are written.
fn keep_circles(
    app: &mut App,
    account: Id,
    circles: BTreeMap<String, Circle>,
    no_label: Option<Circle>,
) {
    let updated = app.google.update(account, |account| {
        let kept = account
            .file
            .google
            .contacts
            .get_or_insert_with(ContactsImport::default);
        let changed = kept.circles != circles || kept.no_label != no_label;
        kept.circles = circles;
        kept.no_label = no_label;
        changed
    });
    if let Err(e) = updated {
        log::warn!("Keeping the contacts' circles of {account} failed: {e}");
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests;
