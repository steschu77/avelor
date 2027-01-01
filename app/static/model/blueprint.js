// The shipped blueprints, the kinds of topics (vault.md#topic,
// blueprints.rs), from the page's data block (#blueprints, page.rs): what New
// topic offers, a topic's kind (`kindOf`), its icon and how it ends, and the
// block a topic of one starts with. A topic's facts as its header shows them
// (`factsOf`), and what its checks find (`checksOf`): the gaps, the next
// steps and how far it is.

import { $ } from '../core/dom.js';
import { addDays, addMonths, dayStart, parseDate } from '../core/format.js';
import { t } from '../core/text.js';
import { entities, topics, topicsOf } from './entities.js';
import { transactionInTopic, cents, pairOf } from './bank.js';
import { linkedIds } from './links.js';
import { tripGaps } from './trip.js';

export const BLUEPRINTS = JSON.parse($('blueprints')?.textContent || '[]');

// The checks a trip's route and its travelers' ID documents answer (`tripGaps`).
const TRIP_CHECKS = ['nights', 'journeys', 'tickets', 'id-documents'];

// The shipped blueprint `name`, if there is one.
function blueprintOf(name) {
  return BLUEPRINTS.find(blueprint => blueprint.name === name) ?? null;
}

// The kind of a topic by its block: its blueprint, or a general project
// without one, or with one the app doesn't know.
export function kindOf(topic) {
  return blueprintOf(topic?.blueprint) ?? blueprintOf('project');
}

export function kindIcon(topic) {
  return kindOf(topic)?.icon ?? '#i-folder';
}

// How a topic ends (its `ended.as`): as its menu asks, and once it has.
export const ENDS = {
  done: { ask: t('topic.end.done'), label: t('topic.ended.done') },
  sold: { ask: t('topic.end.sold'), label: t('topic.ended.sold') },
  gone: { ask: t('topic.end.gone'), label: t('topic.ended.gone') },
  died: { ask: t('topic.end.died'), label: t('topic.ended.died') },
};

// The block a new topic of `blueprint` starts with: its name and what it
// takes from it (its checks, its labels), so a release changes no topic.
export function newTopicBlock(blueprint) {
  const block = { blueprint: blueprint.name };
  if (blueprint.checks.length) block.checks = blueprint.checks;
  if (blueprint.labels.length) block.labels = blueprint.labels;
  return block;
}

// The block `topic` with the shipped `blueprint` put on, as a topic
// without one gets it: its name, and the checks and labels it brings that the
// block lacks; what the block has stays.
export function withBlueprint(topic, blueprint) {
  const block = newTopicBlock(blueprint);
  const union = (had = [], more = []) => [...new Set([...had, ...more])];
  const next = { ...topic, blueprint: block.blueprint };
  if (block.checks) next.checks = union(topic.checks, block.checks);
  if (block.labels) next.labels = union(topic.labels, block.labels);
  return next;
}

// Whether the topic's block has anything of its own to show.
function hasBlueprint(topic) {
  return Boolean(topic?.blueprint || topic?.owner?.length || topic?.ended || Object.keys(topic?.facts ?? {}).length
    || topic?.documents?.length || topic?.payments?.length || topic?.checks?.length);
}

// Whether the details of the topic `id` (its block `topic`) are
// unfolded (ui.md#preferences): as they were left for it, its id in
// `details_open` or `details_shut` (ids joined by commas), else unfolded
// for a topic with something to show there (`hasBlueprint`).
export function detailsOpen(prefs, id, topic) {
  if (idsOf(prefs.details_open).includes(id)) return true;
  if (idsOf(prefs.details_shut).includes(id)) return false;
  return hasBlueprint(topic);
}

// The preferences that keep the details of the topic `id` unfolded, or
// folded: its id in the one list, out of the other.
export function detailsPrefs(prefs, id, open) {
  const opened = idsOf(prefs.details_open).filter(other => other !== id);
  const shut = idsOf(prefs.details_shut).filter(other => other !== id);
  (open ? opened : shut).push(id);
  return { details_open: opened.join(','), details_shut: shut.join(',') };
}

const idsOf = list => (list ? list.split(',').filter(Boolean) : []);

// The facts the header shows, `{ name, label, type, value }` each: how and
// when the topic ended and its owner, keys of the block itself (`part`);
// its kind's, in its order, set or not; then its others, as text, but for
// those it had as a project, which stay what they were.
export function factsOf(topic) {
  const facts = topic?.facts ?? {};
  const kind = kindOf(topic);
  const named = kind?.facts ?? [];
  const known = new Set(named.map(fact => fact.name));
  const { ended, owner } = topic ?? {};
  const asProject = name => blueprintOf('project')?.facts.find(fact => fact.name === name);
  return [
    ...(ended ? [{ part: 'ended', name: ':ended', label: (ENDS[ended.as] ?? ENDS.gone).label, type: 'date', value: ended.on ?? null }] : []),
    ...(kind ? [{ part: 'owner', name: ':owner', label: kind.owner, type: 'contacts', value: owner ?? null }] : []),
    ...named.map(fact => ({ ...fact, value: facts[fact.name] ?? null })),
    ...Object.keys(facts).filter(name => !known.has(name))
      .map(name => ({ name, label: name, type: 'text', ...asProject(name), value: facts[name] })),
  ];
}

// `topic` with the contacts `owner`; none removes it.
export function withOwner(topic, owner) {
  const next = { ...topic, owner };
  if (!owner?.length) delete next.owner;
  return next;
}

