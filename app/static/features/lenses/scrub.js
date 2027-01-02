// The scrubber of a lens (ui.md#timeline, ui.md#bank): a head -- what the
// lens counts, Today -- over a track of a bar per week with a dashed line at
// today, and labels under it. The weeks with a day in the filter's dates are
// marked; a drag across the track makes the weeks it passes the dates, a
// click alone the week under it. A lens makes its scrubber once with
// `scrubber` and draws each week's bar.

import { timeNow } from '../../core/clock.js';
import { newEl, placeChildren } from '../../core/dom.js';
import { t } from '../../core/text.js';
import {
    MONTH, SHORT_MONTH_YEAR, addDays, dayStart, daysBetween, localDay, weekStartOf,
} from '../../core/format.js';
import { inDates } from '../../model/dates.js';
import { store } from '../../model/state.js';
import { selectFilter } from '../selection.js';
import { invalidateLenses } from './registry.js';

// The weeks' first days, from `first`'s week to `last`'s.
export function weeksBetween(first, last) {
  const weeks = [];
  for (let day = weekStartOf(first); day <= last; day = addDays(day, 7)) weeks.push(day);
  return weeks;
}

// The index of the week of `weeks` that holds `date`, or -1.
export function weekOf(weeks, date) {
  const week = Math.floor(daysBetween(weeks[0], date) / 7);
  return week >= 0 && week < weeks.length ? week : -1;
}

// The labels under the track, from the first week's first day to the last
// week's: every 1 January ('years'), or every month's first day, the first
// one and each January with the year ('months').
function labelsOf(weeks, by) {
  const step = by === 'years' ? 12 : 1;
  const labels = [];
  for (let day = new Date(weeks[0].getFullYear(), by === 'years' ? 0 : weeks[0].getMonth(), 1);
    day <= weeks.at(-1); day = new Date(day.getFullYear(), day.getMonth() + step, 1)) {
    if (day < weeks[0]) continue;
    const text = by === 'years' ? String(day.getFullYear())
      : !labels.length || !day.getMonth() ? SHORT_MONTH_YEAR.format(day) : MONTH.format(day);
    labels.push({ day, text });
  }
  return labels;
}

const pickedDates = () => store.getState().filter.dates;

// Dates that don't hold `date` leave the filter.
export function leaveDatesWithout(date) {
  if (!inDates(date, pickedDates())) selectFilter({ dates: null });
}

// The scrubber of the lens `lens`, its element `el` placed by the lens;
// `meta` says how to read its bars, `track` is a class of its track's
// besides `scrub__track`, `onToday` what Today does besides dropping
// dates without today. `render` draws it: its `title`, the
// `weeks` (their first days), `today`, each week's bar from `bar(i, kept)`
// (the element it had, kept by its day, or none yet) and the `labels`,
// 'years' or 'months'.
export function scrubber({ lens, meta = null, track = null, onToday = null }) {
  const titleEl = newEl('span', 'label');
  const todayBtn = newEl('button', 'tool label push', t('cal.today'));
  todayBtn.type = 'button';
  const head = newEl('div', 'scrub__head');
  head.append(titleEl, ...(meta ? [newEl('span', 'meta', meta)] : []), todayBtn);
  const trackEl = newEl('div', track ? `scrub__track ${track}` : 'scrub__track');
  trackEl.title = t('scrub.drag');
  const labelsEl = newEl('div', 'scrub__years');
  const todayEl = newEl('span', 'scrub__today');
  const el = newEl('div', 'scrub');
  el.append(head, trackEl, labelsEl);

  let weeks = [];
  let barEls = new Map(); // a week's first day -> its bar
  let brushFrom = null; // the week a drag started on, by its index

  // Where `date` falls along the track, in percent.
  const trackPos = date => daysBetween(weeks[0], date) / (weeks.length * 7) * 100;

  // The weeks with a day in `dates` marked on the track (none for null).
  function mark(dates) {
    trackEl.classList.toggle('has-range', !!dates);
    for (const [i, bar] of [...barEls.values()].entries()) {
      const picked = dates && (!dates.to || weeks[i] < dates.to) && (!dates.from || addDays(weeks[i], 7) > dates.from);
      bar.classList.toggle('is-in', !!picked);
    }
  }

  function render({ title, weeks: shown, today, bar, labels }) {
    weeks = shown;
    titleEl.textContent = title;
    const bars = new Map();
    for (const [i, day] of weeks.entries()) {
      const key = localDay(day);
      const el = bar(i, barEls.get(key));
      el.classList.toggle('is-future', day > today);
      bars.set(key, el);
    }
    barEls = bars;
    todayEl.style.left = `${trackPos(today)}%`;
    placeChildren(trackEl, [...bars.values(), todayEl]);
    labelsEl.replaceChildren(...labelsOf(weeks, labels).map(({ day, text }) => {
      const label = newEl('span', 'label scrub__year', text);
      label.style.left = `${trackPos(day)}%`;
      return label;
    }));
    mark(pickedDates());
  }

  function weekAt(ev) {
    const rect = trackEl.getBoundingClientRect();
    const week = Math.floor((ev.clientX - rect.left) / rect.width * weeks.length);
    return Math.min(Math.max(week, 0), weeks.length - 1);
  }

  function brushDates(ev) {
    const [first, last] = [brushFrom, weekAt(ev)].sort((a, b) => a - b);
    return { from: weeks[first], to: addDays(weeks[last], 7) };
  }

  trackEl.addEventListener('pointerdown', ev => {
    if (ev.button !== 0 || !weeks.length) return;
    trackEl.setPointerCapture(ev.pointerId);
    brushFrom = weekAt(ev);
    mark(brushDates(ev));
  });

  trackEl.addEventListener('pointermove', ev => {
    if (brushFrom !== null) mark(brushDates(ev));
  });

  trackEl.addEventListener('pointerup', ev => {
    if (brushFrom === null) return;
    const dates = brushDates(ev);
    brushFrom = null;
    selectFilter({ dates });
  });

  trackEl.addEventListener('pointercancel', () => {
    brushFrom = null;
    mark(pickedDates());
  });

  todayBtn.addEventListener('click', () => {
    leaveDatesWithout(dayStart(timeNow()));
    onToday?.();
    invalidateLenses(lens);
  });

  return { el, render };
}
