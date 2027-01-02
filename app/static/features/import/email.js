// Fetch email (email.md#fetch-email, `email_*`): the email import of a Google
// account, opened from the sync button of its Email source and rendered into
// the expanded vault area while its op is "email". Also the account's
// auto-sync under the Email row of its pane, with the same filter form. Both
// can save the attachments of new email (which file types, up to what size);
// whether they are read and it is analysed is the vault's. On the page, Esc
// closes it and Ctrl+Enter fetches (`registerVaultPage`).
//
// Emails from a folder (import.md#email-folder, `email_folder*`) is
// the same page on a picked folder of .eml files: `email.folder` in place of
// `email.account`. It has no labels and nothing it remembers, and an email in
// the vault can't be ticked, as it is never replaced.
//
// The page is built once per opening and filled on a change, so its inputs
// keep their focus while typing; the matches' rows are kept by id, and so is
// the auto-sync's view by account. Filter edits are debounced: in Auto-update
// mode each settled edit searches again (`email_search`), in Manual mode it
// only flags the list as stale until Update. A fetch runs as a job; the page
// follows its `job` events to read the matches again.

import { $, keyedList, newEl, oncePerFrame, placeChildren, pressable, titled } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { addMonths, isoInstant, localDay, pageDate, shortMonthDate } from '../../core/format.js';
import { registerAction, shortcutText } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { canRun, store } from '../../model/state.js';
import { accounts, topicsFor, vaultSettings } from '../../model/entities.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { checkButton, setCheck } from '../../ui/check.js';
import { armedButton } from '../../ui/confirm.js';
import {
  closeVaultArea, openVaultOp, registerVaultPage,
} from '../../ui/page.js';
import { fillPatternField, nameFields, patternField } from '../../ui/field.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { IMPORT_ICON, iconEl } from '../../ui/icons.js';
import { bringIn } from '../whose.js';
import { aiMissingHint, aiModelOf } from '../workspace/models.js';

const EMAIL_PAGE_SIZE = 50; // matches per page, as the host pages them
const EMAIL_DEBOUNCE_MS = 500;
const EMAIL_ONLY = [
  ['starred', t('email.only.starred')], ['attachment', t('email.only.attachment')], ['unread', t('email.only.unread')],
  ['important', t('email.only.important')], ['sent', t('email.only.sent')],
];
const EMAIL_DATE_PRESETS = [
  [null, t('email.since.none')], ['last', t('email.since.last')], ['day', t('email.since.day')],
  ['week', t('email.since.week')], ['month', t('email.since.month')], ['custom', t('email.since.custom')],
];

let email = null; // the open page's state, see openEmailPage
const emailFetchJobs = new Map(); // job id -> account, of the fetches started here

// ----------------------------------------------------------------------------
// opening and closing

// Open the page for `account_id`, filled with the filter of its last fetch.
export function openEmailFetch(account_id) {
  const account = accounts.get(account_id);
  if (!account) return;
  const saved = account.fetch_email;
  const filter = { labels: [], from: [], to: [], words: '', ...structuredClone(saved?.filter ?? {}) };
  // Settings saved before the first fetch leave the filter without a date.
  if (!saved?.last_fetch && (!filter.since || filter.since === 'last')) filter.since = 'week';
  const before = filter.before ? new Date(filter.before) : null;
  if (before) before.setDate(before.getDate() - 1); // stored exclusive, shown inclusive

  emailLabelCache.delete(account_id); // its labels as they are now
  emailLabels(account_id);
  openEmailPage({
    account: account_id,
    folder: null,
    title: t('sidebar.fetch_email'),
    filter,
    custom: {
      from: filter.since === 'custom' ? emailDateInput(filter.after) : '',
      to: filter.since === 'custom' && before ? emailDateInput(before) : '',
    },
    auto: saved?.auto_update ?? true,
    ...emailSavedSettings(account),
  });
}

registerAction({
  id: 'import.emails', group: 'get', title: t('import.emails'), icon: IMPORT_ICON, page: true,
  when: () => canRun('email_folder_search'), run: () => bringIn(importEmails),
});

// Pick a folder of emails and open the page for it.
function importEmails() {
  rpcCall('email_folder', { title: t('import.pick_folder') }).then(({ folder }) => {
    if (!folder) return;
    openEmailPage({
      account: null,
      folder, // { id, name }
      title: t('import.emails_title'),
      filter: { labels: [], from: [], to: [], words: '' },
      custom: { from: '', to: '' },
      auto: true,
      attachments: { ...EMAIL_ATTACHMENTS_OFF, enabled: true },
    });
  });
}

// Open the page on `source`: an account or a folder, and what is set there.
function openEmailPage(source) {
  if (email) clearTimeout(email.timer);
  email = {
    ...source,
    searching: false, // while a search or `email_headers` is answered
    error: null,
    matches: null, // [{ id, in_vault }] of the last search
    truncated: false,
    listFilter: null, // the filter JSON `matches` was read with
    headers: new Map(), // id -> { date, from, subject, in_vault }
    selected: new Set(),
    page: 0,
    fromTop: false, // the matches list starts at its top when drawn next
    fetching: false, // while `email_fetch` is answered
    fetchError: null,
    timer: null,
    els: {},
  };
  // The filter form edits `email.filter` and `email.custom` in place.
  email.form = {
    account: email.account, filter: email.filter, custom: email.custom, text: {},
    withDate: true, onChange: emailFilterChanged, els: {},
  };
  openVaultOp('email', email.title);
  renderEmailPage();
  if (email.auto) emailSearch();
}

