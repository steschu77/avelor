// The Bank lens (ui.md#bank): the bank accounts in the scope as tiles, with
// their total; the cut, money in, money out and transfers between the
// vault's accounts (`pairOf`, in neither In nor Out), Linked or Not
// linked, and the view, the transactions or the fixed costs (Recurring,
// features/lenses/recurring.js); the cash flow, a scrubber (features/lenses/scrub.js) whose range
// of weeks the transactions keep to; then the transactions by month, newest first,
// each with what it is linked to (a transfer: its other half) and its
// account's balance after it (`ledger`, model/bank.js). The scope is the vault panel's filter on the statements
// (`bankScope`): with nothing narrowing it, every bank account shows,
// one without statements too. Under a project, a transaction is in it through
// what it is linked to (`transactionInProject`), and the project's In, Out and
// Net take the accounts' place, with what its recurring payments are expected to pay
// or bring a month. What is pending and the payments expected to the end of
// next month (`expectedOf`, `horizonOf`) are faint on the cash flow and
// continue each account's balance. A tile makes its account's source the
// filter; a transaction selects itself, its card in the panel
// (features/panel/transaction.js).
// Without a bank account, the lens says where transactions come from and offers
// Add a bank account (its pane under Sources, `addBankAccount`); with accounts,
// the + beside their count does the same.

import { $, accEl, setAria } from '../../core/dom.js';
import { pressable } from '../../core/dom.js';
import { DAY_MONTH, DAY_MONTH_YEAR, DAY_SHORT_MONTH, MONTH_YEAR, SHORT_MONTH_YEAR } from '../../core/format.js';
import { amountText, dayStart, everyMidnight, money, signedAmount } from '../../core/format.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { store, vaultOpen } from '../../model/state.js';
import { NO_PROJECT, accountWatch, entities, watchSourceKey } from '../../model/entities.js';
import {
  ACCOUNT_TYPES, TRANSACTION_TYPES, balanceOn, bankScope, transactionInProject, transactionName, cents, expectedIn, horizonOf,
  ledger, pairOf, recurringPaymentsIn, recurringPaymentInProject, recurringPaymentOf, statementsEnd,
} from '../../model/bank.js';
import { IMPORT_ICON, KIND_ICONS, transactionIcon, iconEl } from '../../ui/icons.js';
import { stat, stats } from '../../ui/page.js';
import { accSeg } from '../../ui/segmented.js';
import { linkChip, linkTarget, pairChip } from '../chips.js';
import { selectTransaction, selectDocument, selectFilter } from '../selection.js';
import { addBankAccount, importLabel, importWaits, importWatch } from '../workspace/folders.js';
import { recurringOf, renderRecurring } from './recurring.js';
import { invalidateLenses, registerLens } from './registry.js';
import { scrubber, weekOf, weeksBetween } from './scrub.js';

const lensEl = $('lens-bank');
const countEl = $('bank-count');

registerAction({
  id: 'bank.add_account', group: 'get', title: t('bank.add_account'), icon: KIND_ICONS['bank-account'].icon, page: true,
  when: vaultOpen, run: addBankAccount,
});

// The cut, for the session: the transactions or the recurring payments
// ('transactions', 'recurring', features/lenses/recurring.js); whether money
// in, money out and transfers show, each switched by its toggle; and which
// of them by their link ('all', 'linked', 'unlinked').
const cut = { view: 'transactions', in: true, out: true, transfers: true, link: 'all' };

const TYPES = new Map(ACCOUNT_TYPES);
const isIn = entry => entry.transaction.amount > 0;
// A transaction's side of the cut: a transfer is neither money in nor out.
const sideOf = entry => (entry.pair ? 'transfers' : isIn(entry) ? 'in' : 'out');
// A transfer is linked by its other half.
const isLinked = entry => !!entry.transaction['linked-to'] || !!entry.pair;

// ----------------------------------------------------------------------------
// The head's count, while the lens is shown.
store.subscribe(state => state.selected_lens, lens => {
  countEl.hidden = lens !== 'bank';
});

