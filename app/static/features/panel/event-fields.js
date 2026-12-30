// An event's times and where on its card, a trip's event's
// (features/panel/trip-fields.js) and a plain one's alike: an end's day and
// time in its zone, with the zones' menu (`timeFields`), the change a new
// start, end or zone makes, either end as text in its zone (`whenIn`), and
// Where (`whereField`); a plain event's rows (`plainEventFields`) and its
// status (`statusField`).

import { accEl } from '../../core/dom.js';
import { DATE_FORMAT, durationText, isoInstant, localDay, parseDate } from '../../core/format.js';
import { addDays, daysBetween, timeFormatIn, zonedInstant, zonedTime } from '../../core/format.js';
import { t } from '../../core/text.js';
import { entities } from '../../model/entities.js';
import { writableTaskList } from '../../model/calendar.js';
import {
  LOCAL_ZONE, byNights, endZone, issueText, startZone, tripPlaces, zoneIssuesOf, zoneName,
} from '../../model/trip.js';
import { editField, fieldInput } from '../../ui/field.js';
import { showMenu } from '../../ui/menu.js';
import { checkButton, setCheck } from '../../ui/check.js';
import { accSeg, keyedSeg } from '../../ui/segmented.js';

// The event `doc` as the host last pushed it: a field outlives the write of
// the one before it, and what it writes starts from there.
export const latest = doc => entities.get(doc.doc_id) ?? doc;

// ----------------------------------------------------------------------------
// A plain event's rows -- not a trip's -- while it can be changed: All day
// (`allDayCheck`), on a line of its own; when it starts and ends, each end's
// day, time and zone (a start without a time makes it an all-day event, one
// typed into it a timed one of an hour); and where. `edit(change)` writes
// an `{event: {...}}` change.
export function plainEventFields(doc, add, edit) {
  add(t('event.all_day'), allDayCheck(doc, edit));
  add(t('props.starts'), ...timeFields(doc, 'start', edit));
  if (doc.end) add(t('props.ends'), ...timeFields(doc, 'end', edit));
  add(t('props.where'), whereField(doc.event, edit));
}

// All day, a check: checked makes the event its first day only, unchecked a
// timed one from 9:00 to 10:00 on that day, in its zone.
function allDayCheck(doc, edit) {
  const check = checkButton(() => {
    const now = latest(doc);
    const zone = zoneOf(now.event, 'start');
    const day = now.all_day ? localDay(now.date) : zonedTime(now.date, zone).day;
    edit(startChange(now, day, now.all_day ? '09:00' : '', zone));
  });
  check.dataset.focusKey = 'start:all-day';
  setCheck(check, doc.all_day, t('event.all_day'));
  return check;
}

// A plain event's status, Confirmed or Tentative; one the host keeps
// (`cancelled`) isn't offered.
const EVENT_STATUSES = [['confirmed', t('event.confirmed')], ['tentative', t('event.tentative')]];

export function statusField(event, edit) {
  const status = event.status === 'tentative' ? 'tentative' : 'confirmed';
  return keyedSeg(accSeg(t('props.status'), EVENT_STATUSES, status, next => edit({ status: next })), EVENT_STATUSES, 'status');
}

// ----------------------------------------------------------------------------
// "07/08/2027, 6:05 PM \u00b7 Chicago time": an end in its own zone.
export function whenIn(doc, end) {
  const date = end === 'start' ? doc.date : doc.end;
  if (doc.all_day) {
    const nights = doc.end ? daysBetween(doc.date, doc.end) : 0;
    return end === 'start' && byNights(doc.event) && nights > 0
      ? `${DATE_FORMAT.format(doc.date)} \u2013 ${DATE_FORMAT.format(doc.end)} \u00b7 ${t('trip.nights_count', { n: nights })}`
      : DATE_FORMAT.format(end === 'end' ? addDays(date, -1) : date);
  }
  const zone = zoneOf(doc.event, end);
  return `${DATE_FORMAT.format(parseDate(zonedTime(date, zone).day))}, ${timeFormatIn(zone).format(date)} \u00b7 ${zoneLabel(zone)}`;
}

// ----------------------------------------------------------------------------
// The zone an end is shown and written in: its own, else this PC's.
export function zoneOf(event, end) {
  return (end === 'start' ? startZone(event) : endZone(event)) ?? LOCAL_ZONE;
}

// "Chicago time": the zone by its city. The place's name would hide a zone
// that isn't the place's.
function zoneLabel(zone) {
  return t('zone.time', { zone: zoneName(zone) });
}

// ----------------------------------------------------------------------------
// An end of the event `doc` (`start` or `end`, Leaves or Arrives): its day
// and time in its zone, the zone (a menu), and for the end how long it
// takes. A day-only event (a planned journey) has no zone; a time typed into its
// start makes it a timed one of an hour, clearing that time a day-only one
// again. A new start keeps how long the event takes.
export function timeFields(doc, end, edit) {
  const { event } = doc;
  const zone = zoneOf(event, end);
  const date = end === 'start' ? doc.date : doc.end;
  const at = doc.all_day ? { day: localDay(end === 'end' && date ? addDays(date, -1) : date ?? doc.date), time: '' }
    : zonedTime(date ?? doc.date, zone);
  const day = fieldInput('date', `${end}:day`, at.day, 'form-input props__date');
  const time = fieldInput('time', `${end}:time`, at.time, 'form-input props__time');
  const write = () => {
    if (!day.value) return;
    const change = end === 'start' ? startChange(latest(doc), day.value, time.value, zone) : endChange(latest(doc), day.value, time.value, zone);
    if (change) edit(change);
  };
  editField(day, write);
  editField(time, write);
  if (doc.all_day && end === 'end') time.disabled = true;
  const parts = [day, time];
  if (!doc.all_day) {
    const issue = zoneIssuesOf(doc)[end];
    parts.push(zoneButton(`${end}:zone`, zone, next => {
      if (next !== zone) edit(zoneChange(latest(doc), end, next));
    }, issue ? issueText(issue) : null));
    if (end === 'end' && doc.end) parts.push(accEl('span', 'meta', durationText(doc.end - doc.date)));
  }
  return parts;
}