function closeEmailPage() {
  if (email) clearTimeout(email.timer);
  closeVaultArea();
}

// Leaving the page (another op, or the area closed) stops pending work.
store.subscribe([state => state.vault_op, state => state.vault_expanded], ([vault_op, vault_expanded]) => {
  if (!email || (vault_op === 'email' && vault_expanded)) return;
  clearTimeout(email.timer);
  if (vault_op !== 'email') email = null;
});

// The account changed (e.g. its last fetch after a fetch): refresh the
// header line and the date presets that depend on it; and what becomes of the
// attachments and the emails, as the vault's settings and its AI accounts
// have it.
store.subscribe([state => state.accounts_rev, state => state.settings_rev], () => {
  if (!email) return;
  if (email.account && !accounts.has(email.account)) return closeEmailPage();
  renderEmailSubtitle();
  fillEmailDate(email.form);
  renderEmailAttachmentsSection();
  scheduleRenderEmailMatches();
});

// Ctrl+Enter clicks Fetch, so replacing bodies takes it twice too.
registerVaultPage('email', { close: closeEmailPage, submit: () => email?.els.fetch?.click() });

// ----------------------------------------------------------------------------
// host answers and events: an answer is dropped if the page was opened again
// meanwhile (`email` is no longer the state that asked)

// The account's labels, for the "+" menus of the filter forms: asked once,
// then shared (Fetch email asks again on every opening); a failure is shown
// in the menu.
const emailLabelCache = new Map(); // account -> { labels: [{ id, name }] | null, error }

function emailLabels(account) {
  let entry = emailLabelCache.get(account);
  if (!entry) {
    entry = { labels: null, error: null };
    emailLabelCache.set(account, entry);
    rpcCall('email_labels', { account }).then(({ labels }) => {
      entry.labels = labels;
    }, e => {
      entry.error = e.message;
    });
  }
  return entry;
}

// A search's answer: the matches replace the list.
function onEmailMatches(reply) {
  email.searching = false;
  email.error = null;
  email.matches = reply.matches;
  email.truncated = reply.truncated;
  email.headers = new Map();
  email.page = 0;
  email.fromTop = true;
  email.selected = new Set(reply.matches.filter(m => !m.in_vault).map(m => m.id));
  emailApplyHeaders(reply.headers);
  scheduleRenderEmailMatches();
}

// `email_headers`' answer: a page's headers.
function onEmailHeaders(headers) {
  email.searching = false;
  emailApplyHeaders(headers);
  scheduleRenderEmailMatches();
}

// A preview request failed; a superseded one has its successor running.
function emailPreviewFailed(m, e) {
  if (e.code === 'superseded' || email !== m) return;
  m.searching = false;
  m.error = e.message;
  scheduleRenderEmailMatches();
}

// Keep the headers of a page. A header can reveal an email as already in the
// vault (by Message-ID, e.g. imported from another account): it is unticked.
function emailApplyHeaders(headers) {
  for (const header of headers) {
    email.headers.set(header.id, header);
    const match = email.matches?.find(m => m.id === header.id);
    if (match && header.in_vault && !match.in_vault) {
      match.in_vault = true;
      email.selected.delete(header.id);
    }
  }
}

// A fetch started here ended: a shown page for that account reads its
// matches again (Auto-update), or flags them as stale.
rpcOn('job', job => {
  if (job.state !== 'done' || !emailFetchJobs.has(job.id)) return;
  const account = emailFetchJobs.get(job.id);
  emailFetchJobs.delete(job.id);
  if (email?.account !== account) return;
  const shown = store.getState().vault_op === 'email' && store.getState().vault_expanded;
  if (shown && email.auto) {
    emailSearch();
  } else {
    email.listFilter = null; // the list predates the fetch
    scheduleRenderEmailMatches();
  }
});

// ----------------------------------------------------------------------------
// filter

// The filter as the host takes it: dates resolved to UTC instants.
function emailHostFilter() {
  const [after, before] = emailDateBounds(email.filter.since, email.account, email.custom);
  const filter = { ...email.filter };
  delete filter.after;
  delete filter.before;
  if (after) filter.after = isoInstant(after);
  if (before) filter.before = isoInstant(before);
  return filter;
}

// [after, before] of the date preset `since`, from local midnight; `last`
// is the account's last fetch, `custom` the range `custom` holds.
function emailDateBounds(since, account, custom) {
  const midnight = daysAgo => {
    const date = new Date();
    date.setHours(0, 0, 0, 0);
    date.setDate(date.getDate() - daysAgo);
    return date;
  };
  switch (since) {
    case 'last': {
      const last = accounts.get(account)?.fetch_email?.last_fetch;
      return [last ? new Date(last) : null, null];
    }
    case 'day': return [midnight(1), null];
    case 'week': return [midnight(7), null];
    case 'month': return [addMonths(midnight(0), -1), null];
    case 'custom': {
      const from = emailParseDateInput(custom.from);
      const to = emailParseDateInput(custom.to);
      if (to) to.setDate(to.getDate() + 1); // the end day is included
      return [from, to];
    }
    default: return [null, null];
  }
}

