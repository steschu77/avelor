// What the calendar shows (calendar.md): the dated events in the vault
// panel's filter, each recurring event expanded into its occurrences (the RFC 5545
// lines Google keeps, with their exceptions), and the open tasks on their
// due day -- for the grid (features/lenses/calendar.js), the panel's day
// view (features/panel/panel.js) and the selection (`calendarDayOf`,
// features/selection.js).

import { addDays, compareText, dayStart, parseDate, sameDay } from '../core/format.js';
import { t } from '../core/text.js';
import { entities, matchesFilter, remoteProperty } from './entities.js';
import { dayKey, scheduleStarts } from './schedule.js';
import { savePrefs, store } from './state.js';

// ----------------------------------------------------------------------------
// Whether Google keeps the event or task `doc` as it is: in a calendar or
// task list read-only in Google (its entity's `access`, api.md#events), or of
// a kind Google keeps (`googleKept`). What it syncs -- an event's title, text,
// times, place and status, a task's title, text, due day and whether it is
// done -- is shown, not edited, and it isn't deleted.
export function googleLocked(doc) {
  if (doc?.task) return isGoogleTask(doc) && entities.get(doc.task.list)?.access === 'read-only';
  return Boolean(doc?.event) && (googleKept(doc) || entities.get(doc.event.calendar)?.access === 'read-only');
}

// Whether Google has the task `doc`, as its sync recorded it (`task-id`).
export function isGoogleTask(doc) {
  return Boolean(remoteProperty(doc, 'task-id'));
}

// Whether the task `doc` can be set to `status`: Google keeps whether one is
// done, not which open status it has.
export function takesStatus(doc, status) {
  return !googleLocked(doc) || (status === 'done') === (doc.task.status === 'done');
}

// The task list `id` for a task made here, if it is one of the vault's and
// Google doesn't keep it as it is; else none.
export function writableTaskList(id) {
  const list = id ? entities.get(id) : null;
  return list?.kind === 'task-list' && list.access !== 'read-only' ? id : null;
}

// Google's kind of the event `doc` as its sync recorded it (`event-type`,
// vault.md#remote): `fromGmail`, `birthday`, ...; null for a plain one.
export function googleType(doc) {
  return remoteProperty(doc, 'event-type');
}

// Whether the event `doc` is of a kind Google keeps as it is (av-google's
// `KEPT_TYPES`).
const KEPT_TYPES = ['birthday', 'outOfOffice', 'workingLocation', 'focusTime'];

export function googleKept(doc) {
  return KEPT_TYPES.includes(googleType(doc));
}

// The calendar `id` for a new event, if it is one of the vault's and Google
// doesn't keep it as it is; else none.
export function writableCalendar(id) {
  const calendar = id ? entities.get(id) : null;
  return calendar?.kind === 'calendar' && calendar.access !== 'read-only' ? id : null;
}

// The calendar new events go into, if one of this vault's is picked and
// takes them; else none. The preference `event_calendar` has at most one of
// each vault's: their ids, joined by commas.
export function newEventCalendar() {
  return pickedCalendars().map(writableCalendar).find(Boolean) ?? null;
}

// Pick `id` for this vault, or none (null).
export function pickNewEventCalendar(id) {
  const others = pickedCalendars().filter(other => entities.get(other)?.kind !== 'calendar');
  savePrefs({ event_calendar: [...others, id].filter(Boolean).join(',') });
}

function pickedCalendars() {
  return (store.getState().prefs.event_calendar ?? '').split(',').filter(Boolean);
}

// ----------------------------------------------------------------------------
function compareEventsByDate(a, b) {
    return a.date.getTime() - b.date.getTime();
}

// ----------------------------------------------------------------------------
// An entity the calendar shows: a dated event in the vault panel's filter;
// events deleted in Google (status `cancelled`) aren't.
function shownInCalendar(doc) {
    return doc?.kind === 'event' && !!doc.date && doc.event?.status !== 'cancelled' && matchesFilter(doc);
}

// ----------------------------------------------------------------------------
// The events to show, a recurring event once (see `eventsBetween`).
export function getEvents() {
    return [...entities.values()]
        .filter(doc => shownInCalendar(doc))
        .sort(compareEventsByDate);
}

// ----------------------------------------------------------------------------
// An entity the calendar shows as a task on its due day: an open task (a
// task role with a due date, not done) in the vault panel's filter, of any
// kind but an event, which its start places.
function dueInCalendar(doc) {
    return doc?.kind !== 'event' && !isNaN(doc?.due) && doc.task?.status !== 'done' && matchesFilter(doc);
}

// ----------------------------------------------------------------------------
// The tasks the calendar shows, by due date, then title.
export function getDueTasks() {
    return [...entities.values()]
        .filter(doc => dueInCalendar(doc))
        .sort((a, b) => a.due - b.due || compareText(a.title ?? '', b.title ?? ''));
}

