// The Topics lens's data (ui.md#topics-lens): the groups of its tiles
// (`topicGroups`), what comes next for a topic (`nextOf`) and its money
// (`moneyOf`).

import { timeNow } from '../core/clock.js';
import { addDays, dayStart, parseDate } from '../core/format.js';
import { cents, expectedIn, recurringPaymentsIn, topicTransactions } from './bank.js';
import { kindOf, membersOf } from './blueprint.js';
import { eventsBetween } from './calendar.js';
import { entityById, me, parseContact, topicsInOrder, topicsOf } from './entities.js';
import { circleOf } from './people.js';

const PROJECTS = new Set(['project', 'travel']);

// Whether the topic's block names an owner, and none of them is the user or
// of the household.
function isOthers(topic) {
  const owners = topic?.owner ?? [];
  return owners.length > 0 && !owners.some(ref => {
    const { id } = parseContact(String(ref));
    return id && (id === me() || circleOf(entityById(id)) === 'household');
  });
}

// The topics by group, each in the vault panel's order: the `projects`, with
// the trips; of the others `ours` and `others`, by their owner; `gone`, all
// that is archived.
export function topicGroups() {
  const groups = { projects: [], ours: [], others: [], gone: [] };
  for (const topic of topicsInOrder()) {
    const group = topic.archived ? 'gone'
      : PROJECTS.has(kindOf(topic.topic)?.name ?? 'project') ? 'projects'
        : isOthers(topic.topic) ? 'others' : 'ours';
    groups[group].push(topic);
  }
  return groups;
}

// ----------------------------------------------------------------------------
// How far ahead an event or a recurring payment is looked for.
const AHEAD_DAYS = 2 * 366;

// What comes next for the topic `id`, `checks` what its checks found
// (`checksOf`), by day, those without one last, each with its `day` and
// whether it is `overdue`: its open tasks (`doc`), the payments awaited
// (`payment`), the next of each of its recurring payments (`recurring`, with
// its `amount`) and the next event to start (`event`), of a day's a timed one
// before one that is all day, a trip's flight before its hotel. What stands
// under Missing isn't here; a flight without its ticket is, as only the ticket
// is missing.
export function nextOf(id, checks, now = timeNow()) {
  const today = dayStart(now);
  const missing = new Set(checks.missing.flatMap(gap => [gap.task, gap.payment, gap.kind === 'ticket' ? null : gap.doc]));
  const dayOf = date => (date && !isNaN(date) ? dayStart(date) : null);
  const items = checks.next.filter(item => !missing.has(item.doc ?? item.payment))
    .map(item => ({ ...item, day: dayOf(item.doc ? item.doc.due : item.due) }));

  const until = addDays(today, AHEAD_DAYS);
  for (const recurring of recurringPaymentsIn()) {
    if (!topicsOf(recurring).includes(id)) continue;
    const next = expectedIn([recurring], until).find(entry => entry.day >= today);
    if (next) items.push({ recurring, amount: next.amount, day: next.day });
  }

  const events = membersOf(id)
    .filter(doc => doc.event && doc.date && doc.event.status !== 'cancelled' && !missing.has(doc));
  const ahead = eventsBetween(now, until, events).filter(event => event.date >= today);
  const event = ahead.find(({ all_day, date }) => !all_day && dayStart(date) <= dayStart(ahead[0].date)) ?? ahead[0];
  if (event) items.push({ event, day: dayStart(event.date) });

  return items.map(item => ({ ...item, overdue: Boolean(item.day && item.day < today) }))
    .sort((a, b) => (a.day?.getTime() ?? Infinity) - (b.day?.getTime() ?? Infinity) || 0);
}

// ----------------------------------------------------------------------------
// The money of the topic `id` (its block `topic`), from its transactions but
// transfers (`topicTransactions`): `newest`, the last four; against its
// budget, `{ budget, spent }`, else the sum of the newest one's year,
// `{ year, sum }`. Null without a transaction and a budget.
export function moneyOf(id, topic) {
  const entries = topicTransactions(id)
    .map(entry => ({ ...entry, day: parseDate(entry.transaction.date) }))
    .sort((a, b) => (b.day?.getTime() ?? 0) - (a.day?.getTime() ?? 0));
  const sumOf = list => list.reduce((sum, { transaction }) => sum + cents(transaction.amount), 0) / 100;
  const newest = entries.slice(0, 4);
  const budget = Number(topic?.facts?.budget);
  if (Number.isFinite(budget) && budget > 0) return { budget, spent: 0 - sumOf(entries), newest };
  if (!entries.length) return null;
  const year = entries[0].day?.getFullYear() ?? null;
  return { year, sum: sumOf(entries.filter(({ day }) => (day?.getFullYear() ?? null) === year)), newest };
}