// A local date as an <input type="date"> value (yyyy-mm-dd), and back.
function emailDateInput(date) {
  return date ? localDay(new Date(date)) : '';
}

function emailParseDateInput(value) {
  const [y, m, d] = (value ?? '').split('-').map(Number);
  return y && m && d ? new Date(y, m - 1, d) : null;
}

// The filter changed: debounce, then search (Auto-update) or flag the list as
// stale (Manual).
function emailFilterChanged() {
  clearTimeout(email.timer);
  email.timer = setTimeout(() => {
    email.timer = null;
    if (email.auto) emailSearch();
  }, EMAIL_DEBOUNCE_MS);
  scheduleRenderEmailMatches();
}

// Search with the current filter; a newer search or page supersedes it.
// While the vault is being read the search waits for its end (below).
function emailSearch() {
  clearTimeout(email.timer);
  email.timer = null;
  const m = email;
  const filter = emailHostFilter();
  m.listFilter = JSON.stringify(filter);
  m.searching = true;
  m.error = null;
  scheduleRenderEmailMatches();
  if (!canRun(emailSearchCommand())) return;
  const from = m.folder ? { folder: m.folder.id } : { account: m.account };
  rpcCall(emailSearchCommand(), { ...from, filter }, { channel: 'email_preview' }).then(reply => {
    if (email === m) onEmailMatches(reply);
  }, e => emailPreviewFailed(m, e));
}

function emailSearchCommand() {
  return email.folder ? 'email_folder_search' : 'email_search';
}

store.subscribe(state => state.vault_state, vault_state => {
  if (vault_state === 'open' && email?.searching) emailSearch();
});

// Whether the list was read with another filter than the current one.
function emailIsStale() {
  return email.matches !== null && (email.timer !== null || email.listFilter !== JSON.stringify(emailHostFilter()));
}

// ----------------------------------------------------------------------------
// selection, paging, fetching

function emailSelect(which) {
  const ids = email.matches?.filter(m => which === 'all' || (which === 'new' && !m.in_vault)) ?? [];
  email.selected = new Set(ids.map(m => m.id));
  scheduleRenderEmailMatches();
}

// Whether `match` can be ticked: a folder's email in the vault can't.
function emailCanTick(match) {
  return !email.folder || !match.in_vault;
}

function emailToggle(id) {
  if (!emailCanTick(email.matches.find(m => m.id === id))) return;
  if (email.selected.has(id)) email.selected.delete(id);
  else email.selected.add(id);
  scheduleRenderEmailMatches();
}

function emailPageCount() {
  return Math.max(1, Math.ceil((email.matches?.length ?? 0) / EMAIL_PAGE_SIZE));
}

function emailShowPage(page) {
  email.page = Math.max(0, Math.min(page, emailPageCount() - 1));
  email.fromTop = true;
  const start = email.page * EMAIL_PAGE_SIZE;
  const missing = email.matches.slice(start, start + EMAIL_PAGE_SIZE)
    .map(m => m.id)
    .filter(id => !email.headers.has(id));
  if (missing.length) {
    const m = email;
    m.searching = true;
    rpcCall('email_headers', { account: m.account, ids: missing }, { channel: 'email_preview' }).then(({ headers }) => {
      if (email === m) onEmailHeaders(headers);
    }, e => emailPreviewFailed(m, e));
  }
  scheduleRenderEmailMatches();
}

// Fetch email's attachments as `account` has them.
function emailSavedSettings(account) {
  const saved = account?.fetch_email;
  return {
    attachments: { ...EMAIL_ATTACHMENTS_OFF, ...saved?.attachments },
  };
}

// Save `change` of the attachments: a fetch looks them up there. One that
// wasn't saved is taken back, with why under Fetch. A folder's aren't kept.
function emailSetFetch(change) {
  const m = email;
  if (m.folder) return;
  m.fetchError = null;
  rpcCall('set_fetch_email', { account: m.account, ...change }).catch(e => {
    if (email !== m) return;
    Object.assign(m, emailSavedSettings(accounts.get(m.account)));
    m.fetchError = e.message;
    renderEmailAttachmentsSection();
    scheduleRenderEmailMatches();
  });
}

// The selected emails already in the vault: their bodies get replaced.
function emailReplacing() {
  return email.matches?.filter(m => m.in_vault && email.selected.has(m.id)) ?? [];
}

// Whether Fetch can run: a list to fetch from, not about to be replaced by
// a pending Auto-update search.
function emailCanFetch() {
  return email.matches !== null && email.selected.size > 0 && !email.fetching
    && !email.searching && !(email.auto && email.timer !== null);
}

// Fetch or import the selection; replacing bodies takes a second click on Fetch
// (`fillEmailFooter`). The account remembers the filter the list was read
// with.
function emailFetch() {
  if (!email || !emailCanFetch()) return;
  const replace = emailReplacing().map(m => m.id);
  const m = email;
  const ids = m.matches.filter(match => m.selected.has(match.id)).map(match => match.id);
  if (m.folder) {
    // Answered once the import has ended, so the page doesn't wait for it.
    rpcCall('email_folder_import', { folder: m.folder.id, files: ids, attachments: m.attachments, topics: topicsFor('') });
    closeEmailPage();
    return;
  }
  m.fetchError = null;
  m.fetching = true;
  const filter = m.listFilter ? JSON.parse(m.listFilter) : emailHostFilter();
  const args = {
    account: m.account, ids, replace, filter, auto_update: m.auto,
  };
  // Once the fetch runs, the page closes; the job card shows it.
  rpcCall('email_fetch', args).then(({ job }) => {
    emailFetchJobs.set(job, args.account);
    if (email !== m) return;
    m.fetching = false;
    closeEmailPage();
  }, e => {
    if (email !== m) return;
    m.fetching = false;
    m.fetchError = e.message;
    scheduleRenderEmailMatches();
  });
  scheduleRenderEmailMatches();
}