// An account's Import waits while the vault is read.
store.subscribe(state => state.vault_state, () => invalidateLenses('bank'));

// A transaction selects itself, by click, Enter or Space; its link chip
// selects what it links to instead.
function onRow(e) {
  if (e.target.closest('.chip')) return;
  const row = e.target.closest('.bank__row');
  if (!row) return;
  if (row.dataset.transaction) selectTransaction(row.dataset.statement, row.dataset.transaction);
  else selectDocument(row.dataset.statement);
}
lensEl.addEventListener('click', onRow);

// The selected transaction's row, or a recurring payment's, is marked, without
// a render.
function markTransaction() {
  const { selected_entity, selected_transaction } = store.getState();
  for (const row of lensEl.querySelectorAll('.bank__row')) {
    const marked = 'recurringPayment' in row.dataset ? !selected_transaction
      : !!selected_transaction && row.dataset.transaction === selected_transaction;
    setAria(row, 'aria-selected', marked && row.dataset.statement === selected_entity);
  }
}
store.subscribe([state => state.selected_entity, state => state.selected_transaction], markTransaction);

// ----------------------------------------------------------------------------
// The one currency of `accounts`, or null if they have several.
function currencyOf(accounts) {
  const currencies = new Set(accounts.map(doc => doc['bank-account']?.currency));
  return currencies.size === 1 ? [...currencies][0] : null;
}

function renderBankLens() {
  const state = store.getState();
  if (![...entities.values()].some(doc => doc.kind === 'bank-account')) {
    countEl.textContent = '';
    lensEl.replaceChildren(renderEmpty());
    return;
  }
  const project = state.selected_project && state.selected_project !== NO_PROJECT ? state.selected_project : null;
  const scope = bankScope(state);
  const ledgers = new Map(scope.accounts.map(doc => [doc.id, ledger(doc)]));
  const recurring = recurringOf(scope.accounts, state.selected_project);
  // What the accounts' recurring payments are expected to pay or bring to the horizon,
  // which continues the tiles' balances.
  const horizon = horizonOf(scope.accounts);
  const expected = expectedIn(recurringPaymentsIn(new Set(scope.accounts.map(doc => doc.id))), horizon);
  const tiles = { ledgers, state, expected, horizon };
  if (cut.view === 'recurring') {
    renderRecurringView(recurring, scope.accounts, tiles, project);
    return;
  }

  // The transactions in the scope, newest first; a pending one before the
  // posted ones of its day.
  const transactions = [];
  for (const account of scope.accounts) {
    const { entries, pending } = ledgers.get(account.id);
    const take = (entry, seq, isPending) => {
      if (scope.statements.has(entry.statement) && transactionInProject(entry.transaction, state.selected_project)) {
        transactions.push({ ...entry, account, seq, pending: isPending, pair: pairOf(entry.transaction) });
      }
    };
    entries.forEach((entry, seq) => take(entry, seq, false));
    pending.forEach((entry, i) => take(entry, 1e9 - i, true));
  }
  transactions.sort((a, b) => b.time - a.time || b.seq - a.seq);
  const sideCut = entry => cut[sideOf(entry)];
  const linkCut = entry => cut.link === 'all' || isLinked(entry) === (cut.link === 'linked');
  const picked = transactions.filter(entry => flow.holds(new Date(entry.time)));
  const counts = { in: 0, out: 0, transfers: 0 };
  for (const entry of picked) counts[sideOf(entry)]++;
  const cutIn = picked.filter(sideCut);
  const linked = cutIn.filter(isLinked).length;
  const links = { linked, unlinked: cutIn.length - linked };
  const shown = cutIn.filter(linkCut);

  // The cash flow takes the payments expected of the recurring payments in the project,
  // money in or out as the cut shows it.
  const expectedHere = expected.filter(entry => recurringPaymentInProject(entry.recurringPayment, state.selected_project));
  const ahead = expectedHere.filter(entry => cut[entry.amount > 0 ? 'in' : 'out']);
  const aheadPicked = flow.range() ? ahead.filter(entry => flow.holds(entry.day)).length : 0;
  const aheadNote = aheadPicked ? t('bank.payments_expected', { n: aheadPicked }) : null;

  const accounts = project ? [...new Set(transactions.map(entry => entry.account))] : scope.accounts;
  countEl.textContent = `${t('bank.count.transactions', { n: shown.length })} \u00b7 ${t('bank.count.accounts', { n: accounts.length })}`;
  const parts = [];
  if (project) parts.push(renderProjectSums(picked, accounts, recurring.current));
  else if (accounts.length) parts.push(renderAccounts(accounts, tiles));
  parts.push(renderCut(counts, links, recurring.current.length));
  if (transactions.length || expectedHere.length) {
    const inCut = transactions.filter(entry => sideCut(entry) && linkCut(entry));
    parts.push(renderFlow(transactions, inCut, ahead, expectedHere.length ? horizon : null));
  }
  if (shown.length) {
    parts.push(renderTransactions(shown, accounts, ledgers, project, aheadNote));
  } else {
    const text = !transactions.length
      ? (project ? t('bank.none_project')
        : accounts.length ? t('bank.none_here') : t('bank.no_account'))
      : picked.length ? t('bank.none_here')
        : aheadPicked ? t('bank.none_weeks_expected', { n: aheadPicked }) : t('bank.none_weeks');
    parts.push(accEl('p', 'note bank__none', text));
  }
  showParts(parts);
  markTransaction();
}