// `topic` with the fact `name` set to `value`; null or empty removes it.
export function withFact(topic, name, value) {
  const facts = { ...(topic.facts ?? {}) };
  const empty = value == null || value === '' || (Array.isArray(value) && !value.length);
  if (empty) delete facts[name];
  else facts[name] = value;
  const next = { ...topic, facts };
  if (!Object.keys(facts).length) delete next.facts;
  return next;
}

// The calendar the topic `id` names (a trip's `calendar` fact), if it is
// still in the vault.
export function topicCalendar(id) {
  const calendar = topics.get(id)?.topic?.facts?.calendar;
  return entities.get(calendar)?.kind === 'calendar' ? calendar : null;
}

// The entities in the topic `id`.
export function membersOf(id) {
  return [...entities.values()].filter(doc => topicsOf(doc).includes(id));
}

// What the topic `id` has spent: its transactions, those linked into it
// (`transactionInTopic`), money out less money in, pending ones too;
// transfers between the vault's accounts count for nothing.
function spentIn(id) {
  let sum = 0;
  for (const statement of entities.values()) {
    for (const transaction of statement.statement?.transactions ?? []) {
      if (transactionInTopic(transaction, id) && !pairOf(transaction)) sum -= cents(transaction.amount);
    }
  }
  return sum / 100;
}

// Whether a transaction of the vault is linked to the entity `id`.
function paidFor(id) {
  if (!id) return false;
  for (const statement of entities.values()) {
    if ((statement.statement?.transactions ?? []).some(transaction => linkedIds(transaction).includes(id))) return true;
  }
  return false;
}

// A span (`90d`, `6w`, `3m`, `1y`) back from `day`; null if it isn't one.
function before(day, span) {
  const m = /^(\d+)\s*([dwmy])$/.exec(String(span ?? '').trim());
  if (!m) return null;
  const n = Number(m[1]);
  if (m[2] === 'd') return addDays(day, -n);
  if (m[2] === 'w') return addDays(day, -7 * n);
  return addMonths(day, -(m[2] === 'm' ? n : 12 * n));
}

const isOpenTask = doc => doc.task && doc.task.status !== 'done';
const byDay = day => item => day(item)?.getTime() ?? Infinity;

// What the checks of the topic `id` (its block `topic`) find on `today`:
// - `missing`: the gaps by their `rule` -- a trip's `nights`, `journeys` and
//   `tickets` first, in the order of its route, then its `id-documents`
//   (`tripGaps`, model/trip.js);
//   `documents`, an expected one not met or too old (`expected`, its
//   `index` for Find, `stale`); `payments`, one past its day not paid
//   (`payment`, `due`); `budget`, spent beyond it (`spent`, `budget`);
//   `deadlines`, an open task past its due day (`doc`);
// - `next`: the open tasks by their due days, those without one last, then
//   the payments awaited by their days, `{ doc }` or `{ payment, due }`;
// - `progress`: how far it is, by check: a trip's `nights` covered,
//   `journeys` booked and travelers whose `id-documents` hold, `documents` and `payments` as `[met, all]`, `budget` as
//   `{ spent, budget }`, `steps` as `[done, all]`;
// - `later`: while a trip's days are open, what its sketch will need.
export function checksOf(id, topic, today = dayStart(new Date())) {
  const checks = new Set(topic?.checks ?? []);
  const missing = [];
  const progress = {};
  const trip = TRIP_CHECKS.some(check => checks.has(check)) ? tripGaps(id, topic) : null;
  if (trip) {
    missing.push(...trip.gaps.filter(gap => checks.has(gap.rule)));
    for (const check of ['nights', 'journeys', 'id-documents']) {
      if (checks.has(check) && trip.progress[check]?.[1]) progress[check] = trip.progress[check];
    }
  }
  const tasks = membersOf(id).filter(doc => doc.task);
  const open = tasks.filter(isOpenTask);
  const dueOf = doc => (isNaN(doc.due) ? null : doc.due);
  open.sort((a, b) => byDay(dueOf)(a) - byDay(dueOf)(b));

  const documents = topic?.documents ?? [];
  if (checks.has('documents') && documents.length) {
    let met = 0;
    documents.forEach((expected, index) => {
      const by = (expected.by ?? []).map(doc_id => entities.get(doc_id)).filter(Boolean);
      const since = expected.within ? before(today, expected.within) : null;
      if (by.some(doc => !since || (doc.date && doc.date >= since))) met++;
      else missing.push({ rule: 'documents', expected, index, stale: by.length > 0 });
    });
    progress.documents = [met, documents.length];
  }

  const awaited = [];
  const payments = topic?.payments ?? [];
  if (payments.length) {
    let met = 0;
    for (const payment of payments) {
      if (paidFor(payment.for)) {
        met++;
        continue;
      }
      const due = parseDate(payment.due);
      awaited.push({ payment, due });
      if (checks.has('payments') && due && due < today) missing.push({ rule: 'payments', payment, due });
    }
    if (checks.has('payments')) progress.payments = [met, payments.length];
    awaited.sort((a, b) => byDay(item => item.due)(a) - byDay(item => item.due)(b));
  }

  const budget = Number(topic?.facts?.budget);
  if (checks.has('budget') && Number.isFinite(budget) && budget > 0) {
    const spent = spentIn(id);
    if (spent > budget) missing.push({ rule: 'budget', spent, budget });
    progress.budget = { spent, budget };
  }

  if (checks.has('deadlines')) {
    for (const doc of open) {
      if (dueOf(doc) && doc.due < today) missing.push({ rule: 'deadlines', doc });
    }
    if (tasks.length) progress.steps = [tasks.length - open.length, tasks.length];
  }

  return { missing, next: [...open.map(doc => ({ doc })), ...awaited], progress, later: trip?.later ?? null };
}