// ----------------------------------------------------------------------------
// rendering: the page, built once per opening

function renderEmailPage() {
  const els = email.els;
  const page = newEl('div', 'page email');

  const head = newEl('div', 'page-head');
  els.subtitle = newEl('span', 'meta');
  head.append(newEl('div', 'page-title', email.title), els.subtitle);
  page.append(head, newEl('div', 'page-text', email.folder ? t('import.emails_intro') : t('email.intro')));

  const grid = newEl('div', 'email__grid');
  const form = newEl('div', 'email__form');
  const section = newEl('div', 'section-head', t('email.section.filter'));
  section.append(newEl('span', 'section-head__note', t('email.all_must_match')));
  const filter = newEl('div', 'section-body');
  filter.append(renderEmailFilterForm(email.form));
  form.append(section, filter);

  // the attachments, changed in `email`, saved at once and filled
  els.attachments = emailAttachmentsPart('email-fetch', attachments => {
    email.attachments = attachments;
    emailSetFetch({ attachments });
    renderEmailAttachmentsSection();
    scheduleRenderEmailMatches();
  });
  const attachmentsHead = newEl('div', 'section-head');
  const attachmentsLabel = newEl('label', 'check-label');
  attachmentsLabel.append(els.attachments.check, newEl('span', '', t('email.section.attachments')));
  attachmentsHead.append(attachmentsLabel);
  const attachments = newEl('div');
  attachments.append(attachmentsHead, els.attachments.body);

  form.append(attachments);

  els.matches = newEl('div', 'email__matches');
  buildEmailMatches();
  grid.append(form, els.matches);
  page.append(grid);
  $('vault-area-body').replaceChildren(page);

  renderEmailAttachmentsSection();
  renderEmailSubtitle();
  renderEmailMatches();
}

function renderEmailSubtitle() {
  if (email.folder) {
    email.els.subtitle.textContent = email.folder.name;
    return;
  }
  const account = accounts.get(email.account);
  const last = account?.fetch_email?.last_fetch;
  email.els.subtitle.textContent = [
    'Gmail', account?.email ?? t('accounts.google_account'),
    last ? t('email.last_fetch', { date: shortMonthDate(new Date(last), true) }) : t('email.never_fetched'),
  ].join(' \u00b7 ');
}

// ----------------------------------------------------------------------------
// the filter form, of Fetch email and of an account's auto-sync
//
// `form`: { account (whose labels the "+" menu offers; null for a folder,
// without the conditions only an account has), filter (edited in place),
// custom ({ from, to } of a custom date range), text (the text inputs as
// typed, by key, so a form built again shows them as they were), withDate
// (the Date row), onChange (called after every edit), els (filled in here) }.
// Built once; its labels and its date are filled again in place.

function renderEmailFilterForm(form) {
  const els = form.els;
  const box = newEl('div', 'email__filter');
  const rows = newEl('div', 'form-grid');
  const row = (key, field) => {
    rows.append(newEl('span', 'label', key), field);
    return field;
  };

  if (form.account) els.labels = row(t('email.labels'), newEl('div', 'form-field'));

  const only = row(t('email.only'), newEl('div', 'form-field'));
  for (const [key, name] of EMAIL_ONLY.filter(([key]) => form.account || key === 'attachment')) {
    const toggle = newEl('button', 'email__toggle', name);
    toggle.type = 'button';
    toggle.setAttribute('aria-pressed', String(!!form.filter[key]));
    toggle.addEventListener('click', () => {
      form.filter[key] = !form.filter[key];
      toggle.setAttribute('aria-pressed', String(form.filter[key]));
      form.onChange();
    });
    only.append(toggle);
  }

  const textRow = (key, name, placeholder, list) => {
    const field = row(name, newEl('div', 'form-field'));
    const input = newEl('input', 'form-input');
    input.type = 'text';
    input.placeholder = placeholder;
    nameFields(name, [input]);
    input.spellcheck = false;
    input.value = form.text[key] ?? (list ? form.filter[key].join(', ') : form.filter[key]);
    input.addEventListener('input', () => {
      form.text[key] = input.value;
      form.filter[key] = list
        ? input.value.split(/[,;]/).map(s => s.trim()).filter(Boolean)
        : input.value;
      form.onChange();
    });
    field.append(input);
  };
  textRow('from', t('props.from'), t('email.from_placeholder'), true);
  textRow('to', t('email.to'), t('email.to_placeholder'), true);
  textRow('words', t('email.words'), t('email.words_placeholder'), false);

  if (form.withDate) els.date = row(t('docs.date'), newEl('div', 'form-field form-field--wrap'));
  box.append(rows);

  if (form.account) {
    buildEmailLabels(form);
    fillEmailLabels(form);
  }
  if (form.withDate) {
    buildEmailDate(form);
    fillEmailDate(form);
  }
  return box;
}