// The lens drawn anew: the focus goes back to the button that had it.
function showParts(parts) {
  const { activeElement } = document;
  const key = lensEl.contains(activeElement) ? activeElement.dataset.focusKey : null;
  lensEl.replaceChildren(...parts);
  if (key) [...lensEl.querySelectorAll('[data-focus-key]')].find(el => el.dataset.focusKey === key)?.focus({ preventScroll: true });
}

// The Recurring view: the accounts (not under a project), the cut -- In and
// Out counting the running recurring payments, the view -- then the fixed costs
// (`renderRecurring`); the cash flow steps aside, its weeks pick transactions.
function renderRecurringView(recurring, accounts, tiles, project) {
  const side = entry => (entry.amount > 0 ? 'in' : 'out');
  const counts = { in: 0, out: 0 };
  for (const entry of recurring.current) counts[side(entry)]++;
  const keep = list => list.filter(entry => cut[side(entry)]);
  const shown = { current: keep(recurring.current), ended: keep(recurring.ended) };
  countEl.textContent = [t('count.recurring_payments', { n: shown.current.length }),
    shown.ended.length ? t('count.ended', { n: shown.ended.length }) : null,
    t('bank.count.accounts', { n: accounts.length })].filter(Boolean).join(' \u00b7 ');
  const parts = [];
  if (!project && accounts.length) parts.push(renderAccounts(accounts, tiles));
  parts.push(renderCut(counts, null, recurring.current.length), ...renderRecurring(shown, accounts));
  showParts(parts);
  markTransaction();
}

// ----------------------------------------------------------------------------
// The accounts as tiles, then their count with the + that adds one and, while
// there are several, their total; each with its balance on `horizon` while
// payments are `expected` (`tiles`: also the accounts' `ledgers` and the `state`).
function renderAccounts(accounts, { ledgers, state, expected, horizon }) {
  const strip = accEl('div', 'bank-accounts');
  for (const account of accounts) {
    const mine = expected.filter(entry => entry.recurringPayment['recurring-payment'].account === account.id);
    strip.append(renderAccount(account, ledgers.get(account.id), state, mine, horizon));
  }
  const total = accEl('div', 'bank-total');
  const head = accEl('div', 'bank-total__head');
  const add = accEl('button', 'chip chip--action', '+');
  add.type = 'button';
  add.title = t('bank.add_account_title');
  add.setAttribute('aria-label', t('bank.add_account'));
  add.dataset.focusKey = 'add-account';
  add.addEventListener('click', () => addBankAccount());
  head.append(accEl('span', 'label', t('bank.count.accounts', { n: accounts.length })), add);
  total.append(head);
  if (accounts.length > 1) {
    const currency = currencyOf(accounts);
    const sum = accounts.reduce((n, doc) => n + cents(ledgers.get(doc.id).balance), 0) / 100;
    const pending = accounts.reduce((n, doc) => n + cents(ledgers.get(doc.id).pendingSum), 0) / 100;
    if (currency !== null) {
      total.append(accEl('span', 'figure', money(sum, currency)));
      if (pending) total.append(accEl('span', 'meta', t('bank.with_pending', { amount: money(sum + pending, currency) })));
      if (expected.length) {
        const ahead = expected.reduce((n, entry) => n + cents(entry.amount), 0) / 100;
        const amount = money(sum + pending + ahead, currency);
        total.append(accEl('span', 'meta', t('bank.on_day', { amount, day: DAY_SHORT_MONTH.format(horizon) })));
      }
    } else {
      total.append(accEl('span', 'meta', t('bank.several_currencies')));
    }
  }
  strip.append(total);
  return strip;
}