// The change a new start makes: day-only while it has no time; else the
// instant in `zone`, the end as far after it as before.
function startChange(doc, day, time, zone) {
  if (!time) {
    const days = doc.all_day && doc.end ? Math.max(1, daysBetween(doc.date, doc.end)) : 1;
    return { start: day, end: localDay(addDays(parseDate(day), days)), tz: null, 'end-tz': null };
  }
  const start = zonedInstant(day, time, zone);
  const span = !doc.all_day && doc.end ? doc.end - doc.date : 3600e3;
  return { start: isoInstant(start), end: isoInstant(new Date(start.getTime() + span)), tz: zone };
}

// The change a new end makes: day-only, the day after (an all-day end is
// excluded); else the instant in `zone`, its own if it isn't the start's;
// none for a timed event's end without a time, which a day can't end.
function endChange(doc, day, time, zone) {
  if (doc.all_day) return { end: localDay(addDays(parseDate(day), 1)) };
  if (!time) return null;
  const own = zone === startZone(doc.event) ? null : zone;
  return { end: isoInstant(zonedInstant(day, time, zone)), 'end-tz': own };
}

// The change another zone makes for an end: the same wall time there. A
// journey's arrival keeps the zone it had, so its end has its own unless
// that is the start's; the other events' ends move with their start.
export function zoneChange(doc, end, zone) {
  const { event } = doc;
  const wall = (instant, from) => {
    const at = zonedTime(instant, from);
    return isoInstant(zonedInstant(at.day, at.time, zone));
  };
  if (end === 'end') {
    return { end: wall(doc.end, zoneOf(event, 'end')), 'end-tz': zone === startZone(event) ? null : zone };
  }
  const change = { start: wall(doc.date, zoneOf(event, 'start')), tz: zone };
  if (!doc.end) return change;
  if (event.type === 'journey') {
    const endsIn = zoneOf(event, 'end');
    change['end-tz'] = endsIn === zone ? null : endsIn;
  } else {
    change.end = wall(doc.end, zoneOf(event, 'end'));
    change['end-tz'] = null;
  }
  return change;
}

// ----------------------------------------------------------------------------
// Where the event is, its `location` typed in, `edit` writing it (null for
// none).
export function whereField(event, edit) {
  const where = fieldInput('text', 'where', event.location ?? '', 'form-input');
  where.placeholder = t('trip.address');
  editField(where, value => edit({ location: value.trim() || null }));
  return where;
}

// ----------------------------------------------------------------------------
// A button naming `zone` that opens the zones' menu (`zoneMenu`); `key`
// finds it again once the block is drawn anew. With `warning`, the zone
// isn't the one the trip arrived in (`zoneIssuesOf`), marked and said.
function zoneButton(key, zone, onPick, warning = null) {
  const button = accEl('button', 'tool label props__zone', zoneLabel(zone));
  button.type = 'button';
  button.title = [t('zone.another', { zone: zone.replace(/_/g, ' ') }), warning].filter(Boolean).join('\n');
  button.classList.toggle('tool--danger', Boolean(warning));
  if (key) button.dataset.focusKey = key;
  button.addEventListener('click', () => zoneMenu(button, zone, onPick));
  return button;
}

// The time zones at `anchor`, `current` ticked: this PC's and those the
// vault's trip events use, then every other; a filter finds one.
function zoneMenu(anchor, current, onPick) {
  const first = new Set([LOCAL_ZONE, ...tripPlaces().zones]);
  const all = Intl.supportedValuesOf?.('timeZone') ?? [];
  const item = zone => ({ label: zone.replace(/_/g, ' '), checked: zone === current, run: () => onPick(zone) });
  showMenu(anchor, [
    ...[...first].sort().map(item),
    { head: t('zone.all'), separator: true },
    ...all.filter(zone => !first.has(zone)).map(item),
  ], { head: t('zone.head'), filter: { placeholder: t('zone.filter') } });
}

// ----------------------------------------------------------------------------
// The vault's calendars at `anchor`, to pick one of (`onPick(id)`) or none
// (null), `current` ticked; `writable`, for new events, those Google keeps
// as they are left out (`access`, api.md#events). A trip's calendar fact's
// (features/facts.js), a new event's (features/panel/details.js), When's
// (features/when.js) and new events' (features/workspace/settings.js).
export function calendarMenu(anchor, current, onPick, head = t('props.calendar'), { writable = false } = {}) {
  const shown = doc => doc.kind === 'calendar' && !(writable && doc.access === 'read-only');
  const calendars = [...entities.values()].filter(shown);
  showMenu(anchor, [
    { label: t('watch.none'), checked: !current, run: () => onPick(null) },
    ...calendars.map(doc => ({ label: doc.title || t('untitled'), checked: current === doc.doc_id, run: () => onPick(doc.doc_id) })),
  ], { head });
}

// ----------------------------------------------------------------------------
// The task lists a task made here can go into, the one it is in (`current`)
// ticked, and None.
export function taskListMenu(anchor, current, onPick) {
  const lists = [...entities.values()].filter(doc => writableTaskList(doc.doc_id));
  showMenu(anchor, [
    { label: t('watch.none'), checked: !current, run: () => onPick(null) },
    ...lists.map(doc => ({ label: doc.title || t('untitled'), checked: current === doc.doc_id, run: () => onPick(doc.doc_id) })),
  ], { head: t('props.list') });
}