// Label chips (click to remove), kept by label, "+" for the account's
// labels, any/all.
function buildEmailLabels(form) {
  const els = form.els;
  els.chips = keyedList(name => name, name => emailLabelChip(form, name));
  els.add = newEl('button', 'email__add');
  els.add.type = 'button';
  titled(els.add, t('email.add_label_title'));
  els.add.addEventListener('click', ev => {
    ev.stopPropagation();
    const known = emailLabels(form.account);
    const items = known.labels === null
      ? [{ label: known.error ? t('email.labels_unavailable', { error: known.error }) : t('email.loading_labels'), dim: true }]
      : known.labels.filter(l => !form.filter.labels.includes(l.name)).map(l => ({
        label: l.name,
        run: () => {
          form.filter.labels = [...form.filter.labels, l.name];
          fillEmailLabels(form);
          form.onChange();
        },
      }));
    showMenu(els.add, items.length ? items : [{ label: t('email.no_more_labels'), dim: true }]);
  });
  els.every = accSeg(t('email.labels'), [[false, t('email.any_of')], [true, t('email.all_of')]], false, every => {
    form.filter.every = every;
    fillEmailLabels(form);
    form.onChange();
  });
}

function fillEmailLabels(form) {
  const els = form.els;
  const { labels } = form.filter;
  els.add.textContent = labels.length ? '+' : t('email.add_label');
  setSeg(els.every, !!form.filter.every);
  placeChildren(els.labels, [...els.chips(labels), els.add, ...(labels.length > 1 ? [els.every] : [])]);
}

function emailLabelChip(form, name) {
  const el = newEl('button', 'chip chip--action', `${name} \u00d7`);
  el.type = 'button';
  el.title = t('id_documents.remove');
  el.addEventListener('click', () => {
    form.filter.labels = form.filter.labels.filter(l => l !== name);
    fillEmailLabels(form);
    form.onChange();
  });
  return { el, fill() {} };
}

// The date preset menu, and the range inputs of a custom range.
function buildEmailDate(form) {
  const els = form.els;
  const hint = key => {
    const [after] = key === 'custom' ? [] : emailDateBounds(key, form.account, form.custom);
    return after ? shortMonthDate(after) : '';
  };
  els.dateHint = hint;
  els.since = newEl('button');
  els.since.addEventListener('click', ev => {
    ev.stopPropagation();
    const lastFetch = accounts.get(form.account)?.fetch_email?.last_fetch;
    showMenu(els.since, EMAIL_DATE_PRESETS.filter(([key]) => form.account || key !== 'last').map(([key, label]) => {
      const unavailable = key === 'last' && !lastFetch;
      return {
        label,
        hint: hint(key),
        checked: key === (form.filter.since ?? null),
        dim: unavailable,
        run: unavailable ? undefined : () => {
          form.filter.since = key;
          fillEmailDate(form);
          form.onChange();
        },
      };
    }));
  });
  els.range = newEl('span', 'email__range');
  els.rangeInputs = {};
  for (const [key, name] of [['from', t('props.from')], ['to', t('email.to')]]) {
    const input = newEl('input', 'input');
    input.type = 'date';
    nameFields(name, [input]);
    input.addEventListener('change', () => {
      form.custom[key] = input.value;
      form.onChange();
    });
    els.rangeInputs[key] = input;
    const end = newEl('span', 'email__end');
    end.append(newEl('span', 'label', name), input);
    els.range.append(end);
  }
  els.range.append(newEl('span', 'meta', t('email.both_optional')));
}

function fillEmailDate(form) {
  const els = form.els;
  const [, name] = EMAIL_DATE_PRESETS.find(([key]) => key === (form.filter.since ?? null)) ?? EMAIL_DATE_PRESETS[0];
  dropBox(els.since, name, els.dateHint(form.filter.since));
  const custom = form.filter.since === 'custom';
  for (const [key, input] of Object.entries(els.rangeInputs)) {
    if (input !== document.activeElement) input.value = form.custom[key];
  }
  placeChildren(els.date, [els.since, ...(custom ? [els.range] : [])]);
}

// ----------------------------------------------------------------------------
// auto-sync (email.md#email-auto-sync): an account's own filter, apart from
// the one Fetch email remembers, set up under the Email row of its pane with
// the form above; the host fetches what is new every 15 minutes
// (`set_email_sync`)

const emailSyncForms = new Map(); // account id -> the form of its auto-sync filter

// A vault opened: its accounts' forms start from what they keep.
rpcOn('accounts', () => emailSyncForms.clear());

// The Email row's auto-sync, kept with its form: a check, and while it is
// on, the filter form of what it fetches, its attachments and its analysis;
// `rerender`: the Sources page's scheduler, for a refused change's note
// (`emailSetSync`). Beside it Fetch email..., the Fetch email page
// (`openEmailFetch`). Filled, and returned for the pane to place.
export function fillEmailSync(account, rerender) {
  const form = emailSyncForm(account);
  form.rerender = rerender;
  form.view ??= emailSyncView(form);
  form.view.fill(account);
  return form.view.el;
}