// An account: its type and bank, its name and balance (and under it, while
// its recurring payments are `expected` to pay or bring anything, the balance on
// `horizon`, `balanceOn`), its number, what is pending and how far its
// statements go. A click makes its watch's source the filter, or the whole
// vault again; an account without a watch shows its card. Beside it, over its
// corner, the watch's Import.
function renderAccount(account, book, state, expected, horizon) {
  const fields = account['bank-account'] ?? {};
  const name = account.title || t('untitled');
  const watch = accountWatch(account.id);
  const key = watch ? watchSourceKey(watch.id) : null;
  const tile = accEl('button', 'tile bank-account');
  tile.type = 'button';
  tile.dataset.focusKey = `account:${account.id}`;
  if (key && state.selected_source === key) tile.setAttribute('aria-current', 'true');
  tile.title = !key ? t('open.named', { name })
    : state.selected_source === key ? t('bank.show_every_source') : t('bank.show_only', { name });
  tile.addEventListener('click', () => {
    if (!key) selectDocument(account.id);
    else selectFilter({ selected_source: store.getState().selected_source === key ? null : key });
  });
  const type = accEl('span', 'label bank-account__type');
  type.append(iconEl(KIND_ICONS['bank-account'].icon),
    [TYPES.get(fields.type), fields.bank].filter(Boolean).join(' \u00b7 ') || t('kind.bank_account'));
  const balance = book.balance ?? fields.balance;
  const end = statementsEnd(account.id);
  const meta = [
    fields.number,
    book.pending.length ? t('bank.amount_pending', { amount: signedAmount(book.pendingSum) }) : null,
    end ? t('bank.statement_to', { day: DAY_SHORT_MONTH.format(end) }) : t('bank.no_statement'),
  ];
  const on = expected.length ? balanceOn(book, expected) : null;
  tile.append(type, accEl('span', 'bank-account__name', name),
    accEl('span', 'figure', balance != null ? money(balance, fields.currency) : '\u2014'),
    ...(on == null ? [] : [accEl('span', 'meta bank-account__ahead', t('bank.on_day', { amount: money(on, fields.currency), day: DAY_SHORT_MONTH.format(horizon) }))]),
    accEl('span', 'meta bank-account__meta', meta.filter(Boolean).join(' \u00b7 ')));
  const box = accEl('div', 'bank-account-box');
  box.append(tile);
  if (watch?.enabled) box.append(importButton(watch, name));
  return box;
}

// The Import of the account `name`'s watch: its new statements at once, as a
// job (`importWatch`).
function importButton(watch, name) {
  const waits = importWaits(watch);
  const button = accEl('button', 'icon-btn icon-btn--quiet bank-account__import');
  button.type = 'button';
  button.append(iconEl(IMPORT_ICON));
  button.title = waits || importLabel(watch);
  button.setAttribute('aria-label', `${importLabel(watch)} \u00b7 ${name}`);
  button.disabled = !!waits;
  button.dataset.focusKey = `import:${watch.id}`;
  button.addEventListener('click', () => importWatch(watch.id));
  return button;
}

