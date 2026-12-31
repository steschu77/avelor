//! What relates to an item (assistant.md#context), by exact signals only:
//! what it links to and what links to it, its thread's other messages, its
//! topics' other items, and what came from the same sender.

use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::shared::ContactRef;
use av_vault::vault::{Entry, Index};

use crate::app::App;
use crate::me;

/// The related items at most.
const MOST: usize = 12;
/// A thread's other messages at most.
const THREAD: usize = 4;
/// Each topic's other items at most.
const TOPIC: usize = 3;
/// The items from the same sender at most.
const SENDER: usize = 4;

// ----------------------------------------------------------------------------
/// Why an item is related.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Linked,
    Thread,
    Topic,
    Sender,
}

impl Why {
    // ------------------------------------------------------------------------
    /// As a row names it.
    pub fn text(self) -> &'static str {
        match self {
            Why::Linked => "linked",
            Why::Thread => "same thread",
            Why::Topic => "same project",
            Why::Sender => "same sender",
        }
    }
}

// ----------------------------------------------------------------------------
/// The user as a sender: their addresses, their contact and those merged
/// into it. What they sent relates nothing.
#[derive(Default)]
pub struct Own {
    addresses: Vec<String>,
    me: Vec<ContactRef>,
}

impl Own {
    // ------------------------------------------------------------------------
    /// The Google accounts' addresses, and the user's contact with its own.
    pub fn of(app: &App) -> Self {
        let mut addresses: Vec<String> = app
            .google
            .iter()
            .filter_map(|account| account.email())
            .map(str::to_lowercase)
            .collect();
        let mut me: Vec<ContactRef> = me::by(app).into_iter().collect();
        if let Some(ContactRef::Id(id)) = me.first()
            && let Some(entry) = app.vault.index().entry(id)
            && let Some(contact) = &entry.doc().roles().contact
        {
            addresses.extend(contact.email.iter().map(|a| a.value.to_lowercase()));
            me.extend(contact.merged.iter().copied().map(ContactRef::Id));
        }
        Own { addresses, me }
    }

    // ------------------------------------------------------------------------
    fn is(&self, sender: &Sender) -> bool {
        match sender {
            Sender::Address(address) => self.addresses.contains(address),
            Sender::Contact(contact) => self.me.contains(contact),
        }
    }
}

// ----------------------------------------------------------------------------
/// Who an item came from: an email's address, a message's sender, a
/// document's author.
#[derive(PartialEq)]
enum Sender {
    Address(String),
    Contact(ContactRef),
}

// ----------------------------------------------------------------------------
/// The items related to `id`, each once under its first reason, nearest in
/// date first within a reason. Not its attachments, which its text holds,
/// nor conversations; nothing from the same sender when that is the user
/// (`own`).
pub fn related(index: &Index, id: Id, own: &Own) -> Vec<(Id, Why)> {
    let Some(doc) = index.get(&id) else {
        return Vec::new();
    };
    let date = doc.date();
    let mut found = Found {
        item: id,
        list: Vec::new(),
    };
    let threads: Vec<Id> = doc
        .roles()
        .message
        .iter()
        .flat_map(|m| m.threads.clone())
        .collect();
    let mut linked: Vec<&Entry> = doc
        .attached_to()
        .iter()
        .chain(doc.linked_to())
        .filter_map(|to| index.entry(to))
        .collect();
    linked.extend(doc.topics().iter().filter_map(|topic| index.entry(topic)));
    linked.extend(threads.iter().filter_map(|thread| index.entry(thread)));
    found.add(linked, Why::Linked, MOST);
    let from = index
        .all()
        .iter()
        .filter(|e| e.doc().linked_to().contains(&id));
    found.add(nearest(from, date), Why::Linked, MOST);
    for thread in &threads {
        found.add(
            nearest(index.thread_members(thread), date),
            Why::Thread,
            THREAD,
        );
    }
    for topic in doc.topics() {
        found.add(nearest(index.members_of(topic), date), Why::Topic, TOPIC);
    }
    let senders: Vec<Sender> = senders_of(doc).filter(|s| !own.is(s)).collect();
    if !senders.is_empty() {
        let same = index
            .all()
            .iter()
            .filter(|e| senders_of(e.doc()).any(|s| senders.contains(&s)));
        found.add(nearest(same, date), Why::Sender, SENDER);
    }
    found.list.truncate(MOST);
    found.list
}

// ----------------------------------------------------------------------------
/// The related items found so far.
struct Found {
    item: Id,
    list: Vec<(Id, Why)>,
}

