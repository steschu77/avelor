//! One change to entities (`api.md#structure`'s `edit_entities`): what any
//! entity has (its title, star, place in the archive, labels, link and
//! topics), a document's type, one of a task's fields, an event's fields,
//! a calendar's, a topic's end, an entity's own fields by path
//! (`Change::Fields`), or its date.
//! [`Index::edit_entities`] writes it to every entity named that can take
//! it.
//!
//! [`Index::edit_entities`]: crate::vault::Index::edit_entities

use std::collections::BTreeMap;

use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_utils::patch::present;
use av_utils::text::unique_trimmed;
use serde::Deserialize;
use serde_yaml_ng::Value;

use crate::document::Document;
use crate::envelope::{DocumentType, Ended, Event, Source};
use crate::schedule::is_schedule;
use crate::schema::remote::TASK_ID;
#[cfg(test)]
use crate::shared::Classification;
use crate::shared::{ContactRef, DocType};

// ----------------------------------------------------------------------------
/// What part of a trip an event is (vault.md#event).
const TYPES: [&str; 4] = ["journey", "stay", "activity", "layover"];
/// An event's status as the app sets it: booked, or planned.
const STATUSES: [&str; 2] = ["confirmed", "tentative"];

// ----------------------------------------------------------------------------
/// The change, as the page sends it: `{"title": …}`, `{"starred": …}`,
/// `{"archived": …}`, `{"labels": […]}`, `{"link": …}`, `{"topic":
/// {"join" | "leave": …}}`, `{"type": …}`, `{"task":
/// {"status" | "due" | "assignee" | "list": …}}`, `{"event": {…}}`, `{"calendar":
/// {"work-of": …}}`, `{"ended": {"on": …, "as": …}}`, `{"fields":
/// {path: …}}` or `{"date": …}`. A null, false or empty value removes the
/// key; what can't be written at all is refused by [`Change::check`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Title(String),
    Starred(bool),
    Archived(bool),
    /// All the labels: each trimmed, empty ones and repeats dropped.
    Labels(Vec<String>),
    /// The `linked-to`: another entity of the vault.
    Link(Link),
    Topic(Membership),
    /// A document's type (vault.md#document).
    #[serde(rename = "type")]
    DocType(Option<String>),
    /// One of a task's fields (vault.md#task).
    Task(TaskChange),
    /// An event's fields (vault.md#event).
    Event(Box<EventChange>),
    /// A calendar's fields (vault.md#calendar).
    Calendar(CalendarChange),
    /// A topic's end (vault.md#topic), which archives it; none takes it back,
    /// out of the archive too.
    Ended(Option<Ended>),
    /// An entity's own fields by path (`Document::with_fields`).
    Fields(BTreeMap<String, Value>),
    /// An entity's date (vault.md#metadata), not an event's: its date is
    /// its start.
    Date(DateTime),
}

// ----------------------------------------------------------------------------
/// A link to an entity of the vault added or removed.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Add(Id),
    Remove(Id),
}

impl Link {
    // ------------------------------------------------------------------------
    /// Apply it to `links`, each of which is there once.
    pub(crate) fn apply(self, links: &mut Vec<Id>) {
        match self {
            Link::Add(to) if links.contains(&to) => (),
            Link::Add(to) => links.push(to),
            Link::Remove(to) => links.retain(|id| *id != to),
        }
    }
}

// ----------------------------------------------------------------------------
/// Joining or leaving a topic of the vault.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Membership {
    Join(Id),
    Leave(Id),
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskChange {
    /// `done` also writes when it was marked done.
    Status(String),
    Due(Option<DateTime>),
    /// A contact of the vault (`@<uuid>`) or a name.
    Assignee(Option<String>),
    /// A task list of the vault, for a task Google doesn't have yet
    /// ([`Change::fits`]).
    List(Option<Id>),
}