function emailSyncView(form) {
  const el = newEl('div', 'accounts__sub');
  const head = newEl('div', 'accounts__sync');
  const enabled = () => !!accounts.get(form.account)?.fetch_email?.auto_sync?.enabled;
  const check = checkButton(() => emailSetSync(form.account, { enabled: !enabled() }));
  const note = newEl('span', 'note');
  const fetch = newEl('button', 'btn push', t('sidebar.menu_fetch'));
  fetch.type = 'button';
  fetch.addEventListener('click', () => openEmailFetch(form.account));
  head.append(check, newEl('span', 'subtitle', t('accounts.auto_sync')), note, fetch);
  const filter = renderEmailFilterForm(form);

  // the attachments, under the filter; saved at once
  const attachments = emailAttachmentsPart(form.owner, next => emailSetSync(form.account, { attachments: next }));
  const attachmentsBox = emailSyncRows(t('email.attachments'), attachments.check, attachments.body);
  const error = newEl('div', 'error-note');

  const fill = account => {
    const sync = account.fetch_email?.auto_sync;
    const on = !!sync?.enabled;
    setCheck(check, on, on ? t('accounts.stop_sync') : t('email.sync_title'));
    note.textContent = on ? t('email.sync_on', { date: pageDate(sync.since, true) }) : t('email.sync_off');
    if (on) attachments.fill({ ...EMAIL_ATTACHMENTS_OFF, ...sync.attachments });
    error.textContent = form.error ?? '';
    placeChildren(el, [head, ...(on ? [filter, attachmentsBox] : []), ...(form.error ? [error] : [])]);
  };
  return { el, fill };
}

// An auto-sync's part: a row of its `label` and `control`, then `body`.
function emailSyncRows(label, control, body) {
  const grid = newEl('div', 'form-grid');
  const field = newEl('div', 'form-field');
  field.append(control);
  grid.append(newEl('span', 'label', label), field);
  const box = newEl('div', 'email__filter');
  box.append(grid, body);
  return box;
}

// The form of `account`'s auto-sync filter: made once from the filter it
// keeps, then edited here. An edit is saved once typing pauses.
function emailSyncForm(account) {
  let form = emailSyncForms.get(account.id);
  if (form) return form;
  const saved = account.fetch_email?.auto_sync?.filter ?? {};
  form = {
    account: account.id,
    filter: { labels: [], from: [], to: [], words: '', ...structuredClone(saved) },
    custom: { from: '', to: '' },
    text: {},
    withDate: false,
    owner: `email-sync-${account.id}`,
    timer: null,
    error: null,
    els: {},
    view: null,
  };
  form.onChange = () => {
    clearTimeout(form.timer);
    form.timer = setTimeout(() => {
      form.timer = null;
      emailSetSync(form.account, { filter: form.filter });
    }, EMAIL_DEBOUNCE_MS);
  };
  emailSyncForms.set(account.id, form);
  emailLabels(account.id); // for the "+" menu
  return form;
}

// Change `account`'s auto-sync; the `account` event shows it, a refusal
// shows under it.
function emailSetSync(account, change) {
  const form = emailSyncForms.get(account);
  rpcCall('set_email_sync', { account, ...change }).then(() => {
    if (form?.error) {
      form.error = null;
      form.rerender();
    }
  }, e => {
    if (form) form.error = e.message;
    form?.rerender();
  });
}

// ----------------------------------------------------------------------------
// the attachments of new email (email.md#attachments), of Fetch email and of an
// account's auto-sync: whether they are saved, which ones, up to what size

const EMAIL_ATTACHMENTS_OFF = {
  enabled: false, patterns: ['*.pdf', '*.jpg', '*.jpeg', '*.png'], 'max-size': 10,
};
const EMAIL_ATTACHMENT_SIZES = [[5, '5 MB'], [10, '10 MB'], [25, '25 MB']];

// What the vault does by itself, as elements: `off` while `settings` (its
// reading or its analysis) has it off, `on(model)` while the pick works, else
// what `feature`'s pick lacks (`aiMissingHint`).
function emailByItself(settings, feature, on, off) {
  if (!settings.auto) return [newEl('span', '', off)];
  const ai = aiModelOf(settings.model ?? null);
  return ai.problem ? aiMissingHint(ai, feature) : [newEl('span', '', on(settings.model.model))];
}

// The attachments ({ enabled, patterns, 'max-size' }) as a check and a
// body: while on, the file types (`patternField`, of `owner`), the size they
// are saved up to, and what becomes of their text (`emailByItself`).
// `fill(attachments)` shows them; a control changes what was filled last and
// gives it to `onChange`.
function emailAttachmentsPart(owner, onChange) {
  let shown = EMAIL_ATTACHMENTS_OFF;
  const change = more => onChange({ ...shown, ...more });
  const check = checkButton(() => change({ enabled: !shown.enabled }));
  const body = newEl('div');
  const off = newEl('div', 'page-text email__text', t('email.attachments_off'));
  const grid = newEl('div', 'form-grid');
  const row = (label, content) => {
    const field = newEl('div', 'form-field');
    if (content) field.append(content);
    grid.append(newEl('span', 'label', label), field);
    return field;
  };
  const types = patternField(row(t('watch.file_types')), t('watch.file_types'), owner, patterns => change({ patterns }));
  const size = accSeg(t('email.up_to'), EMAIL_ATTACHMENT_SIZES, 10, max => change({ 'max-size': max }));
  row(t('email.up_to'), size);
  const on = newEl('div', 'page-text email__text', t('email.attachments_on'));
  const reads = newEl('div', 'page-text email__text');

  const fill = attachments => {
    shown = attachments;
    setCheck(check, !!attachments.enabled, t('email.attachments'));
    if (!attachments.enabled) {
      placeChildren(body, [off]);
      return;
    }
    fillPatternField(types, attachments.patterns);
    setSeg(size, attachments['max-size']);
    reads.replaceChildren(...emailByItself(vaultSettings().reading, t('feature.reading'),
      model => t('email.reads_with', { model }), t('email.reads_own')));
    placeChildren(body, [grid, on, reads]);
  };
  return { check, body, fill };
}