impl Found {
    // ------------------------------------------------------------------------
    /// At most `most` of `entries` not found yet, for `why`.
    fn add(&mut self, entries: Vec<&Entry>, why: Why, most: usize) {
        let mut added = 0;
        for entry in entries {
            let id = entry.doc().id();
            let known = id == self.item || self.list.iter().any(|(found, _)| *found == id);
            let attached = entry.doc().attached_to() == Some(self.item);
            let conversation = entry.doc().roles().conversation.is_some();
            if added == most || known || attached || conversation {
                continue;
            }
            self.list.push((id, why));
            added += 1;
        }
    }
}

// ----------------------------------------------------------------------------
/// `entries` nearest to `date` first, the undated last; without a date,
/// the newest first.
fn nearest<'a>(
    entries: impl IntoIterator<Item = &'a Entry>,
    date: Option<DateTime>,
) -> Vec<&'a Entry> {
    let mut entries: Vec<&Entry> = entries.into_iter().collect();
    match date.map(|date| date.as_unix()) {
        Some(at) => entries.sort_by_key(|e| {
            e.doc()
                .date()
                .map_or(u64::MAX, |d| d.as_unix().abs_diff(at))
        }),
        None => entries.sort_by_key(|e| std::cmp::Reverse(e.doc().date())),
    }
    entries
}

// ----------------------------------------------------------------------------
fn senders_of(doc: &Document) -> impl Iterator<Item = Sender> + '_ {
    let roles = doc.roles();
    let from = roles.email.as_ref().and_then(|email| email.from.as_deref());
    let address = from
        .map(address)
        .filter(|a| !a.is_empty())
        .map(Sender::Address);
    let sender = roles.message.as_ref().and_then(|m| m.sender.clone());
    let author = roles.document.as_ref().and_then(|d| d.author.clone());
    address
        .into_iter()
        .chain(sender.into_iter().chain(author).map(Sender::Contact))
}