// ----------------------------------------------------------------------------
/// An event's fields to change, by the block's own keys: each one given is
/// set, or removed by null or empty text; the others stay. A time comes
/// with its zone (a flight's Leaves, `start` and `tz`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct EventChange {
    #[serde(rename = "type", default, deserialize_with = "present")]
    pub event_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub by: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub from: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub to: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub place: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub booking: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub work: Option<Option<String>>,
    /// Also the entity's `date`; it can't be removed.
    #[serde(default, deserialize_with = "present")]
    pub start: Option<Option<DateTime>>,
    #[serde(default, deserialize_with = "present")]
    pub end: Option<Option<DateTime>>,
    #[serde(default, deserialize_with = "present")]
    pub tz: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub end_tz: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub location: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub status: Option<Option<String>>,
    /// A recurring event's RFC 5545 lines; empty or null makes it a single
    /// event.
    #[serde(default, deserialize_with = "present")]
    pub schedule: Option<Option<Vec<String>>>,
    /// Another calendar entity of the vault; none only for an event that
    /// didn't come from one or go to one yet ([`Change::fits`]).
    #[serde(default, deserialize_with = "present")]
    pub calendar: Option<Option<Id>>,
}

// ----------------------------------------------------------------------------
/// A calendar's fields to change: whose work calendar it is, a contact of
/// the vault (`@<uuid>`) or a name.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct CalendarChange {
    #[serde(default, deserialize_with = "present")]
    pub work_of: Option<Option<String>>,
}