// Under a project, in the accounts' place: what came in and went out, the
// net (each without and with what is pending; transfers in none of them),
// what the project's running recurring payments (`recurringOf`'s `current`) are
// expected to pay or bring a month, and the accounts and months the
// transactions come from.
function renderProjectSums(transactions, accounts, running) {
  const sum = list => list.reduce((n, entry) => n + cents(entry.transaction.amount), 0) / 100;
  const counted = transactions.filter(entry => !entry.pair);
  const posted = counted.filter(entry => !entry.pending);
  const pending = counted.filter(entry => entry.pending);
  const side = (label, take, sign) => {
    const own = posted.filter(take);
    const waiting = pending.filter(take);
    const note = waiting.length ? t('bank.amount_pending', { amount: signedAmount(sum(waiting)) })
      : t('bank.count.transactions', { n: own.length });
    return stat(label, accEl('span', 'figure', amountText(sign * sum(own))), note);
  };
  const net = sum(posted);
  const withPending = sum(counted);
  const times = transactions.map(entry => entry.time);
  const [from, to] = times.length
    ? [Math.min(...times), Math.max(...times)].map(time => SHORT_MONTH_YEAR.format(new Date(time))) : [];
  const monthly = running.filter(entry => entry.month != null);
  const perMonth = list => list.reduce((n, entry) => n + cents(entry.month), 0) / 100;
  const plus = perMonth(monthly.filter(entry => entry.month > 0));
  const minus = perMonth(monthly.filter(entry => entry.month < 0));
  const recurring = t('count.recurring_payments', { n: monthly.length });
  return stats(
    side(t('bank.in'), isIn, 1),
    side(t('bank.out'), entry => !isIn(entry), -1),
    stat(t('bank.net'), accEl('span', 'figure', signedAmount(net)),
      withPending !== net ? t('bank.with_pending', { amount: signedAmount(withPending) }) : null),
    ...(monthly.length ? [stat(t('bank.expected'), accEl('span', 'figure', signedAmount(plus + minus)),
      plus && minus ? t('bank.a_month_in_out', { plus: signedAmount(plus), minus: signedAmount(minus), recurring })
        : t('bank.a_month', { recurring }))] : []),
    stat(t('props.from'), accounts.map(doc => doc.title || t('untitled')).join(', ') || '\u2014',
      from ? (from === to ? from : `${from} \u2013 ${to}`) : null));
}

// ----------------------------------------------------------------------------
// The cut: a toggle each for money in, money out and transfers, with their
// counts; then All, Linked and Not linked, counted within them; then the
// view, Transactions or Recurring (with the running recurring payments' count). In the
// Recurring view (`links` null) In and Out count recurring payments, and Transfers and
// the link step aside.
const SIDES = [
  ['in', t('bank.in'), { show: t('bank.show_money_in'), hide: t('bank.hide_money_in') }],
  ['out', t('bank.out'), { show: t('bank.show_money_out'), hide: t('bank.hide_money_out') }],
  ['transfers', t('bank.transfers'), { show: t('bank.show_transfers'), hide: t('bank.hide_transfers') }],
];
const RECURRING_PAYMENT_SIDES = {
  in: { show: t('bank.show_income'), hide: t('bank.hide_income') },
  out: { show: t('bank.show_fixed_costs'), hide: t('bank.hide_fixed_costs') },
};

function renderCut(counts, links, recurringCount) {
  const bar = accEl('div', 'filter-bar');
  for (const [key, label, money] of SIDES) {
    if (!(key in counts)) continue;
    const what = links ? money : RECURRING_PAYMENT_SIDES[key];
    const toggle = accEl('button', 'type-toggle', label);
    toggle.type = 'button';
    toggle.setAttribute('aria-pressed', String(cut[key]));
    toggle.classList.toggle('is-empty', !counts[key]);
    toggle.title = cut[key] ? what.hide : what.show;
    toggle.append(accEl('span', 'type-toggle__n', String(counts[key])));
    toggle.addEventListener('click', () => {
      cut[key] = !cut[key];
      renderBankLens();
    });
    bar.append(toggle);
  }
  const seg = (name, options, key) => accSeg(name, options, cut[key], value => {
    cut[key] = value;
    renderBankLens();
  });
  if (links) {
    const link = seg(t('bank.by_link'), [['all', t('bank.all')], ['linked', t('bank.linked_n', { n: links.linked })],
      ['unlinked', t('bank.unlinked_n', { n: links.unlinked })]], 'link');
    link.classList.add('push');
    bar.append(link);
  }
  const view = seg(t('bank.view'), [['transactions', t('props.transactions')], ['recurring', t('bank.recurring_n', { n: recurringCount })]], 'view');
  if (!links) view.classList.add('push');
  bar.append(view);
  return bar;
}

