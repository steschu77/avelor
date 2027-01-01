//! YAML envelope: splitting, parsing, and composing.
//!
//! The envelope models the common keys from vault.md#metadata. Unknown keys
//! are preserved verbatim in `extra` so round-tripping a document through the
//! app never loses user data.

use core::fmt;
use std::collections::{BTreeMap, HashSet};

use av_utils::datetime::{Date, DateTime};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_utils::is_false;
use serde::de::{Error as _, MapAccess, Visitor};
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_yaml_ng::with::singleton_map;
use serde_yaml_ng::{Mapping, Value};

use crate::shared::{Classification, ColorRef, ContactRef, DocType, OneOrMany, one_or_many};

// ----------------------------------------------------------------------------
type Extra = BTreeMap<String, serde_yaml_ng::Value>;

// ----------------------------------------------------------------------------
/// The derived type of an entity (vault.md#kind-derivation). Never
/// stored: see [`Roles::derived_type`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DocumentType {
    Topic,
    Thread,
    Calendar,
    TaskList,
    BankAccount,
    Document,
    Message,
    Statement,
    Event,
    Task,
    Contact,
    Record,
    List,
    Email,
    Conversation,
    RecurringPayment,
}

// ----------------------------------------------------------------------------
impl DocumentType {
    // ------------------------------------------------------------------------
    /// The three-letter code used in filenames (vault.md#filenames).
    pub(crate) fn type_id(&self) -> &'static str {
        match self {
            DocumentType::Topic => "tpc",
            DocumentType::Thread => "thd",
            DocumentType::Calendar => "cal",
            DocumentType::TaskList => "tkl",
            DocumentType::BankAccount => "bnk",
            DocumentType::Document => "doc",
            DocumentType::Message => "msg",
            DocumentType::Statement => "txs",
            DocumentType::Event => "evt",
            DocumentType::Task => "tsk",
            DocumentType::Contact => "cnt",
            DocumentType::Record => "rec",
            DocumentType::List => "lst",
            DocumentType::Email => "eml",
            DocumentType::Conversation => "cvn",
            DocumentType::RecurringPayment => "rcp",
        }
    }
}

// ----------------------------------------------------------------------------
impl fmt::Display for DocumentType {
    // ------------------------------------------------------------------------
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocumentType::Topic => write!(f, "topic"),
            DocumentType::Thread => write!(f, "thread"),
            DocumentType::Calendar => write!(f, "calendar"),
            DocumentType::TaskList => write!(f, "task-list"),
            DocumentType::BankAccount => write!(f, "bank-account"),
            DocumentType::Document => write!(f, "document"),
            DocumentType::Message => write!(f, "message"),
            DocumentType::Statement => write!(f, "statement"),
            DocumentType::Event => write!(f, "event"),
            DocumentType::Task => write!(f, "task"),
            DocumentType::Contact => write!(f, "contact"),
            DocumentType::Record => write!(f, "record"),
            DocumentType::List => write!(f, "list"),
            DocumentType::Email => write!(f, "email"),
            DocumentType::Conversation => write!(f, "conversation"),
            DocumentType::RecurringPayment => write!(f, "recurring-payment"),
        }
    }
}

// ----------------------------------------------------------------------------
/// A topic's block, its blueprint (vault.md#topic).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    /// The shipped blueprint it came from, its kind (its file's name,
    /// `travel`); absent for a general project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blueprint: Option<String>,
    /// Whose it is, or who is responsible for it.
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub owner: Vec<ContactRef>,
    /// How and when it ended; absent while it hasn't, and for one archived
    /// without saying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
    /// Its own values by name; what each is, the blueprint says.
    #[serde(default, skip_serializing_if = "Extra::is_empty")]
    pub facts: Extra,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<ExpectedDocument>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payments: Vec<ExpectedPayment>,
    /// The gaps the header shows, by their kind (`documents`, `budget`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    /// Tasks written when the topic ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub afterwards: Vec<Afterwards>,
    /// What the topic is about, carried by its members and its tasks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// A trip's route while its days are open: where, how long, how.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<Sketch>,
    /// What limits a trip's days: a lane each, shown in its When.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<Lane>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A topic's end (vault.md#topic).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ended {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<DateTime>,
    /// `done`, `sold`, `gone` or `died`; another one stays, read as gone.
    #[serde(rename = "as", default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A trip sketched while its days are open (vault.md#topic): when it
/// may be and how long, its stops in order, and the journey back home. Setting
/// its dates turns it into planned events.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    /// The days it falls within.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<Window>,
    /// How long it takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nights: Option<Nights>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<Stop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Back>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// The days a sketched trip falls within, the first and the last.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Window {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<DateTime>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A sketched stop, and the journey that leads to it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nights: Option<Nights>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the journey there is by: one, or several for a via without a night.
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub by: OneOrMany<String>,
    /// The journey there takes a night.
    #[serde(default, skip_serializing_if = "is_false")]
    pub overnight: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A sketched trip's journey back home.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Back {
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub by: OneOrMany<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A lane of a trip's When (vault.md#topic).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    /// Its name; else its calendar's or event's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<Span>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// Days of a lane typed in, the first and the last, and how they count.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Span {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// How many nights a sketched trip or stop takes: a count, or as text
/// about one (`~6`) or a range (`2-3`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Nights {
    Count(u32),
    Text(String),
}

// ----------------------------------------------------------------------------
/// A document a topic expects: how to know one, and the entities that
/// meet it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExpectedDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub doc_type: Option<DocType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ContactRef>,
    /// How recent it must be, a span (`90d`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// The fact it comes after (`handover`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub several: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<Id>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A payment a topic waits for, or makes: met by a transaction linked to
/// what it is `for`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExpectedPayment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<DateTime>,
    #[serde(rename = "for", default, skip_serializing_if = "Option::is_none")]
    pub for_entity: Option<Id>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A task written when the topic ends, due from one of its facts
/// plus a span (`handover + 5y`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Afterwards {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A thread has no fields of its own: its members are the entities whose
/// `message.threads` lists the thread's id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Calendar {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// Whose work calendar it is: its events' `work` say when they are off
    /// or work remotely.
    #[serde(rename = "work-of", default, skip_serializing_if = "Option::is_none")]
    pub work_of: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A list of tasks (vault.md#task-list), which its tasks name
/// (`Task::list`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TaskList {
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BankAccount {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub account_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Document {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub doc_type: Option<DocType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<ContactRef>,
    /// The email its file came with.
    #[serde(
        rename = "attached-to",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub attached_to: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Original>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// The file a document stands for, such as an email's attachment
/// (vault.md#document): next to the document's own file, and moved with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Original {
    /// Its name in the document's folder; a plain name, never a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The name it came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its size in bytes when it was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// An encrypted PDF, which no model is sent (import.md#reading-pdfs).
    #[serde(default, skip_serializing_if = "is_false")]
    pub encrypted: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// Thread membership: the entity is a member of every thread in `threads`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Message {
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub threads: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
impl Message {
    // ------------------------------------------------------------------------
    /// Whether the block carries nothing and can be dropped.
    pub fn is_empty(&self) -> bool {
        self.threads.is_empty()
            && self.sender.is_none()
            && self.recipient.is_none()
            && self.extra.is_empty()
    }
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiver: Option<ContactRef>,
    /// What the transaction is for, in the bank's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<String>,
    /// `card`, `direct-debit`, `transfer`, `cash` or `fee`.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub tx_type: Option<String>,
    /// The bank's reference, which tells a transaction imported twice.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The other side's account number or IBAN, and its BIC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iban: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<String>,
    #[serde(
        rename = "linked-to",
        default,
        skip_serializing_if = "OneOrMany::is_none"
    )]
    pub linked_to: OneOrMany<Id>,
    /// The other half of a transfer between two of the vault's accounts:
    /// its transaction's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Id>,
    /// The recurring payment the transaction belongs to: its entity's id.
    #[serde(
        rename = "recurring-payment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub recurring_payment: Option<Id>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Transaction {
    // ------------------------------------------------------------------------
    pub fn is_pending(&self) -> bool {
        self.status.as_deref() == Some("pending")
    }

    // ------------------------------------------------------------------------
    pub fn day(&self) -> Option<Date> {
        self.date.map(|date| date.date)
    }

    // ------------------------------------------------------------------------
    pub fn cents(&self) -> Option<i64> {
        self.amount.map(to_cents)
    }

    // ------------------------------------------------------------------------
    /// The other side: who was paid for money out, who paid for money in.
    pub fn party(&self) -> Option<&ContactRef> {
        if self.amount.is_some_and(|amount| amount < 0.0) {
            self.receiver.as_ref()
        } else {
            self.sender.as_ref()
        }
    }
}

// ----------------------------------------------------------------------------
/// An amount of money in cents.
pub fn to_cents(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Statement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// The account's balance at the statement's end, its posted transactions
    /// counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transactions: Vec<Transaction>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A payment the vault expects on a schedule (vault.md#recurring).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecurringPayment {
    /// The bank account it is paid from or into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Id>,
    /// The other side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<ContactRef>,
    /// RFC 5545 lines (`RRULE:…`), as an event's `schedule`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedule: Vec<String>,
    /// The first occurrence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<DateTime>,
    /// The last day an occurrence may fall on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<DateTime>,
    /// From each date on, the amount; the last one current.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub amounts: Vec<Amount>,
    /// How far a transaction may differ from the amount and still pay it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vary: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A recurring payment's amount from a date on; negative for money out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    pub from: DateTime,
    pub amount: f64,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Event {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<DateTime>,
    /// For an all-day event (dates without a time) the day after the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<DateTime>,
    /// The IANA time zone the event's times are meant in (e.g.
    /// `Europe/Berlin`), the end's too unless it has its own; a recurring event
    /// repeats in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// The end's own time zone, if it isn't the start's (a flight's
    /// arrival).
    #[serde(rename = "end-tz", default, skip_serializing_if = "Option::is_none")]
    pub end_tz: Option<String>,
    /// A recurring event's RFC 5545 lines (`RRULE:…`, `EXDATE:…`); empty for a
    /// single event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedule: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guests: Vec<ContactRef>,
    /// A recurring event's occurrences that differ from it (moved, retitled or
    /// cancelled in Google), by their original start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<Exception>,
    /// What part of a trip it is: `journey`, `stay`, `activity` or
    /// `layover`.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    /// What a journey is by: `flight`, `train`, `bus`, `ferry` or `car`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Where a journey leaves from and arrives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Where a stay or an activity is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// A journey's booking reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub booking: Option<String>,
    /// In a work calendar: `off` or `remote`; other text is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// An occurrence of a recurring event that differs from it: only what differs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exception {
    /// The start the recurring event gives the occurrence.
    pub original: DateTime,
    /// `cancelled` for an occurrence deleted from the recurring event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Set if the occurrence was moved, or its length changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    /// The task list it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<Id>,
    /// The task it is a subtask of, which is none itself.
    #[serde(
        rename = "subtask-of",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub subtask_of: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<ContactRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<DateTime>,
    /// When the task was marked done, written with the status `done`
    /// ([`Document::set_task_status`](crate::document::Document::set_task_status)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<DateTime>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContactType {
    Person,
    Org,
}

// ----------------------------------------------------------------------------
impl fmt::Display for ContactType {
    // ------------------------------------------------------------------------
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContactType::Person => write!(f, "person"),
            ContactType::Org => write!(f, "org"),
        }
    }
}

