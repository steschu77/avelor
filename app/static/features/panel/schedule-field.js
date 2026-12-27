// A schedule as a field and in words (vault.md#event, vault.md#recurring):
// the period, segmented, then a week's days or the day of the month
// (`scheduleField`), a recurring payment's card's (features/panel/details.js)
// and New recurring payment's (features/recurring-payment-new.js); an
// event's, once or every day, week, month or year, and where it ends
// (`eventScheduleField`, its card's, features/panel/details.js); a
// schedule in words (`scheduleText`), the card's, the Timeline's and the
// Recurring lens's.

import { accEl, placeChildren } from '../../core/dom.js';
import { DATE_FORMAT, MONTH, WEEKDAY, addMonths, localDay } from '../../core/format.js';
import { ordinal, t } from '../../core/text.js';
import { EVENT_PERIODS, byDay, icalDate, isUnread, parseSchedule, ruleSupported, weekdayOf } from '../../model/schedule.js';
import { fieldInput } from '../../ui/field.js';
import { iconEl } from '../../ui/icons.js';
import { accSeg, accSegMany, keyedSeg, setSeg } from '../../ui/segmented.js';

// ----------------------------------------------------------------------------
// The schedule `rule` (`{period, days, day}`, as `periodOf` reads it) as a
// field: `periods`' segmented control, then a week's days, any of them,
// else the day of the month. A pick, or a day typed in (`bind(input,
// write)`: `editField` on a card, its change in New), gives `onChange` the
// rule it makes; another period starts on `from`'s weekday or day. `key`
// finds the controls again once their block is drawn anew. `{ field,
// fill(rule, from) }`: a page that keeps the field draws another rule into
// it, the day typed in left alone while it has the focus.
export function scheduleField(rule, { periods, from, onChange, bind, key }) {
  const field = accEl('span', 'schedule-field');
  let shown; // the rule and the start drawn
  const days = () => shown.rule.days ?? [weekdayOf(shown.from)];
  const day = () => shown.rule.day ?? shown.from.getDate();
  const period = keyedSeg(accSeg(periods, rule.period,
    next => onChange({ ...shown.rule, period: next, days: days(), day: day() })), periods, key);
  const week = keyedSeg(accSegMany(WEEK, [], next => onChange({ ...shown.rule, days: next })), WEEK, `${key}:day`);
  const onDay = accEl('span', 'meta', t('schedule.on_day'));
  const input = fieldInput('number', `${key}:day`, '', 'form-input schedule-field__day');
  input.min = '1';
  input.max = '31';
  bind(input, value => {
    const n = Number(value);
    if (n >= 1 && n <= 31) onChange({ ...shown.rule, day: n });
  });
  const fill = (next, start) => {
    shown = { rule: next, from: start };
    setSeg(period, next.period);
    if (next.period === 'week') {
      setSeg(week, days());
      placeChildren(field, [period, week]);
    } else {
      if (document.activeElement !== input) input.value = String(day());
      placeChildren(field, [period, onDay, input]);
    }
  };
  fill(rule, from);
  return { field, fill };
}

// An event's schedule `rule` (`eventRuleOf`, model/schedule.js) as a field:
// once, or every day, week (then its days), month or year; then where it
// ends, never, after a day typed in or after a number of times. Each pick
// or entry (`bind(input, write)`) gives `onChange` the rule it makes; a
// week starts on `from`'s weekday, an end a month after `from` or after
// ten times.
const ENDS = [['none', t('schedule.no_end')], ['until', t('schedule.until_day')], ['count', t('schedule.count')]];

export function eventScheduleField(rule, { from, onChange, bind, key }) {
  const field = accEl('span', 'schedule-field');
  const days = rule.days ?? [weekdayOf(from)];
  field.append(keyedSeg(accSeg(EVENT_PERIODS, rule.period, period => onChange({ ...rule, period, days })), EVENT_PERIODS, key));
  if (rule.period === 'once') return field;
  if (rule.period === 'week') {
    field.append(keyedSeg(accSegMany(WEEK, days, next => onChange({ ...rule, days: next })), WEEK, `${key}:day`));
  }
  const end = rule.count ? 'count' : rule.until ? 'until' : 'none';
  const month = localDay(addMonths(from, 1));
  field.append(keyedSeg(accSeg(ENDS, end, next => onChange({
    ...rule,
    until: next === 'until' ? month : null,
    count: next === 'count' ? 10 : null,
  })), ENDS, `${key}:end`));
  if (end === 'until') {
    const until = fieldInput('date', `${key}:until`, rule.until, 'form-input props__date');
    bind(until, value => { if (value) onChange({ ...rule, until: value }); });
    field.append(until);
  } else if (end === 'count') {
    const count = fieldInput('number', `${key}:count`, String(rule.count), 'form-input schedule-field__day');
    count.min = '1';
    bind(count, value => {
      const n = Number(value);
      if (n >= 1) onChange({ ...rule, count: Math.round(n) });
    });
    field.append(count);
  }
  return field;
}