// ----------------------------------------------------------------------------
// The cash flow: a pair of bars per week, from the first transaction's week to
// the later of today's and the last transaction's -- while payments are
// expected, on to the horizon's (`reach`) -- at most two years; money in
// above the line, out below, each as high as the square root of its sum
// against the largest week's, so one large transaction doesn't flatten the
// paydays. The bars count the posted transactions of the cut but transfers, in
// every week shown; beyond them, faint, the pending ones and the payments
// expected (`ahead`, `expectedOf`). Its range keeps the transactions, the cut's
// counts and a project's sums to the weeks picked.
const FLOW_WEEKS = 104;
const flow = scrubber({
  lens: 'bank', meta: t('bank.flow_meta'), track: 'scrub__track--flow',
});

function renderFlow(transactions, inCut, ahead, reach) {
  const today = dayStart(new Date());
  const times = transactions.map(entry => entry.time);
  const first = times.length ? Math.min(...times) : today.getTime();
  const last = Math.max(today.getTime(), ...times, ...(reach ? [reach.getTime()] : []));
  const weeks = weeksBetween(new Date(first), new Date(last)).slice(-FLOW_WEEKS);
  // Each week's sums in cents, posted and not yet: `{ in, out }` each, and
  // what the faint ones are, for its title.
  const sums = weeks.map(() => ({ posted: { in: 0, out: 0 }, ahead: { in: 0, out: 0 }, what: [] }));
  const add = (date, amount, pending, what) => {
    const week = weekOf(weeks, date);
    if (week < 0) return;
    const side = amount > 0 ? 'in' : 'out';
    sums[week][pending ? 'ahead' : 'posted'][side] += Math.abs(amount);
    const sum = amountText(Math.abs(amount) / 100);
    if (what) sums[week].what.push(side === 'in' ? t('bank.week_in_what', { amount: sum, what }) : t('bank.week_out_what', { amount: sum, what }));
  };
  for (const entry of inCut) {
    if (!entry.pair) add(new Date(entry.time), cents(entry.transaction.amount), entry.pending, entry.pending ? t('transaction.pending') : null);
  }
  for (const entry of ahead) add(entry.day, cents(entry.amount), true, t('bank.expected_from', { name: entry.recurringPayment.title || t('untitled') }));
  const whole = (sum, side) => sum.posted[side] + sum.ahead[side];
  const largest = Math.max(1, ...sums.flatMap(sum => [whole(sum, 'in'), whole(sum, 'out')]));
  const height = n => Math.sqrt(n / largest) * 100;
  flow.render({
    title: t('bank.cash_flow', { n: weeks.length }),
    weeks,
    today,
    labels: weeks.length > 53 ? 'years' : 'months',
    bar(i, kept) {
      const week = kept ?? flowWeek();
      const sum = sums[i];
      const [moneyIn, out] = week.children;
      for (const [side, solid, faint] of [['in', moneyIn.lastChild, moneyIn.firstChild], ['out', out.firstChild, out.lastChild]]) {
        const posted = height(sum.posted[side]);
        solid.style.height = `${posted}%`;
        faint.style.height = `${height(whole(sum, side)) - posted}%`;
      }
      const what = [sum.posted.in ? t('bank.week_in', { amount: amountText(sum.posted.in / 100) }) : null,
        sum.posted.out ? t('bank.week_out', { amount: amountText(sum.posted.out / 100) }) : null, ...sum.what];
      const said = what.filter(Boolean).join(' \u00b7 ') || t('bank.no_transactions');
      week.title = t('week.of', { day: DAY_MONTH_YEAR.format(weeks[i]), what: said });
      return week;
    },
  });
  return flow.el;
}