// ----------------------------------------------------------------------------
/// How close a contact is to the household, closest first; a contact
/// without one is known (vault.md#contact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Circle {
    Household,
    Close,
    Known,
    Other,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub contact_type: Option<ContactType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circle: Option<Circle>,
    /// What they are called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called: Option<String>,
    /// Where they work, a contact or a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<ContactRef>,
    /// What they do there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub email: Vec<Labeled>,
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub phone: Vec<Labeled>,
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub address: Vec<Labeled>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birthday: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iban: Option<String>,
    /// Its photo, a JPEG beside the contact's file, by its file name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// The contacts merged into this one: their ids name it from then on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<Id>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// An email, a phone or an address of a contact, with a label ("work") or
/// without; written as its text alone if it has nothing else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "LabeledForm", into = "LabeledForm")]
pub struct Labeled {
    pub value: String,
    pub label: Option<String>,
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Serialize, Deserialize)]
#[serde(untagged, expecting = "a text or a map of `value` and `label`")]
enum LabeledForm {
    Text(String),
    Map(LabeledMap),
}

// ----------------------------------------------------------------------------
#[derive(Serialize, Deserialize)]
struct LabeledMap {
    value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(flatten)]
    extra: Extra,
}

impl From<LabeledForm> for Labeled {
    // ------------------------------------------------------------------------
    fn from(form: LabeledForm) -> Self {
        let (value, label, extra) = match form {
            LabeledForm::Text(value) => (value, None, Extra::new()),
            LabeledForm::Map(map) => (map.value, map.label, map.extra),
        };
        Labeled {
            value,
            label: label.filter(|label| !label.trim().is_empty()),
            extra,
        }
    }
}

impl From<Labeled> for LabeledForm {
    // ------------------------------------------------------------------------
    fn from(entry: Labeled) -> Self {
        let Labeled {
            value,
            label,
            extra,
        } = entry;
        if label.is_none() && extra.is_empty() {
            return LabeledForm::Text(value);
        }
        LabeledForm::Map(LabeledMap {
            value,
            label,
            extra,
        })
    }
}

// ----------------------------------------------------------------------------
/// An ID document a contact holds (vault.md#id-documents): a passport, an
/// ID card, a driving licence, a residence permit, a visa, or any other
/// kind written as text; a kind's own fields stay in `extra`. An item of
/// its holder's list, with an `id` and a `linked-to` of its own: its scan,
/// a task to renew it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IdDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub id_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// The country that issued it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiry: Option<DateTime>,
    #[serde(rename = "issued-by", default, skip_serializing_if = "Option::is_none")]
    pub issued_by: Option<String>,
    #[serde(
        rename = "linked-to",
        default,
        skip_serializing_if = "OneOrMany::is_none"
    )]
    pub linked_to: OneOrMany<Id>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A record's fields are entirely custom per-document; nothing is typed
/// here, they stay in `Envelope::extra`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct List {
    #[serde(
        default,
        deserialize_with = "one_or_many",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub items: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Email {
    /// The subject as the email came, which names it while it has no title;
    /// absent: it came without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub to: OneOrMany<String>,
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub cc: OneOrMany<String>,
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub bcc: OneOrMany<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// One message inside a conversation. Messages form a tree via `parent`;
/// the first message has none. A message with a `model` is an AI reply.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConversationMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<ContactRef>,
    /// The AI model that wrote the message; absent for a person's message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The AI account the model was called through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<DateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Questions offered to ask next, while the message ends the path shown
    /// (the email analysis's chat, email.md#analysis).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    /// What the reply's model wasn't given, by their classification.
    #[serde(rename = "left-out", default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// What the reply proposes to write (assistant.md#proposals).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<Proposal>,
    /// The items related to the one the conversation is about, as the
    /// reply's model was told of them, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Id>,
    /// What the reply's run read: entities and transactions, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<Id>,
    /// What the reply's run searched for, each as it asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub searched: Vec<String>,
    /// The skill the reply was written with (assistant.md#tools), beside
    /// its model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    /// Its model can't use tools: it answered from what it was given.
    #[serde(
        rename = "without-tools",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub without_tools: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A task offered under a reply, written once the user applies it: it is
/// applied while the vault has an entity with its id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// The id the task gets.
    pub id: Id,
    pub title: String,
    /// Why, as the model says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default)]
    pub task: Task,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A whole message tree held inline in one file; `active` is the leaf of
/// the path currently shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<ConversationMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Id>,
    /// What each placeholder a model was given stands for, by its name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub placeholders: BTreeMap<String, Placeholder>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// A value a model got as a placeholder: the entity it is in and the path
/// to it (keys, a list's item by its `id` or its index), never the value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placeholder {
    pub entity: Id,
    pub path: String,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// The roles an entity carries (vault.md#roles). In each, the keys the app
/// doesn't know stay (`extra`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Roles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<Topic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<Thread>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Calendar>,
    #[serde(rename = "task-list", default, skip_serializing_if = "Option::is_none")]
    pub task_list: Option<TaskList>,
    #[serde(
        rename = "bank-account",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub bank_account: Option<BankAccount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<Document>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement: Option<Statement>,
    #[serde(
        rename = "recurring-payment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub recurring_payment: Option<RecurringPayment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,
    /// The ID documents the entity, a contact, holds.
    #[serde(
        rename = "id-documents",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub id_documents: Option<Vec<IdDocument>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<Record>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<List>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<Email>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Conversation>,
}

// ----------------------------------------------------------------------------
impl Roles {
    // ------------------------------------------------------------------------
    /// Whether no role block is present.
    pub fn is_empty(&self) -> bool {
        *self == Roles::default()
    }

    // ------------------------------------------------------------------------
    /// The type derived from the roles, applying the ordered rules of
    /// vault.md#kind-derivation: specific roles win over the
    /// generic `record`, `document`, and `message`. `None` if there are no
    /// roles; the caller then falls back on the file format.
    pub(crate) fn derived_type(&self) -> Option<DocumentType> {
        let rules = [
            (self.topic.is_some(), DocumentType::Topic),
            (self.calendar.is_some(), DocumentType::Calendar),
            (self.task_list.is_some(), DocumentType::TaskList),
            (self.thread.is_some(), DocumentType::Thread),
            (self.bank_account.is_some(), DocumentType::BankAccount),
            (self.contact.is_some(), DocumentType::Contact),
            (self.event.is_some(), DocumentType::Event),
            (self.task.is_some(), DocumentType::Task),
            (self.list.is_some(), DocumentType::List),
            (self.email.is_some(), DocumentType::Email),
            (self.conversation.is_some(), DocumentType::Conversation),
            (self.statement.is_some(), DocumentType::Statement),
            (self.record.is_some(), DocumentType::Record),
            (self.document.is_some(), DocumentType::Document),
            (
                self.recurring_payment.is_some(),
                DocumentType::RecurringPayment,
            ),
            (self.message.is_some(), DocumentType::Message),
        ];
        rules.into_iter().find(|(has, _)| *has).map(|(_, t)| t)
    }
}

// ----------------------------------------------------------------------------
/// A source's `by`; none for anything but a text, so that it doesn't lose the
/// whole block (`Source`).
fn name_or_none<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<ContactRef>, D::Error> {
    let value = serde_yaml_ng::Value::deserialize(deserializer)?;
    Ok(value.as_str().map(ContactRef::parse))
}