// ----------------------------------------------------------------------------
/// The address in an email's `from`, "Name <address>" or the address
/// alone, in lower case.
fn address(from: &str) -> String {
    let inner = match (from.rfind('<'), from.rfind('>')) {
        (Some(start), Some(end)) if start < end => &from[start + 1..end],
        _ => from,
    };
    inner.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::testing::Harness;

    const ITEM: &str = "01a0e1cc-a24c-7490-82fe-e75669985c00";
    const NOTE: &str = "01a0e1cc-a24c-7490-82fe-e75669985c01";
    const TOPIC: &str = "01a0e1cc-a24c-7490-82fe-e75669985c02";
    const THREAD: &str = "01a0e1cc-a24c-7490-82fe-e75669985c03";
    const TASK: &str = "01a0e1cc-a24c-7490-82fe-e75669985c04";

    // ------------------------------------------------------------------------
    /// An email about a note, in a thread and a topic, with a task linked
    /// to it, an attachment, a conversation; the thread's and the topic's
    /// other items, and mail from the same sender, at various days.
    fn vault(name: &str) -> (Harness, HashMap<&'static str, Id>) {
        let mut ids: HashMap<&'static str, Id> = HashMap::new();
        let mut id = |key: &'static str| *ids.entry(key).or_insert_with(Id::generate);
        let mut files = vec![
            (
                "Mail/item.md".to_string(),
                format!(
                    "---\ntitle: Notice\ndate: 2026-11-11T09:00:00Z\nlinked-to: {NOTE}\ntopics: {TOPIC}\nemail:\n  from: Notices <Notices@Example.com>\nmessage:\n  threads: [{THREAD}]\navelor:\n  id: {ITEM}\n---\nThird notice.\n"
                ),
            ),
            (
                "Notes/note.md".to_string(),
                format!("---\ntitle: Car\navelor:\n  id: {NOTE}\n---\n"),
            ),
            (
                "Topics/p.tpc.yaml".to_string(),
                format!("title: Car\ntopic: {{}}\navelor:\n  id: {TOPIC}\n"),
            ),
            (
                "Threads/t.thd.yaml".to_string(),
                format!("title: Notices\nthread: {{}}\navelor:\n  id: {THREAD}\n"),
            ),
            (
                "Tasks/t.md".to_string(),
                format!(
                    "---\ntitle: Answer\nlinked-to: {ITEM}\ntask: {{}}\navelor:\n  id: {TASK}\n---\n"
                ),
            ),
            (
                "Attachments/a.md".to_string(),
                format!(
                    "---\ntitle: Bill\ntopics: {TOPIC}\ndocument:\n  attached-to: {ITEM}\n  original:\n    file: a.pdf\navelor:\n  id: {}\n---\nScanned.\n",
                    id("attachment")
                ),
            ),
            (
                "Scans/s.md".to_string(),
                format!(
                    "---\ntitle: Scan\nlinked-to: {NOTE}\ndocument:\n  original:\n    file: s.pdf\navelor:\n  id: {}\n---\nScanned.\n",
                    id("scan")
                ),
            ),
            (
                "Conversations/c.cvn.yaml".to_string(),
                format!(
                    "title: What is it?\nlinked-to: {ITEM}\nconversation:\n  messages:\n  - id: {}\n    content: What is it?\nvia: ai\navelor:\n  id: {}\n",
                    id("conversation"),
                    Id::generate()
                ),
            ),
        ];
        let mail = |id: Id, day: &str, from: &str, extra: &str| {
            format!(
                "---\ntitle: Mail of {day}\ndate: {day}T09:00:00Z\n{extra}email:\n  from: {from}\navelor:\n  id: {id}\n---\nText.\n"
            )
        };
        let threaded = format!("message:\n  threads: [{THREAD}]\n");
        let thread = [
            ("m1", "2026-11-10"),
            ("m2", "2026-11-01"),
            ("m3", "2026-10-01"),
            ("m4", "2026-09-01"),
            ("m5", "2026-01-01"),
        ];
        for (key, day) in thread {
            // The nearest is from the same sender too: it counts once.
            let from = if key == "m1" {
                "notices@example.com"
            } else {
                "x@example.com"
            };
            files.push((
                format!("Mail/{key}.md"),
                mail(id(key), day, from, &threaded),
            ));
        }
        let in_topic = format!("topics: [{TOPIC}]\n");
        let topic = [
            ("p1", "2026-11-12"),
            ("p2", "2026-12-30"),
            ("p3", "2026-06-01"),
            ("p4", "2025-01-01"),
        ];
        for (key, day) in topic {
            let mail = mail(id(key), day, "y@example.com", &in_topic);
            files.push((format!("Mail/{key}.md"), mail));
        }
        let sender = [("s1", "2026-11-09"), ("s2", "2026-11-20")];
        for (key, day) in sender {
            let mail = mail(id(key), day, "NOTICES <notices@example.com>", "");
            files.push((format!("Mail/{key}.md"), mail));
        }
        (Harness::with_vault(name, &files), ids)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn related_are_linked_then_thread_topic_and_sender_nearest_first() {
        let (h, ids) = vault("related");
        let index = h.app.vault.index();
        let item = Id::parse(ITEM).unwrap();
        let parse = |id: &str| Id::parse(id).unwrap();
        let found = related(index, item, &Own::default());
        assert_eq!(
            found,
            [
                (parse(NOTE), Why::Linked),
                (parse(TOPIC), Why::Linked),
                (parse(THREAD), Why::Linked),
                (parse(TASK), Why::Linked),
                (ids["m1"], Why::Thread),
                (ids["m2"], Why::Thread),
                (ids["m3"], Why::Thread),
                (ids["m4"], Why::Thread),
                (ids["p1"], Why::Topic),
                (ids["p2"], Why::Topic),
                (ids["p3"], Why::Topic),
                (ids["s1"], Why::Sender),
            ],
            "at most 12: s2 is the 13th"
        );

        // Mail from the user relates nothing by its sender.
        let own = Own {
            addresses: vec!["notices@example.com".to_string()],
            me: Vec::new(),
        };
        let found = related(index, item, &own);
        assert!(
            found.iter().all(|(_, why)| *why != Why::Sender),
            "{found:?}"
        );
        assert_eq!(found.len(), 11);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_attachment_relates_to_its_email_and_a_scan_to_what_it_is_linked_to() {
        let (h, ids) = vault("related-attached");
        let index = h.app.vault.index();
        let (item, note) = (Id::parse(ITEM).unwrap(), Id::parse(NOTE).unwrap());
        let found = related(index, ids["attachment"], &Own::default());
        assert_eq!(found[0], (item, Why::Linked));
        let found = related(index, note, &Own::default());
        assert!(found.contains(&(ids["scan"], Why::Linked)), "{found:?}");
        assert!(found.contains(&(item, Why::Linked)), "{found:?}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_sender_is_the_address_alone() {
        assert_eq!(
            address("Notices <Notices@Example.com>"),
            "notices@example.com"
        );
        assert_eq!(address(" notices@example.com "), "notices@example.com");
        assert_eq!(address("\"A <b>\" <c@example.com>"), "c@example.com");
    }
}