// A week of the cash flow: its bars of money in over its bars of money out,
// each side's faint one (what is pending and expected) beyond its posted
// one: over it for money in, under it for money out.
function flowWeek() {
  const week = accEl('span', 'scrub__week');
  const moneyIn = accEl('span', 'scrub__in');
  const out = accEl('span', 'scrub__out');
  moneyIn.append(accEl('i', 'scrub__ahead'), accEl('i'));
  out.append(accEl('i'), accEl('i', 'scrub__ahead'));
  week.append(moneyIn, out);
  return week;
}

// ----------------------------------------------------------------------------
// The transactions under their months, then a note: where the statements start,
// or, under a project, how a transaction is in it; while transfers show, that
// they count in neither In nor Out; and `aheadNote`, how many payments are
// expected in the weeks picked. Under a project there is no balance:
// balances belong to accounts.
function renderTransactions(shown, accounts, ledgers, project, aheadNote) {
  const table = accEl('div', project ? 'table bank bank--project' : 'table bank');
  const head = accEl('div', 'list-row table__head');
  head.append(accEl('span', 'label', t('docs.date')), accEl('span', 'label', t('bank.transaction')),
    accEl('span', 'label', t('bank.linked_to')), accEl('span', 'label bank__head-end', t('props.amount')));
  if (!project) head.append(accEl('span', 'label bank__head-end bank__balance', t('props.balance')));
  const body = accEl('div', 'table__body');
  const several = accounts.length > 1;
  const currency = project ? null : currencyOf(accounts);
  let month = null;
  let group = [];
  const flush = () => {
    if (group.length) {
      body.append(renderMonth(group, accounts, ledgers, currency, project),
        ...group.map(entry => renderRow(entry, several, project)));
    }
    group = [];
  };
  for (const entry of shown) {
    const date = new Date(entry.time);
    const key = date.getFullYear() * 12 + date.getMonth();
    if (key !== month) {
      flush();
      month = key;
    }
    group.push(entry);
  }
  flush();
  table.append(head, body);
  const note = [
    project
      ? t('bank.project_note')
      : startsNote(accounts, ledgers),
    shown.some(entry => entry.pair) ? t('bank.transfers_note') : null,
    aheadNote,
  ].filter(Boolean).join(' ');
  if (note) {
    const foot = accEl('div', 'lens-hidden');
    foot.append(accEl('span', 'note', note));
    table.append(foot);
  }
  return table;
}

// Where the statements start: the day of the first transaction, and each
// account's balance then.
function startsNote(accounts, ledgers) {
  const starts = accounts.map(doc => [doc, ledgers.get(doc.id)]).filter(([, book]) => book.entries.length);
  if (!starts.length) return null;
  const first = Math.min(...starts.map(([, book]) => book.entries[0].time));
  const at = starts.filter(([, book]) => book.opening != null)
    .map(([doc, book]) => t('bank.opening_at', { name: doc.title || t('untitled'), amount: amountText(book.opening) }));
  const day = DAY_MONTH_YEAR.format(new Date(first));
  return at.length ? t('bank.first_statements_at', { day, at: at.join(', ') }) : t('bank.first_statements', { day });
}