// ----------------------------------------------------------------------------
/// The payload of a source without fields of its own.
/// In every source's, the keys the app doesn't know stay (`extra`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bare {
    /// Who made the entity or brought it in (vault.md#sources).
    #[serde(
        default,
        deserialize_with = "name_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub by: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Import {
    /// The folder watch the file was imported from
    /// (`import.md#folder-watches`); absent for a file that came another way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<Id>,
    /// The file's name: relative to the watch's folder when `watch` is
    /// given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Who made the entity or brought it in (vault.md#sources).
    #[serde(
        default,
        deserialize_with = "name_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub by: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Remote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<Id>,
    /// Properties identifying the entity inside the account (e.g. an email's
    /// message-id); kept as raw YAML, their shape depends on the account.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remote: Vec<serde_yaml_ng::Value>,
    /// Who made the entity or brought it in (vault.md#sources).
    #[serde(
        default,
        deserialize_with = "name_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub by: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Remote {
    // ------------------------------------------------------------------------
    /// The values of the property `key` (vault.md#remote: a list of
    /// `{key: value}` maps), in order.
    pub fn values<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.remote
            .iter()
            .filter_map(move |property| property.get(key)?.as_str())
    }

    // ------------------------------------------------------------------------
    /// The first value of the property `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.remote
            .iter()
            .find_map(|property| property.get(key)?.as_str())
    }

    // ------------------------------------------------------------------------
    /// Set the property `key` to `value`: the first `{key: …}` entry is
    /// replaced, or a new one appended.
    pub fn set(&mut self, key: &str, value: &str) {
        let property = property(key, value);
        match self.remote.iter_mut().find(|p| p.get(key).is_some()) {
            Some(existing) => *existing = property,
            None => self.remote.push(property),
        }
    }

    // ------------------------------------------------------------------------
    /// Each value of `key` with the value of `with` in its group: the
    /// properties after it up to the next `key`, as a contact's `etag`
    /// follows its `resource-name` (vault.md#remote).
    pub fn groups<'a>(&'a self, key: &str, with: &str) -> Vec<(&'a str, Option<&'a str>)> {
        let mut groups: Vec<(&str, Option<&str>)> = Vec::new();
        for property in &self.remote {
            if let Some(value) = property.get(key).and_then(|v| v.as_str()) {
                groups.push((value, None));
            } else if let (Some(group), Some(value)) = (
                groups.last_mut(),
                property.get(with).and_then(|v| v.as_str()),
            ) {
                group.1 = Some(value);
            }
        }
        groups
    }

    // ------------------------------------------------------------------------
    /// Set `with` to `to` in the group of `{key: value}` ([`Remote::groups`]),
    /// a group appended if there is none; `None` drops `with` from it.
    pub fn set_in_group(&mut self, key: &str, value: &str, with: &str, to: Option<&str>) {
        let start = self
            .remote
            .iter()
            .position(|p| p.get(key).and_then(|v| v.as_str()) == Some(value));
        let start = start.unwrap_or_else(|| {
            self.remote.push(property(key, value));
            self.remote.len() - 1
        });
        let end = (start + 1..self.remote.len())
            .find(|&i| self.remote[i].get(key).is_some())
            .unwrap_or(self.remote.len());
        let at = (start + 1..end).find(|&i| self.remote[i].get(with).is_some());
        match (at, to) {
            (Some(i), Some(to)) => self.remote[i] = property(with, to),
            (Some(i), None) => {
                self.remote.remove(i);
            }
            (None, Some(to)) => self.remote.insert(end, property(with, to)),
            (None, None) => {}
        }
    }

    // ------------------------------------------------------------------------
    /// Drop the property `key`, each `{key: ...}` entry.
    pub fn remove(&mut self, key: &str) {
        self.remote.retain(|property| property.get(key).is_none());
    }
}

// ----------------------------------------------------------------------------
/// The remote property `{key: value}`.
fn property(key: &str, value: &str) -> serde_yaml_ng::Value {
    let mut map = serde_yaml_ng::Mapping::new();
    map.insert(key.into(), value.into());
    serde_yaml_ng::Value::Mapping(map)
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scan {
    /// The folder watch the scan was imported from
    /// (`import.md#folder-watches`); absent for scans that came another way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<Id>,
    /// The scanned files, in page order: relative to the watch's folder
    /// when `watch` is given.
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub origin: OneOrMany<String>,
    /// The files' SHA-256 (hex), in page order: they are known by it
    /// whatever they are called.
    #[serde(default, skip_serializing_if = "OneOrMany::is_none")]
    pub hash: OneOrMany<String>,
    /// Who made the entity or brought it in (vault.md#sources).
    #[serde(
        default,
        deserialize_with = "name_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub by: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Web {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Who made the entity or brought it in (vault.md#sources).
    #[serde(
        default,
        deserialize_with = "name_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub by: Option<ContactRef>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ----------------------------------------------------------------------------
/// The entity's provenance (vault.md#source), the key `via` in its file. Every
/// payload is lenient (all fields optional), so one written by hand reads;
/// fields that don't fit make the frontmatter broken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Created(Bare),
    File(Bare),
    Remote(Remote),
    Scan(Scan),
    Web(Web),
    Ai(Bare),
    Import(Import),
}

impl Source {
    // ------------------------------------------------------------------------
    /// The source `via` holds: its name alone, or a map of the name and the
    /// source's own fields (vault.md#source).
    fn from_via(via: Value) -> std::result::Result<Source, String> {
        let (name, block) = match via {
            Value::String(name) => (name, Value::Null),
            Value::Mapping(map) if map.len() == 1 => {
                let (name, block) = map.into_iter().next().unwrap_or_default();
                (name.as_str().unwrap_or_default().to_string(), block)
            }
            _ => return Err("not a source's name, nor a map of one".to_string()),
        };
        let block = match block {
            Value::Null => Value::Mapping(Mapping::new()),
            block => block,
        };
        Self::read(&name, block)
            .ok_or_else(|| format!("no source is called \"{name}\""))?
            .map_err(|e| format!("{name}: {e}"))
    }

    // ------------------------------------------------------------------------
    /// What `via` holds for the source ([`Source::from_via`]).
    fn to_via(&self) -> serde_yaml_ng::Result<Value> {
        let map = singleton_map::serialize(self, serde_yaml_ng::value::Serializer)?;
        Ok(match map {
            Value::Mapping(map) => match map.iter().next() {
                Some((name, Value::Mapping(block))) if block.is_empty() => name.clone(),
                _ => Value::Mapping(map),
            },
            via => via,
        })
    }

    // ------------------------------------------------------------------------
    /// The source called `name` with the fields of `block`; `None` for a name
    /// that isn't a source's.
    fn read(name: &str, block: Value) -> Option<serde_yaml_ng::Result<Source>> {
        use serde_yaml_ng::from_value;
        Some(match name {
            "created" => from_value(block).map(Source::Created),
            "file" => from_value(block).map(Source::File),
            "remote" => from_value(block).map(Source::Remote),
            "scan" => from_value(block).map(Source::Scan),
            "web" => from_value(block).map(Source::Web),
            "ai" => from_value(block).map(Source::Ai),
            "import" => from_value(block).map(Source::Import),
            _ => return None,
        })
    }

    // ------------------------------------------------------------------------
    /// Who made the entity or brought it in.
    pub fn by(&self) -> Option<&ContactRef> {
        match self {
            Source::Created(source) | Source::File(source) | Source::Ai(source) => &source.by,
            Source::Remote(source) => &source.by,
            Source::Scan(source) => &source.by,
            Source::Web(source) => &source.by,
            Source::Import(source) => &source.by,
        }
        .as_ref()
    }

    // ------------------------------------------------------------------------
    pub fn set_by(&mut self, by: Option<ContactRef>) {
        let place = match self {
            Source::Created(source) | Source::File(source) | Source::Ai(source) => &mut source.by,
            Source::Remote(source) => &mut source.by,
            Source::Scan(source) => &mut source.by,
            Source::Web(source) => &mut source.by,
            Source::Import(source) => &mut source.by,
        };
        *place = by;
    }
}

// ----------------------------------------------------------------------------
/// A frontmatter (vault.md#metadata). In its file, what only tells Avelor what
/// to do is in the `avelor` block ([`Own`]), and the source under `via`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Envelope {
    pub id: Option<Id>,
    pub title: Option<String>,
    pub date: Option<DateTime>,
    pub labels: Vec<String>,
    pub topics: Vec<Id>,
    /// The entities this one is linked to (vault.md#metadata).
    pub linked_to: Vec<Id>,
    pub rename: Option<bool>,
    pub starred: Option<bool>,
    pub archived: Option<bool>,
    /// Which models may read it; absent, what its kind brings or the
    /// vault's default (`Envelope::classification`).
    pub classification: Option<Classification>,
    pub source: Option<Source>,
    pub roles: Roles,
    pub extra: Extra,
    /// The keys of the `avelor` block the app doesn't know.
    pub own_extra: Extra,
    /// Of a file not imported yet (vault.md#files): the lines before its text,
    /// written back as they are. The other fields are what fits of them.
    pub(crate) foreign: Option<String>,
}

// ----------------------------------------------------------------------------
/// The `avelor` block, which tells a file of Avelor's from any other
/// (vault.md#files).
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Own {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    classification: Option<Classification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rename: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    starred: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archived: Option<bool>,
    #[serde(flatten)]
    extra: Extra,
}

// ----------------------------------------------------------------------------
/// An envelope's keys in the order they are written.
#[derive(Serialize)]
struct Written<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date: &'a Option<DateTime>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    tags: &'a [String],
    #[serde(skip_serializing_if = "<[Id]>::is_empty")]
    topics: &'a [Id],
    #[serde(rename = "linked-to", skip_serializing_if = "<[Id]>::is_empty")]
    linked_to: &'a [Id],
    #[serde(flatten)]
    roles: &'a Roles,
    #[serde(flatten)]
    extra: &'a Extra,
    #[serde(skip_serializing_if = "Option::is_none")]
    via: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    avelor: Option<Own>,
}

impl Serialize for Envelope {
    // ------------------------------------------------------------------------
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let own = Own {
            id: self.id,
            classification: self.classification.clone(),
            rename: self.rename,
            starred: self.starred,
            archived: self.archived,
            extra: self.own_extra.clone(),
        };
        let via = self.source.as_ref().map(Source::to_via).transpose();
        let written = Written {
            title: &self.title,
            date: &self.date,
            tags: &self.labels,
            topics: &self.topics,
            linked_to: &self.linked_to,
            roles: &self.roles,
            extra: &self.extra,
            via: via.map_err(S::Error::custom)?,
            avelor: (own != Own::default()).then_some(own),
        };
        written.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Envelope {
    // ------------------------------------------------------------------------
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_map(EnvelopeVisitor)
    }
}

