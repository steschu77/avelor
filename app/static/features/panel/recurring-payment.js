// A recurring payment's card (panel.md#a-recurring-card), three blocks of the
// entity's card (`registerCardBlock`): above its details the amount each
// time, how often, a year's and the category (`recurringPaymentSum`); under them its
// occurrences newest first, as far as its account's statements go
// (`occurrences`, model/bank.js) -- paid with the transaction's chip, off with
// an offer to take the transaction's amount from that day on, missed, and the
// recurring payment's other transactions as extras (`recurringPaymentOccurrences`);
// then the account's transactions that may join it (`recurringPaymentLoose`).
// None shows on another entity's card. Its fields are the details'
// (`recurringPaymentFields`, features/panel/details.js). New recurring
// payment makes one from a transaction (`newRecurringPayment`).

import { accEl, titled } from '../../core/dom.js';
import { DAY_MONTH, DAY_SHORT_MONTH, MONTH_YEAR, dayStart, localDay, parseDate, signedAmount, signedMoney } from '../../core/format.js';
import { newGroup, rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { entities } from '../../model/entities.js';
import {
  amountOn, fittingTransactions, howOften, looseTransactions, occurrences, partyName, perYear, statementsEnd, transactionDay,
  withAmount, withFrom,
} from '../../model/bank.js';
import { openNew } from '../../model/new-entry.js';
import { scheduleLine } from '../../model/schedule.js';
import { showError } from '../../model/state.js';
import { setRecurringPaymentLocal, setTransactionRecurringPaymentLocal } from '../../model/structure.js';
import { linkChip } from '../chips.js';
import { selectTransaction } from '../selection.js';
import { registerCardBlock } from './panel.js';

const STATES = { paid: t('occurrence.paid'), off: t('occurrence.off'), missed: t('occurrence.missed'), extra: t('occurrence.extra') };
const STATE_COUNTS = {
  paid: n => t('occurrence.count_paid', { n }),
  off: n => t('occurrence.count_off', { n }),
  missed: n => t('occurrence.count_missed', { n }),
  extra: n => t('occurrence.count_extra', { n }),
};

// The amount each time (as of today), how often, a year's and the category.
function recurringPaymentSum(doc) {
  if (!doc?.['recurring-payment']) return null;
  const currency = entities.get(doc['recurring-payment'].account)?.['bank-account']?.currency;
  const amount = amountOn(doc, new Date()) ?? 0;
  const times = perYear(doc);
  const facts = [howOften(doc), times != null ? t('recurring.a_year', { amount: signedAmount(amount * times) }) : null, doc['recurring-payment'].category];
  return [accEl('span', 'figure figure--lg', signedMoney(amount, currency)),
    accEl('span', 'meta', facts.filter(Boolean).join(' \u00b7 '))];
}

// The occurrences, newest first, under a head counting them.
function recurringPaymentOccurrences(doc) {
  if (!doc?.['recurring-payment']) return null;
  const list = occurrences(doc);
  const end = statementsEnd(doc['recurring-payment'].account);
  const counts = Object.keys(STATES).map(state => {
    const n = list.filter(occurrence => occurrence.state === state).length;
    return n ? STATE_COUNTS[state](n) : null;
  });
  const head = accEl('div', 'occurrences__head');
  head.append(accEl('span', 'label', t('occurrence.head')),
    accEl('span', 'meta', [end ? t('occurrence.to', { day: DAY_SHORT_MONTH.format(end) }) : null, ...counts].filter(Boolean).join(' \u00b7 ')));
  if (!list.length) return [head, accEl('span', 'meta', t('occurrence.none'))];
  return [head, ...list.map(occurrence => renderOccurrence(doc, occurrence))];
}

// One occurrence: its day, its state, the transaction that paid it (a chip
// that selects it, its x taking it out while its statement can be written),
// and an off one's offer while the recurring payment can be written.
function renderOccurrence(doc, { day, state, transaction, statement }) {
  const row = accEl('div', 'list-row occurrence');
  const flagged = state === 'off' || state === 'missed';
  const stateEl = accEl('span', flagged ? 'chip chip--danger' : 'meta', STATES[state]);
  if (state === 'off') stateEl.title = t('occurrence.off_title');
  row.append(accEl('span', 'meta', DAY_MONTH.format(day)), stateEl);
  if (!transaction) {
    row.append(accEl('span', 'meta', t('occurrence.no_transaction')), accEl('span'));
    return row;
  }
  const paidOn = parseDate(transaction.date);
  const label = [paidOn ? DAY_SHORT_MONTH.format(paidOn) : null, signedAmount(transaction.amount ?? 0)].filter(Boolean).join(' \u00b7 ');
  const takeOut = () => setTransactionRecurringPaymentLocal([{ id: statement.doc_id, transaction: transaction.id }], null);
  row.append(linkChip(statement.doc_id, {
    label, onSelect: () => selectTransaction(statement.doc_id, transaction.id), onRemove: statement.writable ? takeOut : null,
  }), accEl('span'));
  if (state === 'off' && doc.writable) row.append(renderOffer(doc, day, transaction.amount ?? 0));
  return row;
}

// "-72.15 since November 2026: take it as the amount?" and Take it, which
// adds the amount from the occurrence's day on (`withAmount`).
function renderOffer(doc, day, amount) {
  const offer = accEl('span', 'occurrence__offer');
  const take = accEl('button', 'tool label', t('occurrence.take'));
  take.type = 'button';
  take.title = t('occurrence.take_title', { day: DAY_SHORT_MONTH.format(day) });
  take.addEventListener('click', () => setRecurringPaymentLocal(doc.doc_id, withAmount(doc['recurring-payment'], localDay(day), amount)));
  const since = MONTH_YEAR.format(day);
  offer.append(accEl('span', 'note', t('occurrence.offer', { amount: signedAmount(amount), since })), take);
  return offer;
}

// Not in it: the account's transactions in no recurring payment that may
// belong to it (`looseTransactions`), its party's, then those of a similar
// name under their names, each added with its "+" -- one from before From
// moving From to its day (`withFrom`) in the same step -- and Add those that
// fit (`fittingTransactions`) while one fits. Shown while one can be added.
function recurringPaymentLoose(doc) {
  if (!doc?.['recurring-payment'] || !doc.writable) return null;
  const writable = recurringPayment => looseTransactions(recurringPayment).filter(entry => entry.statement.writable);
  const loose = writable(doc);
  if (!loose.length) return null;
  const join = (entries, step) => setTransactionRecurringPaymentLocal(
    entries.map(entry => ({ id: entry.statement.doc_id, transaction: entry.transaction.id })), doc.doc_id, step);
  const add = entry => {
    const recurring = entities.get(doc.doc_id)?.['recurring-payment'];
    if (!recurring) return;
    const step = newGroup('recurring-payment');
    const day = localDay(entry.day);
    if (day < localDay(parseDate(recurring.from))) setRecurringPaymentLocal(doc.doc_id, withFrom(recurring, day), step);
    join([entry], step);
  };
  const head = accEl('div', 'occurrences__head');
  head.append(accEl('span', 'label', t('loose.head')));
  const fit = fittingTransactions(doc, loose);
  if (fit.length) {
    const all = accEl('button', 'tool label push', t('loose.fit'));
    all.type = 'button';
    all.title = t('loose.fit_title', { n: fit.length });
    all.addEventListener('click', () => {
      const now = entities.get(doc.doc_id);
      const fitting = now ? fittingTransactions(now, writable(now)) : [];
      if (fitting.length) join(fitting, newGroup('recurring-payment'));
    });
    head.append(all);
  }
  const same = loose.filter(entry => entry.same);
  const similar = loose.filter(entry => !entry.same);
  const parts = [head, ...same.map(entry => looseRow(entry, () => add(entry)))];
  if (similar.length) {
    const names = accEl('div', 'loose__similar');
    names.append(accEl('span', 'label', t('loose.similar')), accEl('span', 'meta', [...new Set(similar.map(entry => entry.name))].join(', ')));
    parts.push(names, ...similar.map(entry => looseRow(entry, () => add(entry))));
  }
  return parts;
}

// A transaction that may join: its "+", which adds it (`onAdd`), its day,
// name and memo, and amount.
function looseRow(entry, onAdd) {
  const row = accEl('div', 'list-row loose');
  const add = accEl('button', 'chip chip--action', '+');
  add.type = 'button';
  titled(add, t('loose.add_it'));
  add.addEventListener('click', onAdd);
  const { transaction } = entry;
  const cell = accEl('span', 'bank__cell');
  cell.append(accEl('span', 'row-title', entry.name || transaction.title || ''),
    accEl('span', 'meta bank__detail', transaction.memo || transaction.title || ''));
  row.append(add, accEl('span', 'meta', DAY_MONTH.format(entry.day)), cell,
    accEl('span', 'bank__amount', signedAmount(transaction.amount ?? 0)));
  return row;
}

// New recurring payment, from a transaction's card (features/panel/transaction.js):
// made at once with what the transaction gives -- its party as the title and
// the party, its account, monthly on its day, from that day, its amount --
// and with the transaction in it, one step; its card shows as a new one
// (`openNew`).
export function newRecurringPayment(statement, transaction) {
  const day = transactionDay(transaction) ?? dayStart(new Date());
  const from = localDay(day);
  const party = partyName(transaction).trim();
  const recurring = {
    account: statement.statement.account,
    ...(party && { party }),
    schedule: [scheduleLine({ period: 'month', day: day.getDate() }, day)],
    from,
    amounts: [{ from, amount: transaction.amount ?? 0 }],
  };
  const title = party || transaction.title?.trim() || t('kind.recurring_payment');
  const step = newGroup('recurring-payment');
  rpcCall('create_recurring_payment', { title, recurring_payment: recurring, projects: [], labels: [] }, { step }).then(({ id }) => {
    setTransactionRecurringPaymentLocal([{ id: statement.doc_id, transaction: transaction.id }], id, step);
    openNew(id);
  }, e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

registerCardBlock('head', 'pane-section pane-section--ruled card-amount', recurringPaymentSum);
registerCardBlock('details', 'pane-section occurrences', recurringPaymentOccurrences);
registerCardBlock('details', 'pane-section occurrences', recurringPaymentLoose);
