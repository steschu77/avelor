// A transaction's card in the panel's transaction view:
// panel.md#transaction-card. Its topics have no x: they come from what it
// links to, or from its recurring payment.

import { timeNow } from '../../core/clock.js';
import { $, newEl, titled } from '../../core/dom.js';
import { DATE_FORMAT, DAY_MONTH_YEAR, amountText, parseDate, signedAmount, signedMoney } from '../../core/format.js';
import { t } from '../../core/text.js';
import { store } from '../../model/state.js';
import { entities, topics, topicsInOrder } from '../../model/entities.js';
import {
  TRANSACTION_TYPES, amountOn, howOften, ledger, linkTopics, pairCandidates, pairOf, partyName, partyNames,
  partyRef, recurringPaymentEnded, recurringPaymentOf, recurringPaymentsIn, similarNames, transactionDay,
  topicsThrough, transactionName, transactionOf,
} from '../../model/bank.js';
import { kindIcon } from '../../model/blueprint.js';
import { linkedIds } from '../../model/links.js';
import { panelMode } from '../../model/selection.js';
import { pairTransfer, setTransactionLink, setTransactionRecurringPayment, unpairTransfer } from '../../model/structure.js';
import { armedButton } from '../../ui/confirm.js';
import { KIND_ICONS, transactionIcon, iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { contactChip, entityChip, linkChip, linkTarget, pairChip, topicChips } from '../chips.js';
import { linkMenuChip } from '../linked.js';
import { newRecurringPayment } from './recurring-payment.js';

const cardEl = $('transaction-card');

// Drawn again while it is shown, whenever an entity, topic or thread
// changes: the link set comes back as the statement's `entity` event.
function renderTransactionCard(state) {
  if (panelMode(state) !== 'transaction') return;
  const statement = entities.get(state.selected_entity);
  const transaction = transactionOf(statement, state.selected_transaction);
  const account = entities.get(statement.statement.account);
  const fields = account?.['bank-account'] ?? {};
  const amount = transaction.amount ?? 0;
  const pending = transaction.status === 'pending';
  const pair = pairOf(transaction);
  const card = newEl('div', 'msg');

  const head = newEl('div', 'pane-section pane-section--ruled doc-head');
  const title = newEl('div', 'doc-head__title');
  title.append(iconEl(transactionIcon(pair, recurringPaymentOf(transaction))), newEl('span', 'doc-title', transactionName(transaction, pair)));
  const sub = newEl('div', 'doc-head__sub');
  const date = parseDate(transaction.date);
  const path = newEl('span', 'meta truncate-start', statement.path ?? '');
  path.title = statement.path ?? '';
  sub.append(newEl('span', 'label', date ? DATE_FORMAT.format(date) : ''), path);
  head.append(title, sub);

  const sum = newEl('div', 'pane-section pane-section--ruled card-amount');
  const status = [pending ? t('transaction.pending') : t('transaction.posted'), pair ? t('transaction.transfer') : TRANSACTION_TYPES.get(transaction.type)];
  sum.append(newEl('span', 'figure figure--lg', signedMoney(amount, fields.currency)),
    newEl('span', 'meta', status.filter(Boolean).join(' \u00b7 ')));
  card.append(head, sum, renderProps(statement, transaction, account, pair));

  const to = linkedIds(transaction);
  const through = linkTopics(transaction);
  if (through.length) {
    const row = newEl('div', 'pane-section msg__chips');
    const leads = id => !topics.has(id) && topicsThrough(id).length;
    const via = to.length ? to.filter(leads) : [transaction['recurring-payment']];
    const names = via.map(id => linkTarget(id)?.title || t('transaction.its_link'));
    const how = names.length ? t('transaction.through', { name: names.join(', ') }) : t('transaction.linked_topic');
    row.append(...topicChips(through, null), newEl('span', 'meta', how));
    card.append(row);
  }
  const links = newEl('div', 'pane-section msg__chips');
  const unlink = id => () => setTransactionLink(statement.doc_id, transaction.id, { remove: id });
  links.append(...to.map(id => linkChip(id, { key: `to:${id}`, onRemove: statement.writable ? unlink(id) : null })));
  if (statement.writable) links.append(addLinkChip(statement, transaction));
  if (links.childElementCount) card.append(links);
  cardEl.replaceChildren(card);
}

// The transaction's facts: its account, the other side with its IBAN and BIC
// as the bank gave them, a transfer's other half (`pair`; else, while there
// are halves it may pair with, their menu), the memo and the bank's
// reference, its statement, and the account's balance after it (a pending
// transaction has none yet).
function renderProps(statement, transaction, account, pair) {
  const props = newEl('dl', 'pane-section props');
  const add = (label, ...content) => {
    const dd = newEl('dd');
    dd.append(...content);
    props.append(newEl('dt', 'label', label), dd);
  };
  const fields = account?.['bank-account'] ?? {};
  const amount = transaction.amount ?? 0;
  if (account) {
    add(t('props.account'), entityChip(account.id, account.title || t('untitled')),
      newEl('span', 'meta', [fields.bank, fields.number].filter(Boolean).join(' \u00b7 ')));
  }
  const other = partyRef(transaction);
  if (other) add(amount < 0 ? t('props.to') : t('props.from'), contactChip(other));
  if (transaction.iban) add(t('props.iban'), newEl('span', 'mono mono--small', transaction.iban));
  if (transaction.bic) add(t('props.bic'), newEl('span', 'mono mono--small', transaction.bic));
  if (pair) add(t('props.transfer'), ...renderPair(statement, transaction, pair));
  else if (statement.writable && transaction.status !== 'pending') {
    const halves = pairCandidates(statement, transaction).filter(half => half.statement.writable);
    if (halves.length) add(t('props.transfer'), addPairChip(statement, transaction, halves));
  }
  if (transaction.memo) add(t('props.memo'), newEl('span', 'mono mono--small', transaction.memo));
  if (transaction.ref) add(t('props.reference'), newEl('span', 'mono mono--small', transaction.ref));
  add(t('props.statement'), linkChip(statement.doc_id));
  if (transaction.status === 'pending') {
    add(t('props.balance'), newEl('span', 'meta', t('transaction.pending_note')));
  } else {
    const balance = account ? ledger(account).entries.find(entry => entry.transaction.id === transaction.id)?.balance : null;
    add(t('props.balance'), balance != null ? amountText(balance) : '\u2014', ' ', newEl('span', 'meta', t('transaction.after_this')));
  }
  const chips = renderRecurringPayment(statement, transaction);
  if (chips.length) add(t('props.recurring_payment'), ...chips);
  return props;
}

// The transaction's recurring payment (vault.md#recurring): a chip that
// selects it, with an x while the statement can be written; then "+", the
// recurring payment menu.
function renderRecurringPayment(statement, transaction) {
  const current = recurringPaymentOf(transaction)?.id ?? null;
  const set = to => setTransactionRecurringPayment([{ id: statement.doc_id, transaction: transaction.id }], to);
  const parts = [];
  if (current) parts.push(linkChip(current, { onRemove: statement.writable ? () => set(null) : null }));
  if (statement.writable) parts.push(addRecurringPaymentChip(statement, transaction, current, set));
  return parts;
}

// The "+" after the recurring payment: a menu of the account's recurring
// payments running on the transaction's day (an ended one isn't offered), its
// party's first (the same name, or a similar one, `similarNames`), then New
// recurring payment, made from the transaction (`newRecurringPayment`).
function addRecurringPaymentChip(statement, transaction, current, set) {
  const add = newEl('button', 'chip chip--action', '+');
  add.type = 'button';
  titled(add, current ? t('transaction.move_recurring') : t('transaction.add_recurring'));
  add.addEventListener('click', () => {
    const account = statement.statement.account;
    const day = transactionDay(transaction) ?? timeNow();
    const name = partyName(transaction);
    const party = name.trim().toLowerCase();
    const running = recurringPaymentsIn(new Set([account])).filter(recurringPayment => recurringPayment.id !== current && !recurringPaymentEnded(recurringPayment, day));
    const isParty = recurringPayment => [...partyNames(recurringPayment)].some(name => name === party || similarNames(name, party));
    const item = recurringPayment => ({
      label: recurringPayment.title || t('untitled'),
      icon: KIND_ICONS['recurring-payment'].icon,
      hint: [howOften(recurringPayment), signedAmount(amountOn(recurringPayment, day) ?? 0)].join(' \u00b7 '),
      run: () => set(recurringPayment.id),
    });
    const theirs = running.filter(isParty);
    const others = running.filter(recurringPayment => !isParty(recurringPayment));
    const items = [];
    if (theirs.length) items.push({ head: name || t('transaction.its_party') }, ...theirs.map(item));
    if (others.length) items.push({ head: entities.get(account)?.title || t('transaction.the_account') }, ...others.map(item));
    items.push({
      label: t('transaction.new_recurring'), icon: '#i-add', hint: t('transaction.from_this'), separator: items.length > 0,
      run: () => newRecurringPayment(statement, transaction),
    });
    showMenu(add, items);
  });
  return add;
}

// The "+" of a transaction that is no transfer's half: a menu of the `halves`
// it may pair with (`pairCandidates`), each its account, amount and day;
// a pick pairs them (`pair_transfer`).
function addPairChip(statement, transaction, halves) {
  const add = newEl('button', 'chip chip--action', '+');
  add.type = 'button';
  titled(add, t('transaction.pair_title'));
  add.addEventListener('click', () => showMenu(add, halves.map(half => ({
    label: half.account?.title || t('untitled'),
    icon: KIND_ICONS['bank-account'].icon,
    hint: [signedAmount(half.transaction.amount ?? 0), DAY_MONTH_YEAR.format(transactionDay(half.transaction))].join(' \u00b7 '),
    run: () => pairTransfer(statement.doc_id, transaction.id, { id: half.statement.doc_id, transaction: half.transaction.id }),
  })), { head: t('transaction.pair_head') }));
  return add;
}

// A transfer's other half: a chip of its account that selects it, its
// amount and day, and Not a transfer, armed by a first click, while both
// statements can be written.
function renderPair(statement, transaction, pair) {
  const other = pair.transaction;
  const chip = pairChip(pair);
  const day = parseDate(other.date);
  const when = newEl('span', 'meta', [signedAmount(other.amount ?? 0), day ? t('transaction.on_day', { day: DAY_MONTH_YEAR.format(day) }) : null]
    .filter(Boolean).join(' '));
  if (!statement.writable || !pair.statement.writable) return [chip, when];
  const unpair = newEl('button', 'tool label', t('transaction.not_transfer'));
  unpair.type = 'button';
  unpair.title = t('transaction.unpair_title');
  armedButton(unpair, t('transaction.unpair_armed'), () => unpairTransfer(statement.doc_id, transaction.id),
    `unpair_transfer ${transaction.id}`);
  return [chip, when, ' ', unpair];
}

// The "+" after the links: a menu with a filter of what the transaction can be
// linked to -- the active topics, then the likeliest entities and
// threads in the filter (`linkedResults`), the search finding
// the others -- but its statement and what it links to.
function addLinkChip(statement, transaction) {
  const linked = linkedIds(transaction);
  const link = to => setTransactionLink(statement.doc_id, transaction.id, { add: to });
  const topicItems = () => topicsInOrder().filter(p => !p.archived && !linked.includes(p.id))
    .map(p => ({ label: p.name, icon: kindIcon(p.topic), run: () => link(p.id) }));
  return linkMenuChip(t('transaction.link_paid_for'), {
    target: statement.doc_id,
    skip: linked,
    before: () => [{ head: t('sidebar.topics') }, ...topicItems()],
    onPick: link,
  });
}

store.subscribe([
  state => state.selected_lens, state => state.selected_entity, state => state.selected_transaction,
  state => state.entities_rev, state => state.topics_rev, state => state.cards_rev,
], (_values, state) => renderTransactionCard(state));
