import { equal, test } from './harness.js';
import { datesKey, datesText, inDates, namedDates } from '../../static/model/dates.js';

const day = (y, m, d) => new Date(y, m - 1, d);

test('a date in the dates: the last day whole, an open end, none at all', () => {
  const dates = { from: day(2026, 6, 1), to: day(2026, 7, 1) };
  const last = new Date(2026, 5, 30, 23, 59);
  equal([day(2026, 5, 31), day(2026, 6, 1), last, day(2026, 7, 1)].map(date => inDates(date, dates)), [false, true, true, false]);
  equal([inDates(last, { from: dates.to, to: null }), inDates(last, { from: null, to: dates.to })], [false, true]);
  equal([undefined, null, new Date('')].map(date => [inDates(date, { from: null, to: dates.to }), inDates(date, null)]), [[false, true], [false, true], [false, true]]);
});

test('dates in words', () => {
  const text = (from, to) => datesText({ from, to });
  equal([text(day(2026, 6, 1), day(2026, 7, 1)), text(day(2026, 12, 1), day(2027, 1, 1)), text(day(2026, 1, 1), day(2027, 1, 1))], ['June 2026', 'December 2026', '2026']);
  equal([text(day(2026, 6, 1), null), text(null, day(2026, 12, 7))], ['dates.since', 'dates.until']);
  equal(text(day(2026, 11, 2), day(2026, 12, 7)).replace(/\s/g, ' '), 'Nov 2 \u2013 Dec 6, 2026');
});

test('the dates to pick by name, over a new year', () => {
  equal(namedDates(day(2027, 1, 31)).map(({ dates }) => datesKey(dates)), [
    '2027-01-01/2027-02-01', '2026-12-01/2027-01-01', '2027-01-01/2028-01-01', '2026-01-01/2027-01-01',
  ]);
});