// ----------------------------------------------------------------------------
/// Reads an envelope key by key, so that an error names the key it is about,
/// which serde's `flatten` would lose.
struct EnvelopeVisitor;

impl<'de> Visitor<'de> for EnvelopeVisitor {
    type Value = Envelope;

    // ------------------------------------------------------------------------
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map of keys")
    }

    // ------------------------------------------------------------------------
    fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Envelope, E> {
        Ok(Envelope::default())
    }

    // ------------------------------------------------------------------------
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Envelope, A::Error> {
        let mut envelope = Envelope::default();
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(A::Error::custom(format!("{key}: there twice")));
            }
            let read = read_key(&mut envelope, &key, &mut map);
            read.map_err(|e| named(&key, e))?;
        }
        Ok(envelope)
    }
}

// ----------------------------------------------------------------------------
/// Read the value of `key` into `e`.
fn read_key<'de, A: MapAccess<'de>>(
    e: &mut Envelope,
    key: &str,
    map: &mut A,
) -> std::result::Result<(), A::Error> {
    let roles = &mut e.roles;
    match key {
        "title" => e.title = map.next_value()?,
        "date" => e.date = map.next_value()?,
        "tags" => e.labels = map.next_value::<Listed<_>>()?.0,
        "topics" => e.topics = map.next_value::<Listed<_>>()?.0,
        "linked-to" => e.linked_to = map.next_value::<Listed<_>>()?.0,
        "topic" => roles.topic = map.next_value()?,
        "thread" => roles.thread = map.next_value()?,
        "calendar" => roles.calendar = map.next_value()?,
        "task-list" => roles.task_list = map.next_value()?,
        "bank-account" => roles.bank_account = map.next_value()?,
        "document" => roles.document = map.next_value()?,
        "message" => roles.message = map.next_value()?,
        "statement" => roles.statement = map.next_value()?,
        "recurring-payment" => roles.recurring_payment = map.next_value()?,
        "event" => roles.event = map.next_value()?,
        "task" => roles.task = map.next_value()?,
        "contact" => roles.contact = map.next_value()?,
        "id-documents" => roles.id_documents = map.next_value()?,
        "record" => roles.record = map.next_value()?,
        "list" => roles.list = map.next_value()?,
        "email" => roles.email = map.next_value()?,
        "conversation" => roles.conversation = map.next_value()?,
        "via" => {
            let source = Source::from_via(map.next_value()?);
            let source = source.map_err(A::Error::custom)?;
            e.source = Some(source);
        }
        "avelor" => {
            let own: Own = map.next_value()?;
            e.id = own.id;
            e.classification = own.classification;
            e.rename = own.rename;
            e.starred = own.starred;
            e.archived = own.archived;
            e.own_extra = own.extra;
        }
        _ => {
            e.extra.insert(key.to_string(), map.next_value()?);
        }
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// The error `e` in the value of `key`, which it names if it doesn't yet.
fn named<E: serde::de::Error>(key: &str, e: E) -> E {
    let text = e.to_string();
    if text.starts_with(key) {
        return e;
    }
    E::custom(format!("{key}: {text}"))
}

// ----------------------------------------------------------------------------
/// A list read by [`one_or_many`].
#[derive(Deserialize)]
#[serde(transparent, bound = "T: Deserialize<'de>")]
struct Listed<T>(#[serde(deserialize_with = "one_or_many")] Vec<T>);

// ----------------------------------------------------------------------------
/// The lists a file gives as their one item, if they hold no more
/// (vault.md#metadata); a scan's are made so ([`OneOrMany::from_vec`]).
const SHORTENED: [&[&str]; 10] = [
    &["topics"],
    &["linked-to"],
    &["message", "threads"],
    &["contact", "email"],
    &["contact", "phone"],
    &["contact", "address"],
    &["list", "items"],
    &["email", "to"],
    &["email", "cc"],
    &["email", "bcc"],
];

// ----------------------------------------------------------------------------
/// The list at `path` in `value` as its one item, if it has just one.
fn shorten(value: &mut Value, path: &[&str]) {
    let place = path.iter().try_fold(value, |value, key| value.get_mut(key));
    if let Some(place) = place
        && let Value::Sequence(items) = place
        && items.len() == 1
    {
        *place = items.remove(0);
    }
}

impl Envelope {
    // ------------------------------------------------------------------------
    pub(crate) fn parse(yaml: &str) -> Result<Envelope> {
        serde_yaml_ng::from_str(yaml).map_err(Error::from)
    }

    // ------------------------------------------------------------------------
    /// What fits of a frontmatter that isn't Avelor's (vault.md#files): its
    /// title, date and tags. Any other key may mean something else there.
    /// `None` if it isn't a map of keys.
    pub(crate) fn foreign(yaml: &str) -> Option<Envelope> {
        let map = match serde_yaml_ng::from_str(yaml).ok()? {
            Value::Mapping(map) => map,
            Value::Null => Mapping::new(),
            _ => return None,
        };
        let word = |value: &Value| match value {
            Value::String(text) => Some(text.trim().to_string()).filter(|t| !t.is_empty()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        };
        let date = |value: &Value| serde_yaml_ng::from_value(value.clone()).ok();
        Some(Envelope {
            title: map.get("title").and_then(word),
            date: map.get("date").and_then(date),
            labels: match map.get("tags") {
                Some(Value::Sequence(tags)) => tags.iter().filter_map(word).collect(),
                Some(tag) => word(tag).into_iter().collect(),
                None => Vec::new(),
            },
            ..Envelope::default()
        })
    }

    // ------------------------------------------------------------------------
    pub fn compose(&self) -> Result<String> {
        let mut value = serde_yaml_ng::to_value(self)?;
        for path in SHORTENED {
            shorten(&mut value, path);
        }
        serde_yaml_ng::to_string(&value).map_err(Error::from)
    }

    // ------------------------------------------------------------------------
    /// Which models may read the entity (vault.md#metadata): its own
    /// `classification`, else the stricter of its kind's (`masked` for a bank
    /// account and its statements) and the vault's `default`.
    pub fn classification(&self, default: &Classification) -> Classification {
        if let Some(own) = &self.classification {
            return own.clone();
        }
        if self.roles.bank_account.is_some() || self.roles.statement.is_some() {
            return Classification::Masked.stricter(default.clone());
        }
        default.clone()
    }

    // ------------------------------------------------------------------------
    /// Set a non-standard key (stored via the flattened `extra` map).
    pub fn set_extra(&mut self, key: &str, value: impl Into<serde_yaml_ng::Value>) {
        self.extra.insert(key.into(), value.into());
    }

    // ------------------------------------------------------------------------
    /// The texts a search reads besides the title, the labels and the body
    /// (`vault.md#search`): the roles' names, places, items and messages,
    /// then every string a record keeps in `extra`. Typed fields that are
    /// ids, dates, states or codes are left out by naming the others.
    pub(crate) fn text(&self) -> Vec<&str> {
        let mut out = Vec::new();
        let roles = &self.roles;
        if let Some(document) = &roles.document {
            names(&mut out, &document.author);
        }
        if let Some(message) = &roles.message {
            names(&mut out, message.sender.iter().chain(&message.recipient));
        }
        if let Some(statement) = &roles.statement {
            for transaction in &statement.transactions {
                out.extend(transaction.title.as_deref());
                out.extend(transaction.memo.as_deref());
                names(
                    &mut out,
                    transaction.sender.iter().chain(&transaction.receiver),
                );
            }
        }
        if let Some(recurring) = &roles.recurring_payment {
            names(&mut out, &recurring.party);
            out.extend(recurring.category.as_deref());
        }
        if let Some(event) = &roles.event {
            out.extend(event.location.as_deref());
            names(&mut out, &event.guests);
            for exception in &event.exceptions {
                out.extend(exception.title.as_deref());
                out.extend(exception.location.as_deref());
            }
        }
        if let Some(task) = &roles.task {
            names(&mut out, &task.assignee);
        }
        if let Some(contact) = &roles.contact {
            out.extend(contact.called.as_deref());
            names(&mut out, &contact.org);
            out.extend(contact.role.as_deref());
            for entry in [&contact.email, &contact.phone, &contact.address]
                .into_iter()
                .flatten()
            {
                out.push(&entry.value);
                out.extend(entry.label.as_deref());
            }
            out.extend(contact.iban.as_deref());
        }
        for document in roles.id_documents.iter().flatten() {
            out.extend(document.id_type.as_deref());
            out.extend(document.country.as_deref());
            out.extend(document.issued_by.as_deref());
        }
        if let Some(list) = &roles.list {
            out.extend(list.items.iter().map(String::as_str));
        }
        if let Some(email) = &roles.email {
            // Without a title it is the one shown, no text beside it.
            out.extend(email.subject.as_deref().filter(|_| self.title.is_some()));
            out.extend(email.from.as_deref());
            let to = [&email.to, &email.cc, &email.bcc];
            out.extend(
                to.into_iter()
                    .flat_map(OneOrMany::as_slice)
                    .map(String::as_str),
            );
        }
        if let Some(conversation) = &roles.conversation {
            let contents = conversation
                .messages
                .iter()
                .filter_map(|m| m.content.as_deref());
            out.extend(contents);
        }
        if let Some(account) = &roles.bank_account {
            out.extend(account.number.as_deref());
            out.extend(account.bank.as_deref());
            names(&mut out, &account.holder);
        }
        for value in self.extra.values() {
            strings(&mut out, value);
        }
        out.retain(|text| !text.trim().is_empty());
        out
    }
}

// ----------------------------------------------------------------------------
/// The names among `contacts`; a link to a contact is its id.
fn names<'a>(out: &mut Vec<&'a str>, contacts: impl IntoIterator<Item = &'a ContactRef>) {
    out.extend(contacts.into_iter().filter_map(|contact| match contact {
        ContactRef::Name(name) => Some(name.as_str()),
        ContactRef::Id(_) => None,
    }));
}

// ----------------------------------------------------------------------------
/// The strings in `value`, at any depth.
fn strings<'a>(out: &mut Vec<&'a str>, value: &'a serde_yaml_ng::Value) {
    use serde_yaml_ng::Value;
    match value {
        Value::String(text) => out.push(text),
        Value::Sequence(values) => values.iter().for_each(|v| strings(out, v)),
        Value::Mapping(map) => map.values().for_each(|v| strings(out, v)),
        Value::Tagged(tagged) => strings(out, &tagged.value),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::OneOrMany::Many;

    const DOC: &str = "\navelor: {id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5}\ndocument: {}\ntopics: [01a077f7-7e89-7263-b36d-ad63c20809e2]\ntitle: Test\ntags: [a, b]\ncustom_key: kept\nvia:\n  remote:\n    account: 01a077f7-7e89-7263-b36d-ad63c20809e2\nemail:\n  to: []";
    const ID: &str = "01a06d07-2b70-708c-9c71-7ddfaa46c0f5";
    const PROJ_ID: &str = "01a077f7-7e89-7263-b36d-ad63c20809e2";

    const MULTI: &str = "avelor:
  id: 01a0c33f-4a20-74d4-bcd3-7cf22e58f379
title: ID Card Renewal
date: 2026-09-21T09:15:00Z
via:
  remote:
    account: 01a0c342-0940-7d5a-b215-6123a44c9144
    remote: [{message-id: \"<abc@example.com>\"}]
document:
  type: contract
email:
  from: \"Alexander Yahnek <alex@example.com>\"
  to: [\"Registration Office <registration@springfield.com>\"]
message:
  threads: [01a0c33f-4a20-7269-bc56-cf275a720bc1]
custom_key: kept
";

    // ------------------------------------------------------------------------
    fn roles(yaml: &str) -> Roles {
        Envelope::parse(yaml).unwrap().roles
    }

    // ------------------------------------------------------------------------
    #[test]
    fn parses_envelope_with_extras_preserved() {
        let env = Envelope::parse(DOC).unwrap();
        let id = Id::parse(ID).unwrap();
        assert_eq!(env.id, Some(id));
        assert_eq!(env.roles.document, Some(Document::default()));
        assert_eq!(
            env.roles.email,
            Some(Email {
                to: Many(vec![]),
                ..Default::default()
            })
        );
        assert_eq!(env.labels, ["a", "b"]);
        let proj_id = Id::parse(PROJ_ID).unwrap();
        assert_eq!(env.topics, [proj_id]);
        let remote = Source::Remote(Remote {
            account: Some(proj_id),
            ..Default::default()
        });
        assert_eq!(env.source.as_ref(), Some(&remote));
        assert_eq!(
            env.extra.get("custom_key").and_then(|v| v.as_str()),
            Some("kept")
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_contacts_id_documents_round_trip_with_their_own_fields() {
        let yaml = format!(
            "title: Maya Yahnek
contact: {{}}
id-documents:
- id: {ID}
  type: passport
  number: C4X9K2L7P
  country: US
  issued: 2017-07-13
  expiry: 2027-07-12
  issued-by: Springfield Passport Agency
  linked-to:
  - {PROJ_ID}
  is-biometric: true
- type: passport
  number: X1
- type: driving-license
  vehicle-categories:
  - B
  - C
"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let documents = env.roles.id_documents.as_ref().unwrap();
        assert_eq!(documents.len(), 3, "two of a kind and another");
        let passport = &documents[0];
        assert_eq!(passport.expiry.unwrap().as_iso8601(), "2027-07-12");
        assert_eq!(
            passport.issued_by.as_deref(),
            Some("Springfield Passport Agency")
        );
        assert_eq!(passport.linked_to.as_slice(), [Id::parse(PROJ_ID).unwrap()]);
        assert_eq!(passport.extra["is-biometric"].as_bool(), Some(true));
        assert!(documents[2].extra.contains_key("vehicle-categories"));
        assert_eq!(env.compose().unwrap(), yaml);
        let text = env.text();
        assert!(text.contains(&"Springfield Passport Agency") && text.contains(&"passport"));
        assert!(!text.contains(&"C4X9K2L7P"), "the number isn't searched");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_classification_is_its_own_else_the_stricter_of_its_kinds_and_the_vaults() {
        let open = Classification::Open;
        let own = Envelope::parse("title: Note\navelor:\n  classification: sealed\n").unwrap();
        assert_eq!(own.classification(&open), Classification::Sealed);
        assert_eq!(
            own.compose().unwrap(),
            "title: Note\navelor:\n  classification: sealed\n"
        );
        let account = Envelope::parse("title: Checking\nbank-account: {}\n").unwrap();
        assert_eq!(account.classification(&open), Classification::Masked);
        let local = Classification::Local;
        assert_eq!(
            account.classification(&local),
            local,
            "the vault\'s, stricter"
        );
        let opened =
            Envelope::parse("title: Checking\nbank-account: {}\navelor: {classification: open}\n")
                .unwrap();
        assert_eq!(opened.classification(&open), Classification::Open);
        let plain = Envelope::parse("title: Note\n").unwrap();
        assert_eq!(
            plain.classification(&Classification::Local),
            Classification::Local
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn compose_round_trips() {
        let env1 = Envelope::parse(DOC).unwrap();
        let recomposed = env1.compose().unwrap();
        let env2 = Envelope::parse(&recomposed).unwrap();
        assert_eq!(env1, env2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn parses_multiple_roles_at_once() {
        let env = Envelope::parse(MULTI).unwrap();
        let r = &env.roles;
        assert_eq!(
            r.document.as_ref().unwrap().doc_type,
            Some(DocType::Contract)
        );
        assert_eq!(
            r.email.as_ref().unwrap().from.as_deref(),
            Some("Alexander Yahnek <alex@example.com>")
        );
        assert_eq!(r.message.as_ref().unwrap().threads.len(), 1);
        assert!(matches!(env.source, Some(Source::Remote(ref rm)) if rm.remote.len() == 1));

        let keys: Vec<_> = env.extra.keys().collect();
        assert_eq!(
            keys,
            ["custom_key"],
            "known blocks must not remain in extra"
        );

        let env2 = Envelope::parse(&env.compose().unwrap()).unwrap();
        assert_eq!(env, env2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_text_is_the_roles_words_and_the_records_strings() {
        let yaml = "avelor:
  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5
title: Title
date: 2026-09-21T09:15:00Z
tags: [label]
via:
  remote:
    account: 01a077f7-7e89-7263-b36d-ad63c20809e2
    remote: [{message-id: \"<abc@example.com>\"}]
email:
  from: \"Alex <alex@example.com>\"
  to: [\"Office <office@example.com>\"]
message:
  sender: '@01a077f7-7e89-7263-b36d-ad63c20809e2'
  recipient: Jane Doe
statement:
  transactions:
    - title: Tyres
      date: 2026-09-01T10:00:00Z
      status: posted
      amount: -89.5
      sender: Garage Miller
list:
  items: [Milk, Bread]
event:
  status: confirmed
  location: Town hall
  tz: Europe/Berlin
plate: AB-123
service:
  - {date: 2026-03-01, note: oil changed, km: 42000}
";
        let envelope = Envelope::parse(yaml).unwrap();
        assert_eq!(
            envelope.text(),
            [
                "Jane Doe",
                "Tyres",
                "Garage Miller",
                "Town hall",
                "Milk",
                "Bread",
                "Alex <alex@example.com>",
                "Office <office@example.com>",
                "AB-123",
                "2026-03-01",
                "oil changed",
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_conversation_and_a_contact_give_their_texts() {
        let yaml = "conversation:
  messages:
    - {id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5, model: some-model, content: The answer}
contact:
  type: person
  called: Janie
  org: City Hall
  role: clerk
  email: [jane@example.com]
  phone: [{value: '+49 30 1234', label: work}]
  iban: DE02 1203
";
        let envelope = Envelope::parse(yaml).unwrap();
        assert_eq!(
            envelope.text(),
            [
                "Janie",
                "City Hall",
                "clerk",
                "jane@example.com",
                "+49 30 1234",
                "work",
                "DE02 1203",
                "The answer"
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_contacts_circle_is_one_of_four() {
        let contact = |circle: &str| Envelope::parse(&format!("contact:\n  circle: {circle}\n"));
        let close = contact("close").unwrap().roles.contact.unwrap();
        assert_eq!(close.circle, Some(Circle::Close));
        assert!(contact("friends").is_err());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_contacts_phone_is_a_text_or_has_a_label() {
        let phones = |yaml: &str| {
            Envelope::parse(&format!("contact:\n  phone: [{yaml}]\n"))
                .map(|envelope| envelope.roles.contact.unwrap().phone)
        };
        let entry = |value: &str, label: Option<&str>| Labeled {
            value: value.into(),
            label: label.map(String::from),
            extra: Extra::new(),
        };
        let both = phones("555-0177, {value: 555-0178, label: work}").unwrap();
        assert_eq!(
            both,
            [entry("555-0177", None), entry("555-0178", Some("work"))]
        );
        let written = serde_yaml_ng::to_string(&both).unwrap();
        assert_eq!(written, "- 555-0177\n- value: 555-0178\n  label: work\n");
        // without a label it is written as the text again
        for label in ["''", "null"] {
            let plain = phones(&format!("{{value: 555-0177, label: {label}}}")).unwrap();
            assert_eq!(plain, [entry("555-0177", None)]);
        }
        let own = phones("{value: 555-0177, my-note: after six}").unwrap();
        let written = serde_yaml_ng::to_string(&own).unwrap();
        assert_eq!(written, "- value: 555-0177\n  my-note: after six\n");
        assert!(phones("{label: work}").is_err());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn derives_type_by_precedence() {
        assert_eq!(roles(MULTI).derived_type(), Some(DocumentType::Email));
        assert_eq!(
            roles("document: {}\nmessage: {}\n").derived_type(),
            Some(DocumentType::Document)
        );
        assert_eq!(
            roles("record: {}\nlist: {}\n").derived_type(),
            Some(DocumentType::List)
        );
        assert_eq!(
            roles("message: {}\n").derived_type(),
            Some(DocumentType::Message)
        );
        assert_eq!(
            roles("bank-account: {}\n").derived_type(),
            Some(DocumentType::BankAccount)
        );
        assert_eq!(
            roles("recurring-payment: {}\n").derived_type(),
            Some(DocumentType::RecurringPayment)
        );
        assert_eq!(
            roles("document: {}\nrecurring-payment: {}\n").derived_type(),
            Some(DocumentType::Document)
        );
        assert_eq!(roles("title: plain\n").derived_type(), None);
        assert!(roles("title: plain\n").is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn type_ids_are_three_letters() {
        assert_eq!(DocumentType::Thread.type_id(), "thd");
        assert_eq!(DocumentType::Conversation.type_id(), "cvn");
        assert_eq!(DocumentType::BankAccount.to_string(), "bank-account");
        assert_eq!(DocumentType::RecurringPayment.type_id(), "rcp");
        assert_eq!(
            DocumentType::RecurringPayment.to_string(),
            "recurring-payment"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_recurring_payment_and_its_transaction_round_trip() {
        let yaml = format!(
            "title: StreamFlix\nrecurring-payment:\n  account: {ID}\n  party: StreamFlix Inc.\n  schedule:\n  - RRULE:FREQ=MONTHLY;BYMONTHDAY=28\n  from: 2026-08-28\n  amounts:\n  - from: 2026-08-28\n    amount: -15.99\n  vary: 0.5\n  category: subscriptions\n"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let recurring = env.roles.recurring_payment.as_ref().unwrap();
        assert_eq!(recurring.schedule, ["RRULE:FREQ=MONTHLY;BYMONTHDAY=28"]);
        assert_eq!(recurring.amounts[0].amount, -15.99);
        assert!(env.extra.is_empty(), "the role left in extra");
        assert_eq!(env.text(), ["StreamFlix Inc.", "subscriptions"]);
        assert_eq!(env.compose().unwrap(), yaml);

        let transaction = format!(
            "statement:\n  transactions:\n  - amount: -15.99\n    recurring-payment: {ID}\n"
        );
        let env = Envelope::parse(&transaction).unwrap();
        let item = &env.roles.statement.as_ref().unwrap().transactions[0];
        assert_eq!(
            item.recurring_payment.map(|id| id.to_string()),
            Some(ID.to_string())
        );
        assert_eq!(env.compose().unwrap(), transaction);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn sources_round_trip() {
        let cases = [
            "via: created\n",
            "via: file\n",
            "via: ai\n",
            "via:\n  scan:\n    origin: scan.jpg\n",
            "via:\n  web:\n    url: https://example.com\n",
            "via:\n  import:\n    origin: export.csv\n",
            "via:\n  remote:\n    account: 01a077f7-7e89-7263-b36d-ad63c20809e2\n",
        ];
        for yaml in cases {
            let env = Envelope::parse(yaml).unwrap();
            assert!(env.source.is_some(), "source not parsed: {yaml}");
            assert!(env.extra.is_empty(), "source left in extra: {yaml}");
            assert_eq!(env.compose().unwrap(), yaml);
        }
        for (yaml, short) in [
            ("via: {created: {}}\n", "via: created\n"),
            ("via:\n  file:\n", "via: file\n"),
            ("via: web\n", "via: web\n"),
        ] {
            let env = Envelope::parse(yaml).unwrap();
            assert_eq!(env.compose().unwrap(), short, "{yaml}");
        }
        assert_eq!(Envelope::parse("title: x\n").unwrap().source, None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_via_names_a_source() {
        let kept = "created: 2024-05-01\nfile: {}\nweb: https://example.com\n";
        let env = Envelope::parse(kept).unwrap();
        assert_eq!(env.source, None);
        assert_eq!(env.compose().unwrap(), kept, "keys of the user's own");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_list_reads_from_one_item_and_is_written_as_one() {
        let one = format!(
            "topics: {ID}\nmessage:\n  threads: {ID}\ncontact:\n  email: a@example.com\n  phone:\n    value: '1'\n    label: work\n  address: Main St 1\nlist:\n  items: Milk\n"
        );
        let env = Envelope::parse(&one).unwrap();
        assert_eq!(env.topics, [Id::parse(ID).unwrap()]);
        let contact = env.roles.contact.as_ref().unwrap();
        assert_eq!(contact.phone[0].label.as_deref(), Some("work"));
        assert_eq!(env.compose().unwrap(), one);

        let listed = format!("topics: [{ID}]\nlist: {{items: [Milk]}}\ntags: home\n");
        let written = Envelope::parse(&listed).unwrap().compose().unwrap();
        let short = format!("tags:\n- home\ntopics: {ID}\nlist:\n  items: Milk\n");
        assert_eq!(written, short, "tags stay a list");
        let two = format!("topics:\n- {ID}\n- {PROJ_ID}\n");
        assert_eq!(Envelope::parse(&two).unwrap().compose().unwrap(), two);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_own_block_comes_last_and_keeps_its_keys() {
        let yaml = format!(
            "title: T\ncustom: 1\nvia: created\navelor:\n  id: {ID}\n  classification: local\n  rename: false\n  starred: true\n  archived: true\n  later: 3\n"
        );
        let env = Envelope::parse(&yaml).unwrap();
        assert_eq!((env.rename, env.starred), (Some(false), Some(true)));
        assert_eq!(env.compose().unwrap(), yaml);
        let flat = "id: 42\nstarred: x\nclassification: mine\n";
        let env = Envelope::parse(flat).unwrap();
        assert!(env.id.is_none() && env.starred.is_none() && env.classification.is_none());
        assert_eq!(env.extra.len(), 3, "outside the block they are the user's");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_source_block_that_doesnt_fit_breaks_the_frontmatter() {
        let cases = [
            "scan: {watch: 3}",
            "remote: {account: nope}",
            "web: {url: [a, b]}",
        ];
        for yaml in cases {
            let via = format!("via:\n  {yaml}\n");
            let err = Envelope::parse(&via).unwrap_err().to_string();
            let name = yaml.split(':').next().unwrap();
            assert!(err.contains(name), "{yaml}: {err}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn who_made_an_entity_is_the_last_of_its_source() {
        let by = format!("    by: '@{ID}'\n");
        let cases = [
            "created:\n",
            "file:\n",
            "ai:\n",
            "scan:\n    origin: scan.jpg\n",
            "web:\n    url: https://example.com\n",
            "import:\n    origin: export.csv\n",
            "remote:\n    account: 01a077f7-7e89-7263-b36d-ad63c20809e2\n",
        ];
        for yaml in cases {
            let yaml = format!("via:\n  {yaml}{by}");
            let mut env = Envelope::parse(&yaml).unwrap();
            let source = env.source.as_mut().unwrap();
            assert_eq!(source.by(), Some(&ContactRef::Id(Id::parse(ID).unwrap())));
            assert_eq!(env.compose().unwrap(), yaml);

            let source = env.source.as_mut().unwrap();
            source.set_by(Some(ContactRef::parse("Maya")));
            let composed = env.compose().unwrap();
            assert_eq!(composed, yaml.replace(&format!("'@{ID}'"), "Maya"));
            env.source.as_mut().unwrap().set_by(None);
            assert!(!env.compose().unwrap().contains("by"), "{yaml}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_by_that_isnt_a_text_leaves_its_source() {
        for by in ["3", "[a, b]", "{id: x}", "null", "true"] {
            let yaml = format!("via:\n  remote:\n    account: {ID}\n    by: {by}\n");
            let env = Envelope::parse(&yaml).unwrap();
            let Some(Source::Remote(remote)) = &env.source else {
                panic!("the source is gone with {by}");
            };
            assert_eq!(
                (remote.account, &remote.by),
                (Some(Id::parse(ID).unwrap()), &None)
            );
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_keys_of_a_role_the_app_doesnt_know_stay() {
        let roles = [
            "topic",
            "thread",
            "calendar",
            "task-list",
            "bank-account",
            "document",
            "message",
            "statement",
            "recurring-payment",
            "event",
            "task",
            "contact",
            "record",
            "list",
            "email",
            "conversation",
        ];
        for role in roles {
            let yaml = format!("{role}:\n  by-hand:\n  - 1\n  - x: y\n");
            let env = Envelope::parse(&yaml).unwrap();
            assert!(env.extra.is_empty(), "{role} left in extra");
            assert_eq!(env.compose().unwrap(), yaml);
            assert_eq!(Envelope::parse(&yaml).unwrap(), env);
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_message_block_with_a_key_of_its_own_isnt_empty() {
        let env = Envelope::parse("message:\n  by-hand: 1\n").unwrap();
        assert!(!env.roles.message.unwrap().is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_keys_of_a_source_the_app_doesnt_know_stay() {
        let cases = [
            "created:\n    by-hand: true\n",
            "file:\n    inbox: 3\n",
            "ai:\n    tool: x\n",
            "scan:\n    origin: scan.jpg\n    scanner: flatbed\n",
            "web:\n    url: https://example.com\n    fetched: 2027-01-02\n",
            "import:\n    origin: export.csv\n    bank: Sparkasse\n",
            "remote:\n    account: 01a077f7-7e89-7263-b36d-ad63c20809e2\n    server: x\n",
        ];
        for yaml in cases {
            let yaml = format!("via:\n  {yaml}");
            let env = Envelope::parse(&yaml).unwrap();
            assert_eq!(env.compose().unwrap(), yaml);
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_messages_suggestions_round_trip() {
        let yaml = format!(
            "conversation:\n  messages:\n  - id: {ID}\n    model: m\n    content: Pay by Friday.\n    suggestions: [Is the amount right?, When is it due?]\n  active: {ID}\n"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let message = &env.roles.conversation.as_ref().unwrap().messages[0];
        assert_eq!(
            message.suggestions,
            ["Is the amount right?", "When is it due?"]
        );
        assert_eq!(Envelope::parse(&env.compose().unwrap()).unwrap(), env);

        let plain = "conversation:\n  messages:\n  - content: Hi\n";
        let composed = Envelope::parse(plain).unwrap().compose().unwrap();
        assert!(!composed.contains("suggestions"), "{composed}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_messages_proposals_round_trip() {
        let yaml = format!(
            "conversation:\n  messages:\n  - model: m\n    proposals:\n    - id: {ID}\n      title: Pay the bill\n      why: Please pay by Friday.\n      task:\n        status: todo\n        due: 2026-11-20\n"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let message = &env.roles.conversation.as_ref().unwrap().messages[0];
        let proposal = &message.proposals[0];
        assert_eq!(proposal.title, "Pay the bill");
        assert_eq!(proposal.task.due.unwrap().as_iso8601(), "2026-11-20");
        assert_eq!(env.compose().unwrap(), yaml);
        assert!(env.text().is_empty(), "a search doesn't read them");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn remote_properties_are_read_and_set() {
        let yaml = "via:\n  remote:\n    account: 01a077f7-7e89-7263-b36d-ad63c20809e2\n    remote: [{event-id: abc}, {etag: '\"1\"'}, {other: [1, 2]}]\n";
        let Some(Source::Remote(mut remote)) = Envelope::parse(yaml).unwrap().source else {
            panic!("no remote source");
        };
        assert_eq!(remote.get("event-id"), Some("abc"));
        assert_eq!(remote.get("missing"), None);

        remote.set("etag", "\"2\"");
        remote.set("snapshot", "00ff");
        assert_eq!(remote.get("etag"), Some("\"2\""));
        assert_eq!(remote.values("etag").count(), 1, "replaced, not appended");
        assert_eq!(remote.get("snapshot"), Some("00ff"));
        assert_eq!(remote.remote.len(), 4, "unknown properties are kept");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_property_belongs_to_the_group_of_the_key_before_it() {
        let yaml =
            "via:\n  remote:\n    remote: [{resource-name: a}, {etag: '1'}, {resource-name: b}]\n";
        let Some(Source::Remote(mut remote)) = Envelope::parse(yaml).unwrap().source else {
            panic!("no remote source");
        };
        let groups = |r: &Remote| {
            let groups = r.groups("resource-name", "etag");
            groups
                .into_iter()
                .map(|(k, v)| format!("{k}={}", v.unwrap_or("-")))
                .collect::<Vec<_>>()
        };
        assert_eq!(groups(&remote), ["a=1", "b=-"]);

        remote.set_in_group("resource-name", "b", "etag", Some("2"));
        remote.set_in_group("resource-name", "a", "etag", Some("3"));
        remote.set_in_group("resource-name", "c", "etag", Some("4"));
        assert_eq!(groups(&remote), ["a=3", "b=2", "c=4"]);
        remote.set_in_group("resource-name", "a", "etag", None);
        assert_eq!(groups(&remote), ["a=-", "b=2", "c=4"]);
        assert_eq!(remote.remote.len(), 5);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_links_are_a_top_level_field() {
        let yaml = format!("tags:\n- a\nlinked-to: {ID}\ntask:\n  status: todo\n");
        let env = Envelope::parse(&yaml).unwrap();
        let several = format!("linked-to:\n- {ID}\n- {PROJ_ID}\n");
        let read = Envelope::parse(&several).unwrap();
        assert_eq!(read.linked_to.len(), 2);
        assert_eq!(read.compose().unwrap(), several);
        assert_eq!(env.linked_to, [Id::parse(ID).unwrap()]);
        assert!(env.extra.is_empty());
        assert_eq!(env.compose().unwrap(), yaml);

        // An attachment names its email in its block, which is no link.
        let attached =
            format!("document:\n  type: bill\n  attached-to: {ID}\n  original:\n    file: a.pdf\n");
        let env = Envelope::parse(&attached).unwrap();
        let document = env.roles.document.as_ref().unwrap();
        assert_eq!(document.attached_to, Some(Id::parse(ID).unwrap()));
        assert!(env.linked_to.is_empty());
        assert_eq!(env.compose().unwrap(), attached);

        // Only the top level is read; in a role block it is a key the app
        // doesn't know.
        let other = format!("task:\n  status: todo\n  linked-to: {ID}\n");
        let env = Envelope::parse(&other).unwrap();
        assert!(env.linked_to.is_empty());
        assert_eq!(env.compose().unwrap(), other);
    }

    // ------------------------------------------------------------------------
    /// Puts a key of the user's own into each map under `value`, its value
    /// the map's `path`; a map of names (`placeholders`) takes none itself.
    fn add_own_keys(value: &mut Value, path: &str, added: &mut Vec<String>) {
        match value {
            Value::Mapping(map) => {
                for (key, inner) in map.iter_mut() {
                    let key = key.as_str().unwrap();
                    add_own_keys(inner, &format!("{path}.{key}"), added);
                }
                if !path.ends_with(".placeholders") {
                    map.insert("my-note".into(), path.into());
                    added.push(path.to_string());
                }
            }
            Value::Sequence(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    add_own_keys(item, &format!("{path}[{i}]"), added);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_key_of_the_users_own_stays_in_every_block() {
        let date = "2026-12-01";
        let roles = format!(
            "topic:
  ended: {{on: {date}}}
  facts: {{days: {{from: {date}}}}}
  documents: [{{name: quotes}}]
  payments: [{{name: payout}}]
  afterwards: [{{title: The warranty ends}}]
  lanes: [{{name: Work, spans: [{{from: {date}, to: {date}}}]}}]
  sketch: {{window: {{from: {date}}}, stops: [{{place: Rome}}], back: {{by: train}}}}
thread: {{}}
calendar: {{}}
bank-account: {{}}
document: {{original: {{file: a.pdf}}}}
message: {{}}
statement: {{transactions: [{{memo: Pizza}}]}}
recurring-payment: {{amounts: [{{from: {date}, amount: 5}}]}}
event: {{exceptions: [{{original: {date}}}]}}
task: {{}}
contact: {{}}
id-documents: [{{type: passport}}]
record: {{}}
list: {{}}
email: {{}}
conversation:
  messages: [{{content: Hi, proposals: [{{id: {ID}, title: Pay, task: {{due: {date}}}}}]}}]
  placeholders: {{iban: {{entity: {ID}, path: bank-account.iban}}}}
"
        );
        let sources = ["created", "file", "remote", "scan", "web", "ai", "import"];
        let sources = sources.map(|source| format!("{source}: {{}}\n"));
        for yaml in sources.iter().chain([&roles]) {
            let mut value: Value = serde_yaml_ng::from_str(yaml).unwrap();
            let mut added = Vec::new();
            add_own_keys(&mut value, "", &mut added);
            let written = serde_yaml_ng::to_string(&value).unwrap();
            let env = Envelope::parse(&written).unwrap();
            let composed: Value = serde_yaml_ng::from_str(&env.compose().unwrap()).unwrap();
            let mut kept = Vec::new();
            own_keys(&composed, &mut kept);
            added.retain(|path| !kept.contains(path));
            assert!(added.is_empty(), "lost in {added:?}");
        }
    }

    // ------------------------------------------------------------------------
    /// The values `add_own_keys` gave the keys still under `value`.
    fn own_keys(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Mapping(map) => {
                found.extend(
                    map.get("my-note")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                );
                map.values().for_each(|inner| own_keys(inner, found));
            }
            Value::Sequence(items) => items.iter().for_each(|item| own_keys(item, found)),
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn every_block_has_room_for_keys_of_the_users_own() {
        // A new type without `extra` would lose them with the next save.
        let source = include_str!("envelope.rs");
        let types = source.split("\nmod tests").next().unwrap();
        let types = types.split("\npub struct ").skip(1);
        let without: Vec<&str> = types
            .filter_map(|rest| rest.split_once("\n}"))
            .filter(|(fields, _)| !fields.contains("pub extra: Extra"))
            .map(|(fields, _)| fields.split([' ', '<']).next().unwrap())
            .collect();
        // What `Roles` doesn't know is the envelope's.
        assert_eq!(without, ["Roles"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topics_blueprint_round_trips_with_unknown_keys() {
        let yaml = format!(
            "title: Bad 2027
topic:
  blueprint: renovation
  owner:
  - '@{PROJ_ID}'
  - Oma
  ended:
    on: 2027-09-30
    as: abandoned
    why: kept
  facts:
    budget: 15000
    days:
      from: 2027-07-08
      to: 2027-07-18
    where: Neue Str. 2, Hamburg
  documents:
  - name: quotes
    type: quote
    several: true
    by:
    - {ID}
    hint: kept
  - name: handover report
    within: 90d
    after: handover
  payments:
  - name: payout
    amount: 1150.0
    from: '@{PROJ_ID}'
    due: 2027-06-30
    for: {ID}
    note: kept
  checks:
  - documents
  - budget
  afterwards:
  - title: The tiler's warranty ends
    due: handover + 5y
    labels: kept
  labels:
  - bathroom
  sketch:
    window:
      from: 2028-08-01
      to: 2028-08-31
    nights: 4-5
    stops:
    - place: Hamburg
      nights: ~6
      note: at Oma's
      by: flight
      overnight: true
      hint: kept
    - place: Isle Royale
      nights: 2-3
      by:
      - car
      - ferry
    - place: Duluth
      nights: 1
    back:
      by: train
  lanes:
  - name: Lisa · school
    calendar: {ID}
    counts: only
  - event: {ID}
    counts: cant
  - name: Oma
    spans:
    - from: 2028-08-14
      to: 2028-08-20
      counts: cant
      note: away
      hint: kept
    - from: 2028-08-11
      to: 2028-08-11
      counts: reason
  phase: kept
"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let topic = env.roles.topic.as_ref().unwrap();
        assert_eq!(topic.blueprint.as_deref(), Some("renovation"));
        let owner = [
            ContactRef::Id(Id::parse(PROJ_ID).unwrap()),
            ContactRef::Name("Oma".into()),
        ];
        assert_eq!(topic.owner, owner);
        let ended = topic.ended.as_ref().unwrap();
        assert_eq!(ended.on.unwrap().as_iso8601(), "2027-09-30");
        assert_eq!(ended.how.as_deref(), Some("abandoned"));
        assert!(ended.extra.contains_key("why"));
        assert_eq!(topic.facts["budget"].as_u64(), Some(15000));
        assert_eq!(
            topic.documents[0].doc_type,
            Some(DocType::Other("quote".into()))
        );
        assert!(topic.documents[0].several);
        assert_eq!(topic.documents[0].by, [Id::parse(ID).unwrap()]);
        assert_eq!(topic.payments[0].for_entity, Some(Id::parse(ID).unwrap()));
        assert_eq!(topic.checks, ["documents", "budget"]);
        assert_eq!(topic.afterwards[0].due.as_deref(), Some("handover + 5y"));
        let sketch = topic.sketch.as_ref().unwrap();
        let window = sketch.window.as_ref().unwrap();
        assert_eq!(window.to.unwrap().as_iso8601(), "2028-08-31");
        assert_eq!(sketch.nights, Some(Nights::Text("4-5".into())));
        let stops = &sketch.stops;
        assert_eq!(stops[0].nights, Some(Nights::Text("~6".into())));
        assert!(stops[0].overnight && stops[0].extra.contains_key("hint"));
        assert_eq!(stops[1].by.as_slice(), ["car", "ferry"]);
        assert_eq!(stops[2].nights, Some(Nights::Count(1)));
        assert_eq!(sketch.back.as_ref().unwrap().by.as_slice(), ["train"]);
        let lanes = &topic.lanes;
        assert_eq!(lanes[0].calendar, Some(Id::parse(ID).unwrap()));
        assert_eq!(lanes[0].counts.as_deref(), Some("only"));
        assert_eq!(lanes[1].event, Some(Id::parse(ID).unwrap()));
        let span = &lanes[2].spans[0];
        assert_eq!(span.to.unwrap().as_iso8601(), "2028-08-20");
        assert_eq!(span.note.as_deref(), Some("away"));
        assert!(span.extra.contains_key("hint"));
        assert!(topic.extra.contains_key("phase"));
        assert!(topic.documents[0].extra.contains_key("hint"));
        assert!(topic.payments[0].extra.contains_key("note"));
        assert!(topic.afterwards[0].extra.contains_key("labels"));
        assert!(env.extra.is_empty(), "the block left in extra");
        assert_eq!(env.compose().unwrap(), yaml);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topic_without_a_blueprint_stays_empty() {
        let env = Envelope::parse("title: P\ntopic: {}\n").unwrap();
        assert_eq!(env.roles.topic, Some(Topic::default()));
        assert_eq!(env.compose().unwrap(), "title: P\ntopic: {}\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topics_one_owner_may_stand_alone() {
        let env = Envelope::parse("title: P\ntopic:\n  owner: Oma\n").unwrap();
        let owner = env.roles.topic.unwrap().owner;
        assert_eq!(owner, [ContactRef::Name("Oma".into())]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_trip_event_and_a_work_calendar_round_trip() {
        let yaml = format!(
            "event:
  calendar: {ID}
  status: tentative
  start: 2027-07-08T23:05:00Z
  end: 2027-07-09T12:20:00Z
  tz: America/Chicago
  end-tz: Europe/Berlin
  type: journey
  by: flight
  from: ORD
  to: HAM
  booking: X7K2PL
"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let event = env.roles.event.as_ref().unwrap();
        assert_eq!(event.end_tz.as_deref(), Some("Europe/Berlin"));
        assert_eq!(
            (event.event_type.as_deref(), event.by.as_deref()),
            (Some("journey"), Some("flight"))
        );
        assert_eq!(event.booking.as_deref(), Some("X7K2PL"));
        assert!(env.extra.is_empty());
        assert_eq!(env.compose().unwrap(), yaml);

        let yaml = format!(
            "calendar:
  work-of: '@{ID}'
"
        );
        let env = Envelope::parse(&yaml).unwrap();
        let calendar = env.roles.calendar.as_ref().unwrap();
        assert_eq!(
            calendar.work_of,
            Some(ContactRef::Id(Id::parse(ID).unwrap()))
        );
        assert_eq!(env.compose().unwrap(), yaml);
        let day = "event:
  start: 2027-07-08
  end: 2027-07-19
  work: off
";
        assert_eq!(Envelope::parse(day).unwrap().compose().unwrap(), day);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn recurring_event_round_trip() {
        let yaml = "event:
  start: 2026-10-05T08:00:00Z
  end: 2026-10-05T09:00:00Z
  tz: Europe/Berlin
  schedule: ['RRULE:FREQ=WEEKLY;BYDAY=MO']
";
        let env = Envelope::parse(yaml).unwrap();
        let event = env.roles.event.as_ref().unwrap();
        assert_eq!(event.tz.as_deref(), Some("Europe/Berlin"));
        assert_eq!(event.schedule, ["RRULE:FREQ=WEEKLY;BYDAY=MO"]);
        assert!(env.extra.is_empty());
        assert_eq!(Envelope::parse(&env.compose().unwrap()).unwrap(), env);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn event_exceptions_round_trip() {
        let yaml = "event:
  start: 2026-10-05T08:00:00Z
  schedule:
  - RRULE:FREQ=WEEKLY;BYDAY=MO
  exceptions:
  - original: 2026-10-12T08:00:00Z
    start: 2026-10-13T09:00:00Z
    end: 2026-10-13T10:00:00Z
  - original: 2026-10-19T08:00:00Z
    status: cancelled
  - original: 2026-10-26T08:00:00Z
    title: Retro
    location: Room 2
";
        let env = Envelope::parse(yaml).unwrap();
        let exceptions = &env.roles.event.as_ref().unwrap().exceptions;
        assert_eq!(exceptions.len(), 3);
        assert_eq!(exceptions[1].status.as_deref(), Some("cancelled"));
        assert_eq!(exceptions[2].start, None);
        assert_eq!(exceptions[2].title.as_deref(), Some("Retro"));
        assert!(env.extra.is_empty());
        assert_eq!(env.compose().unwrap(), yaml);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn parses_conversation_tree() {
        let yaml = "conversation:
  active: 01a0c36d-5730-70b5-8f32-ec65cc4c3bb0
  messages:
    - id: 01a0c36d-37f0-7254-8ff5-db84b32e57d8
      sender: Alex
      date: 2026-09-21T10:05:10Z
      content: Hi
    - id: 01a0c36d-5730-70b5-8f32-ec65cc4c3bb0
      parent: 01a0c36d-37f0-7254-8ff5-db84b32e57d8
      sender: AI Assistant
      content: |-
        Hello

        there
";
        let conv = roles(yaml).conversation.unwrap();
        assert_eq!(conv.messages.len(), 2);
        assert_eq!(conv.messages[1].parent, conv.messages[0].id);
        assert_eq!(conv.active, conv.messages[1].id);
        assert_eq!(conv.messages[1].content.as_deref(), Some("Hello\n\nthere"));
        assert_eq!(conv.messages[1].model, None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ai_replies_name_their_model_and_account() {
        let yaml = "conversation:
  active: 01a0c36d-5730-70b5-8f32-ec65cc4c3bb0
  messages:
  - id: 01a0c36d-37f0-7254-8ff5-db84b32e57d8
    date: 2026-09-21T10:05:10Z
    content: Hi
  - id: 01a0c36d-5730-70b5-8f32-ec65cc4c3bb0
    parent: 01a0c36d-37f0-7254-8ff5-db84b32e57d8
    model: gpt-5-mini
    account: 01a0c342-0940-7d5a-b215-6123a44c9144
    date: 2026-09-21T10:05:12Z
    content: Hello
";
        let env = Envelope::parse(yaml).unwrap();
        let conv = env.roles.conversation.as_ref().unwrap();
        assert_eq!(conv.messages[0].model, None);
        assert_eq!(conv.messages[0].sender, None);
        assert_eq!(conv.messages[1].model.as_deref(), Some("gpt-5-mini"));
        assert_eq!(
            conv.messages[1].account,
            Some(Id::parse("01a0c342-0940-7d5a-b215-6123a44c9144").unwrap())
        );
        let composed = env.compose().unwrap();
        assert!(composed.contains("model: gpt-5-mini"), "{composed}");
        assert_eq!(Envelope::parse(&composed).unwrap(), env);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_transaction_names_its_day_cents_and_other_side() {
        let shop = ContactRef::Name("Shop".into());
        let me = ContactRef::Name("Me".into());
        let out = Transaction {
            date: Some(DateTime::from_iso8601("2026-12-01").unwrap()),
            status: Some("pending".into()),
            amount: Some(-12.34),
            sender: Some(me.clone()),
            receiver: Some(shop.clone()),
            ..Transaction::default()
        };
        assert!(out.is_pending());
        assert_eq!(out.day(), Some(Date::from_ymd(2026, 12, 1).unwrap()));
        assert_eq!(out.cents(), Some(-1234));
        assert_eq!(out.party(), Some(&shop));
        let back = Transaction {
            amount: Some(20.0),
            sender: Some(shop.clone()),
            receiver: Some(me),
            ..Transaction::default()
        };
        assert!(!back.is_pending());
        assert_eq!(back.party(), Some(&shop));
        assert_eq!(Transaction::default().cents(), None);
    }
}