// ----------------------------------------------------------------------------
// A task's statuses, as the vault keeps them and in words.
export const TASK_STATUSES = [
    ['todo', t('task.todo')], ['in-progress', t('task.in_progress')],
    ['waiting', t('task.waiting')], ['done', t('task.done')],
];

// ----------------------------------------------------------------------------
// Whether the task `doc` is overdue: open, and due on a day before today (a
// task due today isn't, whatever its time).
export function isOverdue(doc, today = dayStart(new Date())) {
    return doc.task?.status !== 'done' && doc.due < today;
}

// ----------------------------------------------------------------------------
// The tasks the day stack lists for `day`: those due on it, and on today
// also those due before it, still open.
export function dayTasks(day) {
    const tasks = getDueTasks();
    const today = dayStart(new Date());
    return {
        due: tasks.filter(task => sameDay(task.due, day)),
        overdue: sameDay(day, today) ? tasks.filter(task => task.due < today) : [],
    };
}

// ----------------------------------------------------------------------------
// The day the calendar shows `doc` on: an event's (first) start, an open
// task's due day; null where it shows nowhere.
export function calendarDayOf(doc) {
    if (shownInCalendar(doc)) return dayStart(doc.date);
    if (dueInCalendar(doc)) return dayStart(doc.due);
    return null;
}

// ----------------------------------------------------------------------------
// The events on `day` as the panel's day stack shows them: each entity once
// (a recurring event as its occurrence there, the first if two overlap the day), by
// start.
export function dayOccurrences(day) {
    const seen = new Set();
    return eventsOnDay(day, getEvents()).filter(ev => !seen.has(ev.doc_id) && seen.add(ev.doc_id));
}

// ----------------------------------------------------------------------------
// Event helpers
export function eventsOnDay(d, evs) {
    return eventsBetween(dayStart(d), addDays(d, 1), evs);
}

// ----------------------------------------------------------------------------
// The events of `evs` overlapping [s, e), each recurring event (`event.schedule`)
// as its occurrences there, by start.
export function eventsBetween(s, e, evs) {
    return evs.flatMap(ev => occurrencesOf(ev, s, e)).sort(compareEventsByDate);
}

// ----------------------------------------------------------------------------
// `ev` if it overlaps [s, e); for a recurring event, a copy per occurrence that does,
// with its own `date` and `end` (and `occurrence` set, so it isn't
// expanded again), a timed one's on the wall clock of its zone. An
// occurrence Google moved, retitled or cancelled is as its exception has it
// (`exception`): a moved one shows where it went, also from a day after `e`
// or before `s`.
function occurrencesOf(ev, s, e) {
    const rules = ev.occurrence ? null : ev.event?.schedule;
    if (!rules?.length) {
        return evtStart(ev) < e && evtEnd(ev) > s ? [ev] : [];
    }
    const duration = evtEnd(ev).getTime() - evtStart(ev).getTime();
    const exceptions = exceptionsOf(ev);
    let before = e;
    let after = new Date(s.getTime() - duration);
    for (const x of exceptions.values()) {
        if (x.start && x.start < e && x.original >= before) before = addDays(x.original, 1);
        if (x.start && x.original < after) after = x.original;
    }
    const zone = ev.all_day ? null : ev.event?.tz ?? null;
    return scheduleStarts(evtStart(ev), rules, before, { zone, after })
        .flatMap(start => {
            const exception = exceptions.get(dayKey(start));
            if (exception?.cancelled) return [];
            const date = exception?.start ?? start;
            const end = exception?.end ?? new Date(date.getTime() + duration);
            return [{ ...ev, date, end, title: exception?.title ?? ev.title, occurrence: true, exception }];
        })
        .filter(occ => occ.date < e && occ.end > s);
}

// ----------------------------------------------------------------------------
// A recurring event's exceptions (`event.exceptions`) by the local day of the
// occurrence each replaces (`dayKey`, as EXDATEs are matched): `original`,
// `start` and `end` as Dates, `cancelled`, `title`, `location`.
function exceptionsOf(ev) {
    const byDay = new Map();
    for (const x of ev.event?.exceptions ?? []) {
        const original = parseDate(x.original);
        if (!original || isNaN(original)) continue;
        byDay.set(dayKey(original), {
            original,
            start: parseDate(x.start),
            end: parseDate(x.end),
            cancelled: x.status === 'cancelled',
            title: x.title,
            location: x.location,
        });
    }
    return byDay;
}

// ----------------------------------------------------------------------------
function evtStart(ev) {
    return ev.date;
}

// ----------------------------------------------------------------------------
const DEFAULT_DURATION = 60 * 60 * 1000; // 1 hour
function evtEnd(ev) {
    return new Date(ev.end?.getTime() || (ev.date.getTime() + DEFAULT_DURATION));
}