// Fetch email's second section, Attachments.
function renderEmailAttachmentsSection() {
  email.els.attachments.fill(email.attachments);
}

// ----------------------------------------------------------------------------
// rendering: the matches pane, built with the page and filled on a change;
// its rows are kept by match id

const scheduleRenderEmailMatches = oncePerFrame(() => {
  if (email?.els.matches) renderEmailMatches();
});

function buildEmailMatches() {
  const els = email.els;
  els.box = newEl('div', 'email__box');

  els.matchesHead = newEl('div', 'section-head', t('email.matches'));
  els.auto = accSeg(t('email.matches'), [[true, t('email.auto_update')], [false, t('email.manual')]], email.auto, auto => {
    email.auto = auto;
    if (auto && emailIsStale()) emailSearch();
    scheduleRenderEmailMatches();
  });
  els.refresh = newEl('button', 'icon-btn');
  els.refresh.append(iconEl('#i-arrow-sync'));
  els.refresh.type = 'button';
  els.refresh.title = t('email.update_matches');
  els.refresh.addEventListener('click', emailSearch);
  els.matchesHead.append(els.auto, els.refresh);

  els.stale = newEl('div', 'email__stale', t('email.stale'));
  const update = newEl('button', 'btn btn--primary', t('email.update'));
  update.type = 'button';
  update.addEventListener('click', emailSearch);
  els.stale.append(update);
  els.matchesError = newEl('div', 'error-note');
  els.empty = newEl('div', 'page-text email__empty');

  els.count = newEl('div', 'email__count');
  els.countTotal = newEl('span', 'subtitle');
  els.countParts = newEl('span', 'meta');
  els.countState = newEl('span', 'meta push');
  els.count.append(els.countTotal, els.countParts, els.countState);
  els.truncated = newEl('div', 'note email__note');

  els.select = newEl('div', 'select-bar');
  const picks = [['new', t('email.select.new')], ['all', t('email.select.all')], ['none', t('email.select.none')]];
  for (const [which, name] of picks.filter(([which]) => !email.folder || which !== 'all')) {
    const button = newEl('button', '', name);
    button.type = 'button';
    button.addEventListener('click', () => emailSelect(which));
    els.select.append(button);
  }
  if (!email.folder) els.select.append(newEl('span', 'select-bar__note', t('email.select_note')));

  els.list = newEl('div', 'email__list');
  els.rows = keyedList(match => match.id, match => emailRow(match.id));
  els.noMatches = newEl('div', 'page-text email__empty', t('email.no_matches'));
  buildEmailPager();
  buildEmailFooter();
  els.matches.append(els.box, els.footer);
}

function renderEmailMatches() {
  const els = email.els;
  setSeg(els.auto, email.auto);
  els.refresh.hidden = email.auto;
  els.refresh.disabled = email.searching;
  els.matchesError.textContent = email.error ?? '';
  const nodes = [els.matchesHead, ...(!email.auto && emailIsStale() ? [els.stale] : []),
    ...(email.error ? [els.matchesError] : [])];

  const matches = email.matches;
  if (matches === null) {
    const reading = canRun(emailSearchCommand()) ? t('email.reading_matches') : t('email.waiting');
    els.empty.textContent = email.searching ? reading : t('email.press_update');
    nodes.push(els.empty);
  } else {
    const inVault = matches.filter(m => m.in_vault).length;
    els.count.classList.toggle('email__count--busy', email.searching);
    els.countTotal.textContent = email.truncated
      ? t('email.matches_more', { n: matches.length }) : t('email.matches_n', { n: matches.length });
    els.countParts.textContent = [t('email.in_vault_n', { n: inVault }), t('count.new', { n: matches.length - inVault }),
      t('email.selected_n', { n: email.selected.size })].join(' \u00b7 ');
    els.countState.textContent = email.searching ? t('email.reading') : email.auto ? t('email.updates_as_you_edit') : '';
    els.truncated.textContent = t('email.truncated', { n: matches.length });
    fillEmailRows(matches);
    nodes.push(els.count, ...(email.truncated ? [els.truncated] : []), els.select, els.list);
    if (matches.length > EMAIL_PAGE_SIZE) {
      fillEmailPager();
      nodes.push(els.pager);
    }
  }
  placeChildren(els.box, nodes);
  fillEmailFooter();
  // another page or new matches start at the top; a tick keeps the list
  // where it was scrolled to
  if (email.fromTop) els.list.scrollTop = 0;
  email.fromTop = false;
}

