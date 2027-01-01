// The filter's dates (ui.md#filter-bar): `{ from, to }`, the first day's start
// and the start of the day after the last one, either null for an open end.

import { DAY_MONTH_YEAR, MONTH_YEAR, addDays, addMonths, localDay, monthStartOf } from '../core/format.js';
import { t } from '../core/text.js';

// Whether `date` is in `dates`, or there are none to be in.
export const inDates = (date, dates) => !dates
  || Boolean(date && !isNaN(date) && (!dates.from || date >= dates.from) && (!dates.to || date < dates.to));

// What tells `dates` from others.
export const datesKey = ({ from, to }) => [from, to].map(day => (day ? localDay(day) : '')).join('/');

const sameStart = (a, b) => a.getTime() === b.getTime();

// "June 2026", "2026", "since Jun 1, 2026", "Nov 2 - Dec 6, 2026".
export function datesText({ from, to }) {
  if (!to) return t('dates.since', { day: DAY_MONTH_YEAR.format(from) });
  if (!from) return t('dates.until', { day: DAY_MONTH_YEAR.format(addDays(to, -1)) });
  if (from.getDate() === 1 && sameStart(to, addMonths(from, 1))) return MONTH_YEAR.format(from);
  if (from.getDate() === 1 && !from.getMonth() && sameStart(to, addMonths(from, 12))) return String(from.getFullYear());
  return DAY_MONTH_YEAR.formatRange(from, addDays(to, -1));
}

// The ranges to pick by name, as seen from `today`.
export function namedDates(today) {
  const month = monthStartOf(today);
  const year = new Date(today.getFullYear(), 0, 1);
  return [
    { name: t('dates.this_month'), dates: { from: month, to: addMonths(month, 1) } },
    { name: t('dates.last_month'), dates: { from: addMonths(month, -1), to: month } },
    { name: t('dates.this_year'), dates: { from: year, to: addMonths(year, 12) } },
    { name: t('dates.last_year'), dates: { from: addMonths(year, -12), to: year } },
  ];
}