// A week's days, Monday first (5 Jan 2026 was a Monday), by RRULE's names.
const WEEK = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU']
  .map((code, i) => [code, WEEKDAY.format(new Date(2026, 0, 5 + i))]);

// ----------------------------------------------------------------------------
// A recurring payment's rule in words, e.g. "Every 2 weeks on Mon, Wed, 10 times"; one
// the page doesn't expand, or that mixes BYDAY and BYMONTHDAY, as written
// (a card, a row of the Timeline lens).
const EVERY = {
    DAILY: n => t('schedule.every_day', { n }),
    WEEKLY: n => t('schedule.every_week', { n }),
    MONTHLY: n => t('schedule.every_month', { n }),
    YEARLY: n => t('schedule.every_year', { n }),
};
// Sunday first, as RRULE's days are counted (4 Jan 2026 was a Sunday).
const WEEKDAY_NAMES = [...Array(7)].map((_, i) => WEEKDAY.format(new Date(2026, 0, 4 + i)));
const MONTH_NAMES = [...Array(12)].map((_, i) => MONTH.format(new Date(2026, i, 1)));

// ----------------------------------------------------------------------------
export function scheduleText(lines) {
    const { rule, written } = parseSchedule(lines);
    if (!ruleSupported(rule) || (rule.BYDAY && rule.BYMONTHDAY)) return written ?? lines.join(' ');
    const interval = Math.max(1, Number(rule.INTERVAL) || 1);
    let text = EVERY[rule.FREQ](interval);
    const list = (value, name) => value.split(',').map(name).join(', ');
    if (rule.BYMONTH) text += t('schedule.in_months', { months: list(rule.BYMONTH, m => MONTH_NAMES[Number(m) - 1] ?? m) });
    if (rule.BYDAY) text += t('schedule.on_days', { days: list(rule.BYDAY, byDayText) });
    if (rule.BYMONTHDAY) text += t('schedule.on_days', { days: list(rule.BYMONTHDAY, monthDayText) });
    if (rule.COUNT) text += t('schedule.times', { n: Number(rule.COUNT) });
    if (rule.UNTIL) text += t('schedule.until', { date: DATE_FORMAT.format(icalDate(rule.UNTIL, true)) });
    return text;
}

// ----------------------------------------------------------------------------
// An event's schedule `lines` on its card, what its row holds: in words;
// for a rule the page doesn't read what that means, then the rule.
export function eventScheduleText(lines) {
    const text = scheduleText(lines);
    if (!isUnread(lines)) return [text];
    const note = accEl('span', 'note unread-note');
    note.append(iconEl('#i-warning', 'unread-mark'), t('schedule.unread'));
    return [note, text];
}

// ----------------------------------------------------------------------------
// Marks the chip `el` of the event `doc` (the Calendar's, the Week card's)
// if its rule isn't read, its tooltip says what that means.
export function markUnread(el, doc) {
    if (!isUnread(doc.event?.schedule)) return;
    el.append(iconEl('#i-warning', 'unread-mark'));
    el.title += `\n${t('schedule.unread')}`;
}

// ----------------------------------------------------------------------------
// A BYDAY entry in words: "Mon", "the 2nd Tue", "the last Fri", "the 2nd
// last Fri".
function byDayText(entry) {
    const { weekday, nth } = byDay(entry);
    const name = WEEKDAY_NAMES[weekday] ?? entry;
    if (!nth) return name;
    if (nth === -1) return t('schedule.last_weekday', { day: name });
    return nth > 0 ? t('schedule.nth_weekday', { nth: ordinal(nth), day: name })
        : t('schedule.nth_last_weekday', { nth: ordinal(-nth), day: name });
}

// ----------------------------------------------------------------------------
// A BYMONTHDAY entry in words: "day 15", "the last day", "the 2nd last day".
function monthDayText(entry) {
    const n = Number(entry);
    if (n === -1) return t('schedule.last_day');
    return n < 0 ? t('schedule.nth_last_day', { nth: ordinal(-n) }) : t('schedule.month_day', { n });
}