// The rows of the page shown.
function fillEmailRows(matches) {
  const els = email.els;
  const start = email.page * EMAIL_PAGE_SIZE;
  const shown = matches.slice(start, start + EMAIL_PAGE_SIZE);
  placeChildren(els.list, shown.length ? els.rows(shown) : [els.noMatches]);
}

function emailRow(id) {
  const el = pressable(newEl('div', 'list-row email__row'));
  const box = newEl('span', 'check');
  const subject = newEl('span', 'row-title');
  const date = newEl('span', 'meta email__date-cell');
  const from = newEl('span', 'meta email__from');
  const status = newEl('span', 'label email__status');
  el.append(box, subject, date, from, status);
  el.addEventListener('click', () => emailToggle(id));
  const fill = match => {
    const header = email.headers.get(id);
    const selected = email.selected.has(id);
    el.classList.toggle('email__row--loading', !header);
    el.classList.toggle('email__row--replace', selected && match.in_vault);
    el.setAttribute('aria-pressed', String(selected));
    el.setAttribute('aria-disabled', String(!emailCanTick(match)));
    subject.textContent = header ? (header.subject || t('email.no_subject')) : '\u2026';
    date.textContent = header ? shortMonthDate(new Date(header.date)) : '';
    from.textContent = header ? emailSender(header.from) : '';
    status.textContent = match.in_vault ? (selected ? t('email.status.replace') : t('email.status.in_vault')) : t('email.status.new');
    el.title = header?.from ?? '';
  };
  return { el, fill };
}

// "Hausverwaltung Krause" of `"Hausverwaltung Krause" <info@\u2026>`, else
// the address.
function emailSender(from) {
  const name = from.replace(/<[^>]*>/, '').replace(/"/g, '').trim();
  return name || from.replace(/[<>]/g, '').trim();
}

function buildEmailPager() {
  const els = email.els;
  els.pager = newEl('div', 'meta email__pager');
  const step = (label, title, by) => {
    const button = newEl('button', 'btn', label);
    button.type = 'button';
    titled(button, title);
    button.addEventListener('click', () => emailShowPage(email.page + by));
    return button;
  };
  els.previous = step('\u2039', t('email.previous_page'), -1);
  els.pageOf = newEl('span', '');
  els.next = step('\u203a', t('email.next_page'), 1);
  els.pager.append(els.previous, els.pageOf, els.next);
}

function fillEmailPager() {
  const els = email.els;
  const start = email.page * EMAIL_PAGE_SIZE;
  const end = Math.min(start + EMAIL_PAGE_SIZE, email.matches.length);
  els.previous.disabled = email.page === 0 || email.searching;
  els.next.disabled = email.page >= emailPageCount() - 1 || email.searching;
  els.pageOf.textContent = t('email.page_of', { from: start + 1, to: end, n: email.matches.length });
}

function buildEmailFooter() {
  const els = email.els;
  els.footer = newEl('div', 'email__footer');
  els.fetch = null;
  els.fetchFor = null;
  els.cancel = newEl('button', 'btn btn--ghost', t('field.cancel'));
  els.cancel.type = 'button';
  els.cancel.title = shortcutText('Escape');
  els.cancel.addEventListener('click', closeEmailPage);
  els.replacing = newEl('div', 'note email__warning');
  els.analysis = newEl('div', 'note');
  els.fetchError = newEl('div', 'error-note');
}

function fillEmailFooter() {
  const els = email.els;
  const n = email.selected.size;
  const replace = emailReplacing().map(m => m.id);
  const replacing = replace.length;
  const canFetch = emailCanFetch();
  // Replacing bodies takes a second click; another selection to replace
  // asks again, on a button made for it. Red only while it can run.
  const armedFor = replacing && canFetch ? replace.join(' ') : '';
  if (!els.fetch || els.fetchFor !== armedFor) {
    els.fetchFor = armedFor;
    els.fetch = newEl('button', 'btn btn--primary');
    els.fetch.type = 'button';
    els.fetch.title = shortcutText('Ctrl+Enter');
    if (armedFor) {
      els.fetch.classList.add('btn--danger');
      armedButton(els.fetch, t('email.replace_again', { n: replacing }), emailFetch);
    } else {
      els.fetch.addEventListener('click', emailFetch);
    }
  }
  // an armed button says so until it is pressed again or left
  if (!els.fetch.hasAttribute('data-armed')) {
    const withFiles = email.attachments.enabled;
    if (email.folder) els.fetch.textContent = withFiles ? t('import.emails_with_attachments', { n }) : t('import.emails_n', { n });
    else if (email.fetching) els.fetch.textContent = t('email.starting');
    else els.fetch.textContent = withFiles ? t('email.fetch_with_attachments', { n }) : t('email.fetch_n', { n });
  }
  els.fetch.disabled = !canFetch;
  els.replacing.textContent = t('email.replacing', { n: replacing });
  els.fetchError.textContent = email.fetchError ?? '';
  const fresh = n - replacing;
  els.analysis.replaceChildren(...emailByItself(vaultSettings().analysis, t('feature.analysis'),
    model => t('email.analyses', { n: fresh, model }), t('email.analysis_off')));
  placeChildren(els.footer, [els.fetch, els.cancel,
    ...(replacing ? [els.replacing] : []),
    ...(fresh ? [els.analysis] : []),
    ...(email.fetchError ? [els.fetchError] : [])]);
}