// A month's head: its name, its transactions and the transfers and what is
// pending of them, the sum of the posted ones (transfers too, so it agrees
// with the balances), and (but under a project) the accounts' balance at
// its end, while they share a currency.
function renderMonth(group, accounts, ledgers, currency, project) {
  const first = new Date(group[0].time);
  const end = new Date(first.getFullYear(), first.getMonth() + 1, 1).getTime();
  const pending = group.filter(entry => entry.pending).length;
  const transfers = group.filter(entry => entry.pair).length;
  const net = group.filter(entry => !entry.pending).reduce((n, entry) => n + cents(entry.transaction.amount), 0) / 100;
  const row = accEl('div', 'list-row group-row');
  const name = accEl('span', 'bank__group-name');
  const counts = [t('bank.count.transactions', { n: group.length }), transfers ? t('count.transfers', { n: transfers }) : null,
    pending ? t('statement.pending', { n: pending }) : null];
  name.append(accEl('span', 'group-row__name', MONTH_YEAR.format(first)),
    accEl('span', 'meta', counts.filter(Boolean).join(' \u00b7 ')));
  row.append(name, accEl('span'), accEl('span', 'bank__net', signedAmount(net)));
  if (!project) {
    let balance = null;
    if (currency !== null) {
      for (const account of accounts) {
        const before = ledgers.get(account.id).entries.filter(entry => entry.time < end && entry.balance != null);
        if (before.length) balance = (balance ?? 0) + before.at(-1).balance;
      }
    }
    row.append(accEl('span', 'meta bank__balance', amountText(balance)));
  }
  return row;
}

// A transaction: its day; who paid or was paid (a transfer: its other
// account, with the transfer's arrows), "Pending", then what for (and the
// account, while the scope holds several); what it is linked to (a
// transfer: its other half); the amount, a transfer's not marked as money
// in, and (but under a project) the account's balance after it.
function renderRow(entry, several, project) {
  const { transaction, account, pair } = entry;
  const amount = transaction.amount ?? 0;
  const who = transactionName(transaction, pair);
  const kind = TRANSACTION_TYPES.get(pair ? 'transfer' : transaction.type) ?? '';
  const what = transaction.memo || (!pair && transaction.title && transaction.title !== who ? transaction.title : kind);
  const row = pressable(accEl('div', `list-row table__row bank__row${entry.pending ? ' bank__row--pending' : ''}`));
  row.dataset.statement = entry.statement.doc_id;
  if (transaction.id) row.dataset.transaction = transaction.id;
  row.title = t('open.named', { name: who });
  const cell = accEl('span', 'bank__cell');
  const recurringPayment = recurringPaymentOf(transaction);
  const iconPart = iconEl(transactionIcon(pair, recurringPayment), 'table__icon');
  if (recurringPayment) iconPart.setAttribute('aria-label', t('bank.recurring_label', { name: recurringPayment.title || t('untitled') }));
  cell.append(iconPart, accEl('span', 'row-title', who));
  if (entry.pending) cell.append(accEl('span', 'chip chip--pending', t('bank.pending_chip')));
  const detail = [several ? account.title || t('untitled') : null, what].filter(Boolean).join(' \u00b7 ');
  if (detail) cell.append(accEl('span', 'meta bank__detail', detail));
  const link = accEl('span', 'bank__link');
  const to = transaction['linked-to'];
  if (pair) link.append(pairChip(pair));
  else if (to) link.append(linkTarget(to) ? linkChip(to) : accEl('span', 'meta', '\u2014'));
  else if (recurringPayment) link.append(linkChip(recurringPayment.id));
  row.append(accEl('span', 'meta', DAY_MONTH.format(new Date(entry.time))), cell, link,
    accEl('span', `bank__amount${amount > 0 && !pair ? ' bank__amount--in' : ''}`, signedAmount(amount)));
  if (!project) row.append(accEl('span', 'meta bank__balance', entry.pending ? '' : amountText(entry.balance)));
  return row;
}

// ----------------------------------------------------------------------------
// No bank account yet: where transactions come from, and Add a bank account.
function renderEmpty() {
  const empty = accEl('div', 'empty bank-empty');
  const add = accEl('button', 'btn btn--primary', t('bank.add_account'));
  add.type = 'button';
  add.title = t('bank.add_account_title');
  add.addEventListener('click', addBankAccount);
  empty.append(iconEl(KIND_ICONS['bank-account'].icon, 'empty__icon'),
    accEl('span', 'empty__title', t('bank.no_accounts')),
    accEl('p', 'note', t('bank.no_accounts_text')),
    add);
  return empty;
}

// At midnight, today moves on along the cash flow.
everyMidnight(() => invalidateLenses('bank'));

registerLens('bank', lensEl, renderBankLens);