impl EventChange {
    // ------------------------------------------------------------------------
    /// A status the app doesn't set, a type that isn't one, no start, or a
    /// schedule that isn't one (`is_schedule`).
    fn check(&self) -> Result<()> {
        let invalid = |arg: &str| Err(Error::InvalidArgument { arg: arg.into() });
        let outside = |field: &Option<Option<String>>, values: &[&str]| {
            given(field).is_some_and(|value| !values.contains(&value))
        };
        if outside(&self.status, &STATUSES) {
            return invalid("status");
        }
        if outside(&self.event_type, &TYPES) {
            return invalid("type");
        }
        if self.start == Some(None) {
            return invalid("start");
        }
        if let Some(Some(lines)) = &self.schedule
            && !lines.is_empty()
            && !is_schedule(lines)
        {
            return invalid("schedule");
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    fn apply(&self, event: &mut Event) {
        let texts = [
            (&mut event.event_type, &self.event_type),
            (&mut event.by, &self.by),
            (&mut event.from, &self.from),
            (&mut event.to, &self.to),
            (&mut event.place, &self.place),
            (&mut event.booking, &self.booking),
            (&mut event.work, &self.work),
            (&mut event.tz, &self.tz),
            (&mut event.end_tz, &self.end_tz),
            (&mut event.location, &self.location),
            (&mut event.status, &self.status),
        ];
        for (field, change) in texts {
            if let Some(value) = change {
                *field = text(value).map(str::to_string);
            }
        }
        if let Some(start) = self.start {
            event.start = start;
        }
        if let Some(end) = self.end {
            event.end = end;
        }
        if let Some(schedule) = &self.schedule {
            event.schedule = schedule.clone().unwrap_or_default();
        }
        if let Some(calendar) = self.calendar {
            event.calendar = calendar;
        }
    }
}

impl Change {
    // ------------------------------------------------------------------------
    /// Whether the change can be written at all: a task's status can't be
    /// empty; an event's status is `confirmed` or `tentative`, its type
    /// one of a trip's, and its start stays; a topic's end has its day and
    /// how it ended.
    pub fn check(&self) -> Result<()> {
        match self {
            Change::Task(TaskChange::Status(status)) if status.trim().is_empty() => {
                Err(Error::InvalidArgument {
                    arg: "status".into(),
                })
            }
            Change::Event(event) => event.check(),
            Change::Ended(Some(ended)) if ended.on.is_none() || text(&ended.how).is_none() => {
                Err(Error::InvalidArgument {
                    arg: "ended".into(),
                })
            }
            Change::Fields(fields) if fields.is_empty() => Err(Error::InvalidArgument {
                arg: "fields".into(),
            }),
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `doc` can take the change:
    /// - a title, a star, the archive, labels, a topic: any entity;
    /// - a link: any entity but the one it names;
    /// - a type: a document or a mail;
    /// - a task's field: a task; its list only while the task isn't one of
    ///   Google's (`task-id`);
    /// - an event's: an event whose times stay in order (`in_order`; moving a
    ///   recurring event moves all its occurrences), a timed schedule given
    ///   with a zone, and a synced event kept in a calendar;
    /// - a calendar's: a calendar; an end: a topic;
    /// - its own fields: an entity they leave readable, its core as it was;
    /// - a date: anything but an event.
    pub(crate) fn fits(&self, doc: &Document) -> bool {
        let kind = doc.kind();
        match self {
            Change::Title(_)
            | Change::Starred(_)
            | Change::Archived(_)
            | Change::Labels(_)
            | Change::Topic(_) => true,
            Change::Link(link) => *link != Link::Add(doc.id()),
            Change::DocType(_) => kind == DocumentType::Document || kind == DocumentType::Email,
            Change::Task(TaskChange::List(_)) => {
                let synced = match doc.source() {
                    Some(Source::Remote(remote)) => remote.get(TASK_ID).is_some(),
                    _ => false,
                };
                kind == DocumentType::Task && !synced
            }
            Change::Task(_) => kind == DocumentType::Task,
            Change::Event(change) => {
                let mut event = doc.roles().event.clone().unwrap_or_default();
                change.apply(&mut event);
                // a timed schedule repeats in its zone
                let timed = event.start.is_some_and(|s| s.time.is_some());
                let zoneless = change.schedule.is_some()
                    && timed
                    && !event.schedule.is_empty()
                    && event.tz.is_none();
                let synced = matches!(doc.source(), Some(Source::Remote(_)));
                let removed = change.calendar == Some(None) && synced;
                kind == DocumentType::Event && in_order(&event) && !zoneless && !removed
            }
            Change::Calendar(_) => kind == DocumentType::Calendar,
            Change::Ended(_) => kind == DocumentType::Topic,
            Change::Fields(fields) => doc.with_fields(fields).is_some(),
            Change::Date(_) => kind != DocumentType::Event,
        }
    }

    // ------------------------------------------------------------------------
    /// Apply the change to `doc`, one that [`Change::fits`] it; `now` is
    /// when a task is marked done.
    pub(crate) fn apply(&self, doc: &mut Document, now: DateTime) {
        match self {
            Change::Title(title) => doc.set_title(title.clone()),
            Change::Starred(starred) => doc.set_starred(*starred),
            Change::Archived(archived) => doc.set_archived(*archived),
            Change::Labels(labels) => doc.set_labels(unique_trimmed(labels.iter().cloned())),
            Change::Link(link) => doc.change_link(*link),
            Change::Topic(Membership::Join(topic)) => doc.join_topic(*topic),
            Change::Topic(Membership::Leave(topic)) => doc.leave_topic(topic),
            Change::DocType(doc_type) => {
                doc.set_doc_type(text(doc_type).map(DocType::parse));
            }
            Change::Task(TaskChange::Status(status)) => {
                doc.set_task_status(status.trim().to_string(), now)
            }
            Change::Task(TaskChange::Due(due)) => doc.set_task_due(*due),
            Change::Task(TaskChange::Assignee(assignee)) => {
                doc.set_task_assignee(text(assignee).map(ContactRef::parse))
            }
            Change::Task(TaskChange::List(list)) => doc.change_roles(|roles| {
                if let Some(task) = &mut roles.task {
                    task.list = *list;
                }
            }),
            Change::Event(change) => {
                let mut event = doc.roles().event.clone().unwrap_or_default();
                change.apply(&mut event);
                if let Some(Some(start)) = change.start {
                    doc.set_date(start);
                }
                doc.set_event(Some(event));
            }
            Change::Calendar(change) => {
                let mut calendar = doc.roles().calendar.clone().unwrap_or_default();
                if let Some(work_of) = &change.work_of {
                    calendar.work_of = text(work_of).map(ContactRef::parse);
                }
                doc.set_calendar(Some(calendar));
            }
            Change::Ended(ended) => {
                doc.change_roles(|roles| {
                    if let Some(topic) = &mut roles.topic {
                        topic.ended = ended.clone();
                    }
                });
                doc.set_archived(ended.is_some());
            }
            Change::Fields(fields) => {
                if let Some(envelope) = doc.with_fields(fields) {
                    doc.set_envelope(envelope);
                }
            }
            Change::Date(date) => doc.set_date(*date),
        }
    }
}

// ----------------------------------------------------------------------------
/// Whether an event's start and end are both days (all day) or both times,
/// and its end after its start: a day's end is the day after its last
/// (vault.md#event), a time's may be its start.
fn in_order(event: &Event) -> bool {
    match (event.start, event.end) {
        (Some(start), Some(end)) if start.time.is_none() => end.time.is_none() && end > start,
        (Some(start), Some(end)) => end.time.is_some() && end >= start,
        _ => true,
    }
}

// ----------------------------------------------------------------------------
/// `value` trimmed; none if it is empty.
fn text(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

// ----------------------------------------------------------------------------
/// The text a patch's `field` sets, if it sets one.
fn given(field: &Option<Option<String>>) -> Option<&str> {
    field.as_ref().and_then(text)
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use av_utils::id::Id;

    use super::*;

    // ------------------------------------------------------------------------
    fn task(text: &str) -> Document {
        Document::entity(&format!("task:\n{text}"), "")
    }

    // ------------------------------------------------------------------------
    fn entity(yaml: &str) -> Document {
        Document::entity(yaml, "")
    }

    // ------------------------------------------------------------------------
    /// An event's change, its fields as the page would send them.
    fn event_change(yaml: &str) -> Change {
        Change::Event(serde_yaml_ng::from_str(yaml).unwrap())
    }

    // ------------------------------------------------------------------------
    fn calendar_change(yaml: &str) -> Change {
        Change::Calendar(serde_yaml_ng::from_str(yaml).unwrap())
    }

    // ------------------------------------------------------------------------
    fn date(iso: &str) -> DateTime {
        DateTime::from_iso8601(iso).unwrap()
    }

    const NOW: &str = "2026-10-12T08:30:00Z";

    // ------------------------------------------------------------------------
    #[test]
    fn an_empty_status_is_refused_and_the_rest_fits_its_kind() {
        let empty = Change::Task(TaskChange::Status(" ".into()));
        assert!(matches!(empty.check(), Err(Error::InvalidArgument { .. })));
        let doc_type = Change::DocType(Some(String::new()));
        assert!(doc_type.check().is_ok());
        let document = entity("document: {}\n");
        let todo = task("  status: todo\n");
        assert!(doc_type.fits(&document) && !doc_type.fits(&todo));
        let due = Change::Task(TaskChange::Due(None));
        assert!(due.fits(&todo) && !due.fits(&document));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_task_changes_its_list_until_google_has_it() {
        let list = Id::generate();
        let change = |list| Change::Task(TaskChange::List(list));
        let mut own = task("  status: todo\n");
        assert!(change(Some(list)).fits(&own));
        change(Some(list)).apply(&mut own, date(NOW));
        assert_eq!(own.roles().task.as_ref().unwrap().list, Some(list));
        change(None).apply(&mut own, date(NOW));
        assert_eq!(own.roles().task.as_ref().unwrap().list, None);
        let synced = entity("via:\n  remote:\n    remote:\n    - task-id: t1\ntask: {}\n");
        assert!(!change(None).fits(&synced));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_event_patch_sets_and_removes_its_fields_and_moves_its_date() {
        let mut doc = entity("event:\n  start: 2027-07-08\n  location: O'Hare\n");
        let planned = event_change(
            "{type: journey, by: flight, from: ' ORD ', to: HAM,
              status: tentative, location: null, booking: '',
              start: 2027-07-08T23:05:00Z, tz: America/Chicago,
              end: 2027-07-09T12:20:00Z, end-tz: Europe/Berlin}",
        );
        assert!(planned.check().is_ok() && planned.fits(&doc));
        planned.apply(&mut doc, date(NOW));
        let event = doc.roles().event.clone().unwrap();
        assert_eq!(
            (
                event.event_type.as_deref(),
                event.by.as_deref(),
                event.from.as_deref()
            ),
            (Some("journey"), Some("flight"), Some("ORD"))
        );
        assert_eq!((event.location, event.booking), (None, None));
        assert_eq!(event.status.as_deref(), Some("tentative"));
        assert_eq!(event.end_tz.as_deref(), Some("Europe/Berlin"));
        assert_eq!(doc.date(), Some(date("2027-07-08T23:05:00Z")));

        let booked = event_change("{status: confirmed, booking: X7K2PL}");
        booked.apply(&mut doc, date(NOW));
        let event = doc.roles().event.clone().unwrap();
        assert_eq!(event.booking.as_deref(), Some("X7K2PL"));
        assert_eq!(event.by.as_deref(), Some("flight"), "the others stay");
        assert_eq!(doc.date(), Some(date("2027-07-08T23:05:00Z")));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_event_patch_refuses_what_the_app_doesnt_write() {
        let refused = [
            ("{status: cancelled}", "status"),
            ("{type: day}", "type"),
            ("{start: null}", "start"),
        ];
        for (yaml, arg) in refused {
            match event_change(yaml).check() {
                Err(Error::InvalidArgument { arg: got }) => assert_eq!(got, arg),
                other => panic!("{arg}: {other:?}"),
            }
        }
        let cleared = event_change("{status: null, type: ''}");
        assert!(cleared.check().is_ok());
        assert!(event_change("{type: layover}").check().is_ok());
        let unknown = serde_yaml_ng::from_str::<EventChange>("{title: x}");
        assert!(unknown.is_err());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_recurring_event_takes_new_times_and_a_schedule() {
        let mut recurring = entity(
            "event:\n  start: 2026-10-05T08:00:00Z\n  tz: Europe/Berlin\n  schedule: ['RRULE:FREQ=WEEKLY']\n",
        );
        let part = event_change("{type: activity}");
        let moved = event_change("{start: 2026-10-06T08:00:00Z}");
        let zone = event_change("{tz: Europe/Lisbon}");
        assert!(part.fits(&recurring) && moved.fits(&recurring) && zone.fits(&recurring));
        assert!(!part.fits(&task("  status: todo\n")));

        let daily =
            event_change("{schedule: ['RRULE:FREQ=DAILY;COUNT=5', 'EXDATE:20261007T080000Z']}");
        assert!(daily.check().is_ok() && daily.fits(&recurring));
        daily.apply(&mut recurring, date(NOW));
        let schedule = &recurring.roles().event.as_ref().unwrap().schedule;
        assert_eq!(schedule[0], "RRULE:FREQ=DAILY;COUNT=5");
        let once = event_change("{schedule: null}");
        once.apply(&mut recurring, date(NOW));
        assert!(
            recurring
                .roles()
                .event
                .as_ref()
                .unwrap()
                .schedule
                .is_empty()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_schedule_that_isnt_one_is_refused() {
        for lines in [
            "['FREQ=DAILY']",
            "['RRULE:COUNT=3']",
            "['RRULE:FREQ=DAILY', 'RRULE:FREQ=WEEKLY']",
            "['EXDATE:20261007T080000Z']",
            "['RRULE:FREQ=DAILY', 'X-OTHER:1']",
            "['RRULE;FREQ=DAILY']",
        ] {
            let change = event_change(&format!("{{schedule: {lines}}}"));
            assert!(
                matches!(change.check(), Err(Error::InvalidArgument { .. })),
                "{lines}"
            );
        }
        let fine = "{schedule: ['RRULE:FREQ=WEEKLY;BYDAY=MO,TH', 'EXDATE;TZID=Europe/Berlin:20261012T100000']}";
        assert!(event_change(fine).check().is_ok());
        let unread = "{schedule: ['RRULE:FREQ=MONTHLY;BYDAY=MO;BYSETPOS=-1']}";
        assert!(
            event_change(unread).check().is_ok(),
            "a rule occurrences doesn't read"
        );
        assert!(
            event_change("{schedule: []}").check().is_ok(),
            "empty: once"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_event_takes_another_calendar_and_none_before_it_is_synced() {
        let other = Id::generate();
        let mut doc = entity(
            "event:\n  calendar: 01a0e1cc-a24c-7490-82fe-e75669985b50\n  start: 2026-10-05\n",
        );
        let moved = event_change(&format!("{{calendar: {other}}}"));
        assert!(moved.check().is_ok() && moved.fits(&doc));
        moved.apply(&mut doc, date(NOW));
        assert_eq!(doc.roles().event.as_ref().unwrap().calendar, Some(other));
        let none = event_change("{calendar: null}");
        assert!(none.check().is_ok() && none.fits(&doc));
        none.apply(&mut doc, date(NOW));
        assert_eq!(doc.roles().event.as_ref().unwrap().calendar, None);
        let synced = entity(
            "via:\n  remote:\n    account: 01a0e1cc-a24c-7490-82fe-e75669985b52\nevent:\n  calendar: 01a0e1cc-a24c-7490-82fe-e75669985b50\n  start: 2026-10-05\n",
        );
        assert!(!none.fits(&synced));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_timed_schedule_needs_a_zone() {
        let single = entity("event:\n  start: 2026-10-05T08:00:00Z\n  end: 2026-10-05T09:00:00Z\n");
        let weekly = event_change("{schedule: ['RRULE:FREQ=WEEKLY']}");
        assert!(!weekly.fits(&single));
        let zoned = event_change("{schedule: ['RRULE:FREQ=WEEKLY'], tz: Europe/Berlin}");
        assert!(zoned.fits(&single));
        let day = entity("event:\n  start: 2026-10-05\n  end: 2026-10-06\n");
        assert!(weekly.fits(&day), "all day, the day repeats");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_event_patch_refuses_an_end_before_its_start_or_of_another_kind() {
        let timed = entity("event:\n  start: 2026-10-05T08:00:00Z\n  end: 2026-10-05T09:00:00Z\n");
        assert!(!event_change("{end: 2026-10-05T07:00:00Z}").fits(&timed));
        assert!(!event_change("{start: 2026-10-05T10:00:00Z}").fits(&timed));
        assert!(
            !event_change("{end: 2026-10-06}").fits(&timed),
            "a day ending a time"
        );
        assert!(event_change("{end: 2026-10-05T08:00:00Z}").fits(&timed));
        let start = "{start: 2026-10-05T10:00:00Z, end: 2026-10-05T11:00:00Z}";
        assert!(event_change(start).fits(&timed));

        let day = entity("event:\n  start: 2026-10-05\n  end: 2026-10-06\n");
        assert!(
            !event_change("{end: 2026-10-05}").fits(&day),
            "the day after the last"
        );
        assert!(!event_change("{end: 2026-10-05T10:00:00Z}").fits(&day));
        assert!(event_change("{end: 2026-10-08}").fits(&day));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_date_only_start_makes_an_all_day_event() {
        let mut doc = entity(
            "event:\n  start: 2026-10-05T08:00:00Z\n  end: 2026-10-05T09:00:00Z\n  tz: Europe/Berlin\n",
        );
        let day = event_change("{start: 2026-10-05, end: 2026-10-06, tz: null, end-tz: null}");
        assert!(day.fits(&doc));
        day.apply(&mut doc, date(NOW));
        let event = doc.roles().event.clone().unwrap();
        assert_eq!(event.start, Some(date("2026-10-05")));
        assert_eq!(event.end, Some(date("2026-10-06")));
        assert_eq!(event.tz, None);
        assert_eq!(doc.date(), Some(date("2026-10-05")), "its date a day");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_date_is_set_but_not_an_events() {
        let mut note = entity("document:\n  type: letter\ndate: 2026-10-05T08:00:00Z\n");
        let change = Change::Date(date("2026-09-30"));
        assert!(change.check().is_ok() && change.fits(&note));
        change.apply(&mut note, date(NOW));
        assert_eq!(note.date(), Some(date("2026-09-30")));
        let event = entity("event:\n  start: 2026-10-05T08:00:00Z\n");
        assert!(!change.fits(&event), "an event's date is its start");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_calendar_is_someones_work_calendar_until_removed() {
        let contact = Id::generate();
        let mut doc = entity("calendar:\n  color: '#7986cb'\n");
        let work_of = calendar_change(&format!("{{work-of: '@{contact}'}}"));
        assert!(work_of.fits(&doc) && !work_of.fits(&task("  status: todo\n")));
        work_of.apply(&mut doc, date(NOW));
        let calendar = doc.roles().calendar.clone().unwrap();
        assert_eq!(calendar.work_of, Some(ContactRef::Id(contact)));
        assert!(calendar.color.is_some(), "the rest stays");
        calendar_change("{work-of: null}").apply(&mut doc, date(NOW));
        assert_eq!(doc.roles().calendar.clone().unwrap().work_of, None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topics_end_archives_it_and_is_taken_back_with_it() {
        let ended = |yaml: &str| Change::Ended(serde_yaml_ng::from_str(yaml).unwrap());
        for lacking in [
            "{on: 2026-10-10}",
            "{as: sold}",
            "{on: 2026-10-10, as: ' '}",
        ] {
            assert!(ended(lacking).check().is_err(), "{lacking}");
        }
        let mut doc = entity("topic:\n  blueprint: car\n");
        let sold = ended("{on: 2026-10-10, as: sold}");
        assert!(sold.check().is_ok() && sold.fits(&doc) && !sold.fits(&entity("document: {}\n")));
        sold.apply(&mut doc, date(NOW));
        let topic = doc.roles().topic.clone().unwrap();
        assert_eq!(topic.ended.unwrap().how.as_deref(), Some("sold"));
        assert!(
            doc.archived() && topic.blueprint.is_some(),
            "the rest stays"
        );

        let back = ended("null");
        assert!(back.check().is_ok());
        back.apply(&mut doc, date(NOW));
        assert_eq!(doc.roles().topic.clone().unwrap().ended, None);
        assert!(!doc.archived());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_due_date_is_set_and_removed_keeping_its_time() {
        let mut doc = task("  status: todo\n");
        let due = Some(date("2026-10-20T15:00:00Z"));
        Change::Task(TaskChange::Due(due)).apply(&mut doc, date(NOW));
        assert!(
            doc.save().unwrap().contains("due: 2026-10-20T15:00:00Z"),
            "{}",
            doc.save().unwrap()
        );
        Change::Task(TaskChange::Due(None)).apply(&mut doc, date(NOW));
        assert!(
            !doc.save().unwrap().contains("due"),
            "{}",
            doc.save().unwrap()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_assignee_is_a_contact_or_a_name_and_empty_removes_it() {
        let assign = |doc: &mut Document, to: &str| {
            Change::Task(TaskChange::Assignee(Some(to.into()))).apply(doc, date(NOW));
            doc.roles().task.as_ref().unwrap().assignee.clone()
        };
        let contact = Id::generate();
        let mut doc = task("  status: todo\n");
        assert_eq!(
            assign(&mut doc, &format!("@{contact}")),
            Some(ContactRef::Id(contact))
        );
        assert_eq!(
            assign(&mut doc, " Jane Doe "),
            Some(ContactRef::Name("Jane Doe".into()))
        );
        assert_eq!(assign(&mut doc, ""), None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_type_is_parsed_and_a_status_trimmed() {
        let mut doc = entity("document: {}\n");
        Change::DocType(Some(" Contract ".into())).apply(&mut doc, date(NOW));
        let doc_type = doc.roles().document.as_ref().unwrap().doc_type.clone();
        assert_eq!(doc_type, Some(DocType::Contract));

        let mut doc = task("  status: todo\n");
        Change::Task(TaskChange::Status(" done ".into())).apply(&mut doc, date(NOW));
        let task = doc.roles().task.clone().unwrap();
        assert_eq!(
            (task.status.as_deref(), task.done),
            (Some("done"), Some(date(NOW)))
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_mail_gets_a_type_beside_its_email_block_and_stays_a_mail() {
        let mut mail = entity("title: Bill\nemail:\n  from: a@example.com\n");
        let bill = Change::DocType(Some("bill".into()));
        assert!(bill.fits(&mail));
        bill.apply(&mut mail, date(NOW));
        assert_eq!(mail.kind(), DocumentType::Email);
        assert!(
            mail.save().unwrap().contains("document:\n  type: bill"),
            "{}",
            mail.save().unwrap()
        );
        Change::DocType(None).apply(&mut mail, date(NOW));
        assert!(mail.roles().document.is_none(), "its block was its type's");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_came_with_a_mail_isnt_set() {
        let mail = entity("title: M\nemail:\n  from: a@example.com\n");
        for change in [
            "email.from: b@example.com",
            "email.subject: Other",
            "email: null",
        ] {
            assert!(!fields(change).fits(&mail), "{change}");
        }
    }

    // ------------------------------------------------------------------------
    /// The fields change of `yaml`, keys to values as the page sends them.
    fn fields(yaml: &str) -> Change {
        Change::Fields(serde_yaml_ng::from_str(yaml).unwrap())
    }

    // ------------------------------------------------------------------------
    #[test]
    fn own_fields_are_set_and_removed_by_path() {
        let mut doc = entity(
            "title: Insurance\nrecord: {}\npolicy: SH-1\nnote: old\nitems:\n- id: a\n  n: 1\n",
        );
        let change = fields(
            "policy: SH-2\nnote: null\nclassification: masked\nitems.a.n: 2\nitems.b: {n: 3}\n",
        );
        assert!(change.check().is_ok() && change.fits(&doc));
        change.apply(&mut doc, date(NOW));
        let env = doc.envelope().unwrap();
        assert_eq!(env.extra["policy"].as_str(), Some("SH-2"));
        assert!(!env.extra.contains_key("note"));
        assert_eq!(env.classification, Some(Classification::Masked));
        let items = env.extra["items"].as_sequence().unwrap();
        assert_eq!(items[0]["n"].as_u64(), Some(2));
        assert_eq!(
            (items[1]["id"].as_str(), items[1]["n"].as_u64()),
            (Some("b"), Some(3))
        );

        fields("items.a: null").apply(&mut doc, date(NOW));
        let items = doc.envelope().unwrap().extra["items"]
            .as_sequence()
            .unwrap()
            .clone();
        assert_eq!(items.len(), 1);

        let mut contact = entity("title: Maya\ncontact: {}\n");
        fields("contact.birthday: 1990-04-02").apply(&mut contact, date(NOW));
        let born = contact.roles().contact.as_ref().unwrap().birthday;
        assert_eq!(born.unwrap().as_iso8601(), "1990-04-02");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_messages_sender_and_recipient_are_set_by_path() {
        let thread = "01a0e1cc-a24c-7490-82fe-e75669985b42";
        let mut letter = entity(&format!(
            "title: Pickup\nmessage:\n  threads: [{thread}]\n  sender: Office\n  recipient: Jane\n"
        ));
        let change = fields("message.sender: City Hall\nmessage.recipient: null\n");
        assert!(change.fits(&letter));
        change.apply(&mut letter, date(NOW));
        let message = letter.roles().message.clone().unwrap();
        assert_eq!(message.sender, Some(ContactRef::parse("City Hall")));
        assert_eq!((message.recipient, message.threads.len()), (None, 1));

        let mut alone = entity("title: Note\nmessage:\n  sender: Office\n");
        fields("message.sender: null").apply(&mut alone, date(NOW));
        assert_eq!(alone.kind(), DocumentType::Message, "still a letter");

        let mut in_thread = entity(&format!(
            "title: D\ndocument: {{}}\nmessage:\n  threads: [{thread}]\n"
        ));
        let change = fields("message.sender: Office");
        assert!(change.fits(&in_thread), "a document in a thread");
        change.apply(&mut in_thread, date(NOW));
        let sender = in_thread.roles().message.as_ref().unwrap().sender.clone();
        assert_eq!(sender, Some(ContactRef::parse("Office")));

        let mail =
            format!("title: M\nemail:\n  from: a@example.com\nmessage:\n  threads: [{thread}]\n");
        for (yaml, change) in [
            (
                &format!("title: L\nmessage:\n  threads: [{thread}]\n"),
                "message.threads: []",
            ),
            (
                &format!("title: L\nmessage:\n  threads: [{thread}]\n"),
                "message: {sender: X}",
            ),
            (&"title: T\ntask: {}\n".to_string(), "message.sender: X"),
            (&mail, "message.recipient: X"),
        ] {
            assert!(!fields(change).fits(&entity(yaml)), "{change} on {yaml}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_documents_first_sender_or_recipient_gives_it_a_message_block() {
        let city = fields("message.sender: City Hall");
        let mut scan = entity("title: Letter\ndocument:\n  type: letter\n");
        assert!(city.fits(&scan));
        city.apply(&mut scan, date(NOW));
        let sender = scan.roles().message.as_ref().unwrap().sender.clone();
        assert_eq!(sender, Some(ContactRef::parse("City Hall")));
        fields("message.sender: null").apply(&mut scan, date(NOW));
        assert!(scan.roles().message.is_some(), "kept when both go");

        let mut plain = Document::entity("", "Text\n");
        city.apply(&mut plain, date(NOW));
        assert_eq!(plain.kind(), DocumentType::Document, "a document still");

        let mut note = entity("title: Note\ndocument: {}\n");
        fields("message.recipient: null").apply(&mut note, date(NOW));
        assert!(note.roles().message.is_none(), "nothing typed, no block");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn fields_dont_reach_what_has_its_own_command_or_doesnt_read() {
        let doc = entity("title: T\nmessage:\n  threads: []\nevent:\n  start: 2026-01-01\n");
        for change in [
            "title: Other",
            "topics: [01a0e1cc-a24c-7490-82fe-e75669985b41]",
            "linked-to: 01a0e1cc-a24c-7490-82fe-e75669985b40",
            "message.threads: []",
            "event.start: not a date",
            "event.start.deeper: 1",
        ] {
            assert!(!fields(change).fits(&doc), "{change}");
        }
        assert!(fields("{}").check().is_err(), "no field at all");
    }
}
