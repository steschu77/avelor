// What a topic's blueprint asks (vault.md#topic, panel.md#blueprint), as the
// parts of its page (features/lenses/topic-page.js): its facts, each edited in
// place (features/facts.js); how far it is, and the gaps its checks found
// (`checksOf`, model/blueprint.js); what comes next (`nextOf`,
// model/topics.js); its expected documents. A row opens what it is about on a
// click; an expected document has Find, which picks one of the topic's members
// to meet it; a trip's nights and journeys missing have Add (features/gaps.js).

import { newEl, pressable } from '../core/dom.js';
import { DATE_FORMAT, amountText, shortDate, signedAmount } from '../core/format.js';
import { t } from '../core/text.js';
import { idDocumentOf, idDocumentState } from '../model/id-documents.js';
import { topics } from '../model/entities.js';
import { factsOf, membersOf } from '../model/blueprint.js';
import { TASK_STATUSES } from '../model/calendar.js';
import { setTopic } from '../model/structure.js';
import { zoneName } from '../model/trip.js';
import { KIND_ICONS, docIcon, iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { toolButton } from '../ui/toolbar.js';
import { linkChip, linkTarget } from './chips.js';
import { factEl, newFactEl } from './facts.js';
import { fillGap, gapText } from './gaps.js';
import { selectDocument } from './selection.js';

// The facts of the topic `ctx` (`{ id, topic, writable }`), as rows
// (`drawRows`) each edited in place; the budget says what of it is `spent`
// (`checksOf`'s `progress.budget`).
export function factRows(ctx, { budget }) {
  const { id, topic, writable } = ctx;
  const facts = factsOf(topic).map(fact => [`${id}\n${fact.name}`,
    factEl(fact, ctx, fact.name === 'budget' && budget ? t('bp.spent', { amount: amountText(budget.spent) }) : null)]);
  if (writable) facts.push([`${id}\n`, newFactEl(ctx)]);
  return facts;
}

// How far the topic is, a part per check; while a trip's days are open, what
// its sketch will need (`later`).
export function progressText({ progress, later }) {
  return [progressOf(progress), later && laterText(later)].filter(Boolean).join(' \u00b7 ');
}

function progressOf({ nights, journeys, 'id-documents': idDocuments, documents, payments, steps }) {
  return [
    nights && t('bp.progress.nights', { at: nights[0], n: nights[1] }),
    journeys && t('bp.progress.journeys', { at: journeys[0], n: journeys[1] }),
    idDocuments && t('bp.progress.id_documents', { at: idDocuments[0], n: idDocuments[1] }),
    documents && t('bp.progress.documents', { at: documents[0], n: documents[1] }),
    payments && t('bp.progress.payments', { at: payments[0], n: payments[1] }),
    steps && t('bp.progress.steps', { at: steps[0], n: steps[1] }),
  ].filter(Boolean).join(' \u00b7 ');
}

function laterText({ nights, journeys }) {
  const parts = [nights && t('bp.later.nights', { n: nights }), journeys && t('bp.later.journeys', { n: journeys })].filter(Boolean);
  return parts.length ? t('bp.later', { parts: parts.join(', ') }) : t('bp.later_none');
}

// ----------------------------------------------------------------------------
// A line of a part: its icon, its text with a note under it (the rule that
// found a gap first), and at the right what acts on it, or its day or amount.
export function itemEl(icon, title, sub, { gap = false, rule = null, action = null, open = null } = {}) {
  const item = newEl('div', 'bp__item' + (gap ? ' bp__item--gap' : ''));
  const text = newEl('span', 'bp__text', title);
  const note = newEl('span', 'meta bp__sub');
  if (rule) note.append(newEl('span', 'bp__rule', rule), sub ? ` \u00b7 ${sub}` : '');
  else if (sub) note.append(sub);
  if (note.hasChildNodes()) text.append(note);
  item.append(iconEl(icon), text, action ?? newEl('span'));
  if (open) {
    item.classList.add('bp__item--open');
    pressable(text).addEventListener('click', open);
  }
  return item;
}

const WARNING = '#i-warning';
const dayText = day => (day ? DATE_FORMAT.format(day) : '');

// How to know an expected document (vault.md#topic): its type, its
// label, how recent it must be.
function howToKnow(expected) {
  return [expected.type, expected.label, expected.within && t('bp.within', { within: expected.within })]
    .filter(Boolean).join(', ');
}

// The part Documents: each expected document, met while it has a pick and the
// checks find no gap of it (`missing`), its name and how to know one, the
// entries Find picked for it as chips with an x that takes the pick off again
// (`by` without it, the key gone once empty), and Find; picks no longer in
// the vault left out.
export function documentRows(ctx, missing) {
  const { id, topic, writable } = ctx;
  const gaps = new Set(missing.filter(gap => gap.rule === 'documents').map(gap => gap.index));
  const unpick = (index, pick) => writeExpected(id, index, expected => {
    const next = { ...expected, by: (expected.by ?? []).filter(other => other !== pick) };
    if (!next.by.length) delete next.by;
    return next;
  });
  return topic.documents.map((expected, index) => {
    const name = expected.name || t('bp.document');
    const action = newEl('span', 'bp__picks');
    const picks = (expected.by ?? []).filter(linkTarget);
    for (const pick of picks) {
      action.append(linkChip(pick, { onRemove: writable ? () => unpick(index, pick) : null }));
    }
    if (writable) action.append(toolButton(t('bp.find'), t('bp.find_title', { name }), btn => findDocument(btn, ctx, index), '', `find:${index}`));
    const met = picks.length > 0 && !gaps.has(index);
    return itemEl(met ? '#i-checkmark' : WARNING, name, howToKnow(expected), { gap: !met, action });
  });
}

// A gap the checks found (`checksOf`'s `missing`).
export function gapRow(gap, ctx) {
  if (TRIP_RULES[gap.rule]) return tripGapRow(gap, ctx);
  if (gap.rule === 'documents') {
    const { expected, index, stale } = gap;
    const name = expected.name || t('bp.document');
    const how = howToKnow(expected);
    const action = ctx.writable
      ? toolButton(t('bp.find'), t('bp.find_title', { name }), btn => findDocument(btn, ctx, index), '', `gap-find:${index}`)
      : null;
    return itemEl(WARNING, stale ? t('bp.too_old', { name }) : t('bp.none_yet', { name }), how,
      { gap: true, rule: t('types.documents'), action });
  }
  if (gap.rule === 'payments') {
    const { payment, due } = gap;
    return itemEl(WARNING, t('bp.not_paid', { what: paymentText(payment) }), t('timeline.due', { day: dayText(due) }),
      { gap: true, rule: t('dash.card.payments') });
  }
  if (gap.rule === 'budget') {
    return itemEl(WARNING, t('bp.over_budget', { amount: amountText(gap.spent - gap.budget) }),
      t('count.of_total', { at: amountText(gap.spent), n: amountText(gap.budget) }), { gap: true, rule: t('bp.rule.budget') });
  }
  const { doc } = gap;
  return itemEl(WARNING, doc.title || t('untitled'), t('timeline.due', { day: dayText(doc.due) }),
    { gap: true, rule: t('bp.rule.deadlines'), open: () => selectDocument(doc.doc_id) });
}

const TRIP_RULES = {
  nights: t('props.nights'), journeys: t('bp.rule.journeys'), tickets: t('bp.rule.tickets'), 'id-documents': t('bp.rule.id_documents'),
};

// A gap of a trip (`tripGaps`, model/trip.js): nights or a journey missing,
// with Add, the menu that fills it (`fillGap`); else what it is about a
// click away: the event, or the open task linked to a planned journey, which the
// row names instead.
function tripGapRow(gap, { id }) {
  const rule = gap.kind === 'outside' ? t('bp.rule.days') : TRIP_RULES[gap.rule];
  const opens = doc => ({ gap: true, rule, open: () => selectDocument(doc.doc_id) });
  const adds = title => ({ gap: true, rule, action: toolButton(t('timeline.add'), title, btn => fillGap(btn, id, gap)) });
  const name = doc => doc.title || t('untitled');
  switch (gap.kind) {
    case 'night':
    case 'missing': {
      const { title, when } = gapText(gap);
      return itemEl(WARNING, title, when, adds(gap.kind === 'night' ? t('timeline.add_stay') : t('timeline.add_journey')));
    }
    case 'planned': {
      const { doc, task } = gap;
      if (task) {
        const due = !isNaN(task.due) && task.due ? t('timeline.due', { day: dayText(task.due) }) : null;
        return itemEl(KIND_ICONS.task.icon, name(task), [t('bp.for_planned', { name: name(doc) }), due].filter(Boolean).join(' \u00b7 '),
          opens(task));
      }
      return itemEl(WARNING, t('bp.not_booked', { name: name(doc) }), t('bp.planned_on', { day: dayText(doc.date) }), opens(doc));
    }
    case 'apart': {
      const { arrive, leave } = gap.issue;
      return itemEl(WARNING, t('bp.dont_meet', { a: name(arrive.doc), b: name(leave.doc) }),
        t('bp.arrives_leaves', { to: arrive.place, from: leave.place }), opens(leave.doc));
    }
    case 'zones': {
      const { place, arrive, leave } = gap.issue;
      const args = { a: name(arrive.doc), arrived: zoneName(arrive.zone), b: name(leave.doc), zone: zoneName(leave.zone) };
      return itemEl(WARNING, place ? t('bp.zones_differ_in', { place }) : t('bp.zones_differ'),
        leave.doc.event.type === 'activity' ? t('bp.zones_is', args) : t('bp.zones_leaves', args),
        opens(leave.doc));
    }
    case 'ticket':
      return itemEl(WARNING, t('bp.no_ticket', { name: name(gap.doc) }), t('bp.booking_ref', { reference: gap.doc.event.booking }), opens(gap.doc));
    case 'id-document': {
      const { holder, item, task } = gap;
      const what = idDocumentOf(item.type, holder.title || t('untitled'));
      if (task) {
        const due = !isNaN(task.due) && task.due ? t('timeline.due', { day: dayText(task.due) }) : null;
        return itemEl(KIND_ICONS.task.icon, name(task), [t('bp.for', { what }), due].filter(Boolean).join(' \u00b7 '), opens(task));
      }
      return itemEl(WARNING, t('bp.runs_out', { what, date: DATE_FORMAT.format(idDocumentState(item).expiry) }), null, opens(holder));
    }
    default:
      return itemEl(WARNING, name(gap.doc), t('bp.outside_days', { day: dayText(gap.doc.date) }), opens(gap.doc));
  }
}

const STATUS = new Map(TASK_STATUSES);

// A next step (`nextOf`, model/topics.js) in words: what it is, and its day, a
// recurring payment's after its amount.
export function nextText({ doc, payment, recurring, event, amount, day }) {
  const due = day && t('timeline.due', { day: shortDate(day) });
  if (doc) return { title: doc.title || t('untitled'), note: due ?? '' };
  if (payment) return { title: paymentText(payment), note: due ?? t('bp.awaited') };
  if (recurring) return { title: recurring.title || t('untitled'), note: `${signedAmount(amount)} \u00b7 ${shortDate(day)}` };
  return { title: event.title || t('untitled'), note: shortDate(day) };
}

// Its row: a task's status under it, unless it is still to do. An awaited
// payment is no entity, so nothing opens.
export function nextRow(next) {
  const { title, note } = nextText(next);
  const entity = next.doc ?? next.recurring ?? next.event;
  const status = next.doc?.task.status;
  return itemEl(docIcon(entity) || KIND_ICONS.statement.icon, title, status && status !== 'todo' ? STATUS.get(status) ?? status : null, {
    action: newEl('span', `bp__sum${next.overdue ? ' is-missing' : ''}`, note),
    open: entity && (() => selectDocument(entity.doc_id)),
  });
}

// A payment expected, with its amount: "Deposit, 200.00".
function paymentText(payment) {
  const name = payment.name || t('bp.a_payment');
  return payment.amount != null ? `${name}, ${amountText(payment.amount)}` : name;
}

// Write the expected document `index` of the topic `id` as
// `change(expected)` makes it, from its block as the host last pushed it.
function writeExpected(id, index, change) {
  const topic = topics.get(id)?.topic;
  if (!topic?.documents) return;
  setTopic(id, { ...topic, documents: topic.documents.map((expected, i) => (i === index ? change(expected) : expected)) });
}

// Find: the topic's entries to pick the one that meets the expected
// document `index`; the pick is written into its `by`.
function findDocument(anchor, { id, topic }, index) {
  const expected = topic.documents[index];
  const by = new Set(expected.by ?? []);
  const members = membersOf(id).filter(doc => !by.has(doc.doc_id) && !doc.task)
    .sort((a, b) => (b.date?.getTime() ?? 0) - (a.date?.getTime() ?? 0));
  const items = members.map(doc => ({
    label: doc.title || t('untitled'), icon: docIcon(doc),
    desc: doc.date ? DATE_FORMAT.format(doc.date) : '',
    run: () => writeExpected(id, index, d => ({ ...d, by: [...(d.by ?? []), doc.doc_id] })),
  }));
  showMenu(anchor, items.length ? items : [{ label: t('bp.no_entries'), dim: true }],
    { head: t('bp.meets', { name: expected.name || t('bp.document') }), filter: { placeholder: t('bp.filter_entries') } });
}
