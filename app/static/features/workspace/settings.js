// Settings (ui.md#settings): its tabs in the top bar -- General,
// Sources (sources-page.js) and AI models (ai-accounts.js), each an op of its
// own --, General, how Avelor works for the user on this PC, a view of the
// vault area (`registerView`), and the Help menu at the vault panel's foot.

import { $, newEl, setAria } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { fileSize } from '../../core/format.js';
import { rpcCall } from '../../core/rpc.js';
import { locale, t } from '../../core/text.js';
import { newEventCalendar, pickNewEventCalendar } from '../../model/calendar.js';
import { entities, makeMe, me, setMe } from '../../model/entities.js';
import { canRun, showError, store, vaultOpen } from '../../model/state.js';
import { dropBox, showMenu } from '../../ui/menu.js';
import { accSeg, keyedSeg, setSeg } from '../../ui/segmented.js';
import { keysEl } from '../../ui/shortcuts.js';
import { tabStrip } from '../../ui/tab-strip.js';
import {
  closeVaultArea, fillPartRow, focusOnPage, openVaultOp, partRow, partsPage, registerPageTabs, registerVaultPage,
  registerView,
} from '../../ui/page.js';
import { contactMenu } from '../facts.js';
import { calendarMenu } from '../panel/event-fields.js';
import { vaultButtons } from '../welcome.js';

const SHORTCUT = 'Ctrl+,';

const els = {}; // the page's elements
let focusNext = null; // the focus key of the control to focus once drawn

// A page of parts (`partsPage`), each saying where its settings hold (`scope`)
// and what it is set to now, as the list says it (`now`).
const render = registerView({
  id: 'settings',
  follows: [
    state => state.language, state => state.zoom, state => state.vault_state, state => state.vault_name,
    state => state.entities_rev, state => state.prefs, state => state.me,
  ],
  ready: state => !!state.language,
  build: buildSettings,
  fill: ({ language }) => {
    els.parts.fill('look', lookPart(language));
    els.parts.fill('you', youPart());
    els.parts.fill('pc', pcPart());
  },
  placed: () => {
    if (focusNext) focusOnPage(els.parts.page.querySelector(`[data-focus-key="${focusNext}"]`));
    focusNext = null;
  },
});

function buildSettings() {
  els.parts = partsPage({
    title: t('settings.general'), text: t('settings.intro'), elsewhere: t('settings.elsewhere'), places: PLACES,
    ids: ['look', 'you', 'pc'],
  });
  els.languageBox = settingBox('language', box => showMenu(box, languageItems(), { matchWidth: true }));
  els.language = partRow(t('settings.language'), []);
  els.address = els.addressOf = null;
  els.themeSeg = settingSeg(t('settings.theme'), 'theme', THEMES, pickedTheme(), setTheme);
  els.theme = partRow(t('settings.theme'), [], els.themeSeg);
  els.zoom = zoomButton('zoom_reset', t('window.zoom_reset'), '', 'tool settings__zoom');
  els.zoom.setAttribute('aria-live', 'polite');
  els.size = partRow(t('settings.size'), [t('settings.size_note'), ' ', keysEl(['Ctrl+Plus', 'Ctrl+Minus'])],
    zoomButton('zoom_out', t('window.zoom_out'), '\u2212'), els.zoom, zoomButton('zoom_in', t('window.zoom_in'), '+'));

  els.whoBox = settingBox('who', box => {
    const id = me();
    contactMenu(box, id && `@${id}`, ref => setMe(ref?.slice(1) ?? null), t('settings.who'), { make: makeMe });
  });
  els.who = partRow(t('settings.who'), [t('settings.who_note')], els.whoBox);
  els.calendarBox = settingBox('calendar', box =>
    calendarMenu(box, newEventCalendar(), pickNewEventCalendar, t('settings.calendar'), { writable: true }));
  els.calendar = partRow(t('settings.calendar'), [t('settings.calendar_note')], els.calendarBox);
  els.noVault = partRow(t('settings.who'), [t('settings.per_vault')], vaultButtons());

  els.kept = els.keptOf = null;
  els.remove = button(t('settings.remove_dots'), 'remove', () => showRemoval(true), 'btn btn--danger-text');
  els.removeRow = partRow(t('settings.remove'), [t('settings.remove_note')]);
  els.removal = removalEl();
  return els.parts.page;
}

// What is set elsewhere: its name, the place, and how it opens.
const PLACES = [
  [t('settings.place.vault'), t('workspace.vault'), () => openVaultOp('vault')],
  [t('settings.place.dashboard'), t('lens.dashboard'), () => {
    closeVaultArea();
    runAction('lens.dashboard');
  }],
  [t('palette.shortcuts'), t('palette.name'), () => runAction('keys')],
];

// ----------------------------------------------------------------------------
// The controls of a row, `name` their setting's, found again by `key`.
function settingSeg(name, key, options, current, onPick) {
  return keyedSeg(accSeg(name, options, current, onPick), options, key);
}

// A press on the box opens `open(box)`; `fillBox` says what it shows.
function settingBox(key, open) {
  const box = newEl('button');
  box.dataset.focusKey = key;
  box.addEventListener('click', ev => {
    ev.stopPropagation();
    open(box);
  });
  return box;
}

// What is the vault's waits until it is read (`busy`): until then it isn't
// known which of the ids kept are its own.
function fillBox(box, name, label, hint = '', busy = false) {
  dropBox(box, label, hint);
  box.disabled = busy;
  box.setAttribute('aria-label', `${name}: ${label}`);
}

function button(label, key, run, className = 'btn') {
  const el = newEl('button', className, label);
  el.type = 'button';
  el.dataset.focusKey = key;
  el.addEventListener('click', run);
  return el;
}

// ----------------------------------------------------------------------------
// Look and language

function lookPart(language) {
  return {
    title: t('settings.look'), scope: t('settings.every'),
    now: [languageName(language.run), shownTheme(), ...(store.getState().zoom === 100 ? [] : [zoomText()])].join(' \u00b7 '),
    rows: [languageRow(language), themeRow(), sizeRow()],
  };
}

// The language and its form of address, both from the next start; what is
// picked for it stands in the place of what the row does. The forms are the
// language's: another's are another control.
function languageRow({ picked, formal, run, run_formal, system, all }) {
  const name = t('settings.language');
  const id = picked ?? system;
  const { forms } = all.find(language => language.id === id);
  const form = forms[Number(formal)];
  const note = [t('settings.language_note')];
  if (id !== run || (form && formal !== run_formal)) {
    const language = form ? t('settings.in_form', { language: languageName(id), form: form.name }) : languageName(id);
    note.splice(0, 1, newEl('span', 'settings__next', t('settings.next', { language })));
    if (form) note.push(` ${form.says}`);
  }
  if (form && els.addressOf !== id) {
    const options = forms.map((one, i) => [Boolean(i), one.name, { title: one.says }]);
    els.address = settingSeg(t('settings.address'), 'address', options, formal, value => setLanguage({ formal: value }));
    els.addressOf = id;
  }
  if (form) setSeg(els.address, formal);
  fillBox(els.languageBox, name, picked ? languageName(id) : t('settings.system'), picked ? '' : languageName(id));
  fillPartRow(els.language, note, form ? [els.address, els.languageBox] : [els.languageBox]);
  return els.language;
}

function languageItems() {
  const { picked, run, system, all } = store.getState().language;
  return [
    { label: t('settings.system'), hint: languageName(system), checked: !picked, run: () => setLanguage({ picked: null }) },
    ...all.map((language, i) => ({
      label: languageName(language.id), desc: language.id === run ? '' : nameIn(locale, language.id), separator: i === 0,
      checked: picked === language.id, run: () => setLanguage({ picked: language.id }),
    })),
  ];
}

// A language by its own name, which some write small, and in another's words.
function languageName(id) {
  const name = nameIn(id, id);
  return name[0].toLocaleUpperCase(id) + name.slice(1);
}

function nameIn(other, id) {
  return new Intl.DisplayNames([other], { type: 'language' }).of(id);
}

// The theme, at once, the window's title bar with it (`set_theme`). What is
// picked is the root's `data-theme` (css/tokens.css), none for the system's.
const THEMES = [['system', t('settings.system')], ['light', t('settings.light')], ['dark', t('settings.dark')]];
const THEME_NOTES = { light: t('settings.theme_light'), dark: t('settings.theme_dark') };
const root = document.documentElement;
const systemDark = matchMedia('(prefers-color-scheme: dark)');

const pickedTheme = () => root.dataset.theme ?? 'system';

// The theme shown, in a sentence: "dark".
function shownTheme() {
  const dark = root.dataset.theme ? root.dataset.theme === 'dark' : systemDark.matches;
  return (dark ? t('settings.dark') : t('settings.light')).toLocaleLowerCase(locale);
}

function themeRow() {
  const picked = pickedTheme();
  setSeg(els.themeSeg, picked);
  fillPartRow(els.theme, [THEME_NOTES[picked] ?? t('settings.theme_system', { theme: shownTheme() })], [els.themeSeg]);
  return els.theme;
}

function setTheme(theme) {
  rpcCall('set_theme', { theme }).then(() => {
    if (theme === 'system') delete root.dataset.theme;
    else root.dataset.theme = theme;
    render();
  }).catch(e => showError(e.message));
}

systemDark.addEventListener('change', () => render());

// The size of everything: the zoom, by the window's commands
// (features/window.js), its percentage the way back to 100%. At either end
// the buttons stay enabled: a disabled one would lose the focus.
function zoomButton(step, title, label, className = 'icon-btn icon-btn--square') {
  const el = button(label, step, () => runAction(`window.${step}`), className);
  el.title = title;
  if (label) el.setAttribute('aria-label', title);
  return el;
}

const PERCENT = new Intl.NumberFormat(locale, { style: 'percent' });
const zoomText = () => PERCENT.format(store.getState().zoom / 100);

function sizeRow() {
  if (els.zoom.textContent !== zoomText()) els.zoom.textContent = zoomText();
  return els.size;
}

function setLanguage(change) {
  const language = { ...store.getState().language, ...change };
  rpcCall('set_language', { language: language.picked, formal: language.formal })
    .then(() => store.setState({ language }))
    .catch(e => showError(e.message));
}

// ----------------------------------------------------------------------------
// The user in the vault: who the user is, a contact of the vault or a new
// one by its name, and the calendar a new event starts with
// (`newEntryArgs`, model/new-entry.js).

function youPart() {
  if (!vaultOpen()) return { title: t('settings.you_none'), scope: '', now: '', rows: [els.noVault] };
  const who = me();
  const calendar = newEventCalendar();
  fillBox(els.whoBox, t('settings.who'), who ? entities.get(who).title || t('untitled') : t('facts.nobody'), '', !canRun('set_me'));
  fillBox(els.calendarBox, t('settings.calendar'), calendar ? entities.get(calendar).title || t('untitled') : t('watch.none'), '',
    store.getState().vault_state !== 'open');
  return {
    title: t('settings.you', { vault: store.getState().vault_name }), scope: t('settings.this_vault'),
    now: entities.get(who)?.title ?? '', rows: [els.who, els.calendar],
  };
}

// ----------------------------------------------------------------------------
// What Avelor keeps on this PC outside the vaults (the host's kept.rs)

let kept = null; // the answer to `kept`, asked as the page opens
let removing = false; // whether what a removal does is shown, to confirm it

function countKept() {
  rpcCall('kept', {}, { channel: 'kept' }).then(answer => {
    kept = answer;
    render();
  }).catch(e => {
    if (e.code !== 'superseded') showError(e.message);
  });
}

// What is kept is drawn from each answer.
function pcPart() {
  const size = kept ? fileSize(kept.settings + kept.secrets + kept.catalog + kept.journal + kept.web + kept.log + kept.sample) : '';
  if (kept && els.keptOf !== kept) {
    els.kept = keptEl();
    els.keptOf = kept;
  }
  fillGone();
  fillPartRow(els.removeRow, [t('settings.remove_note')], removing ? [] : [els.remove], removing ? [els.removal] : []);
  return {
    title: t('settings.pc'), scope: kept ? t('settings.outside', { size }) : '', now: size,
    rows: [...(kept ? [els.kept] : []), els.removeRow],
  };
}

function keptEl() {
  const el = newEl('div', 'kept');
  const folder = newEl('div', 'kept__folder');
  const show = button(t('sidebar.show_in_folder'), 'show-data', () => rpcCall('reveal_data').catch(e => showError(e.message)));
  folder.append(newEl('span', 'mono truncate-start', kept.folder), show);
  el.append(folder);
  for (const [name, note, bytes] of [
    [t('settings.name'), t('settings.kept.settings'), kept.settings],
    [t('settings.kept.secrets'), secretsText(), kept.secrets],
    [t('settings.kept.index'), t('settings.kept.index_note'), kept.catalog],
    [t('settings.kept.journal'), t('settings.kept.journal_note'), kept.journal],
    [t('settings.kept.window'), t('settings.kept.window_note'), kept.web],
    [t('settings.kept.log'), t('settings.kept.log_note'), kept.log],
    ...(kept.sample ? [[t('sample.name'), t('settings.kept.sample_note'), kept.sample]] : []),
  ]) {
    const row = newEl('div', 'list-row kept__row');
    row.append(newEl('span', 'row-title', name), newEl('span', 'note', note), newEl('span', 'meta', fileSize(bytes)));
    el.append(row);
  }
  return el;
}

// "3 Google sign-ins, 4 AI keys; only your account on this PC can read them".
function secretsText() {
  const { google, ai, client } = kept;
  const what = [
    ...(google ? [t('settings.kept.google', { n: google })] : []),
    ...(ai ? [t('settings.kept.ai', { n: ai })] : []),
    ...(client ? [t('settings.kept.client')] : []),
  ];
  return what.length ? t('settings.kept.only_you', { what: what.join(', ') }) : t('settings.kept.no_secrets');
}

// The removal: its first click says what goes and what stays, its second
// does it.
function removalEl() {
  const el = newEl('div', 'removal prose');
  el.setAttribute('role', 'alertdialog');
  el.setAttribute('aria-label', t('settings.remove'));
  els.gone = newEl('ul');
  const go = button(t('settings.remove_quit'), 'remove-quit', () => rpcCall('remove_data').catch(e => showError(e.message)),
    'btn btn--danger');
  els.keep = button(t('field.cancel'), 'keep', () => showRemoval(false));
  const foot = newEl('div', 'removal__foot');
  foot.append(go, els.keep);
  el.append(newEl('p', '', t('settings.gone')), els.gone, foot);
  return el;
}

function fillGone() {
  els.gone.replaceChildren(...[
    t('settings.gone.vaults'),
    ...(!kept || kept.google || kept.ai ? [t('settings.gone.secrets')] : []),
    ...(!kept || kept.google ? [t('settings.gone.google')] : []),
    t('settings.gone.start'),
  ].map(text => newEl('li', '', text)));
}

function showRemoval(on) {
  removing = on;
  focusNext = on ? 'keep' : 'remove';
  render();
}

// ----------------------------------------------------------------------------
// Open the page, the focus on the control `key`, if given.
function openSettings(key) {
  removing = false;
  focusNext = key ?? null;
  openVaultOp('settings');
  countKept();
}

// Esc takes a removal back first.
registerVaultPage('settings', { close: () => (removing ? showRemoval(false) : closeVaultArea()), ofVault: false });

registerAction({
  id: 'settings', group: 'go', title: t('settings.name'), icon: '#i-settings', also: t('settings.also'),
  shortcut: SHORTCUT, page: true, place: 'page', end: () => t('palette.page'), run: () => openSettings(),
});
// The rows as commands: the title, the other words, the control focused, and
// when there is one.
for (const [id, title, also, control, when] of [
  ['language', t('settings.language'), t('settings.language_also'), () => 'language'],
  ['theme', t('settings.theme'), t('settings.theme_also'), () => `theme:${pickedTheme()}`],
  ['size', t('settings.size'), t('settings.size_also'), () => 'zoom_in'],
  ['who', t('settings.who'), t('settings.who_also'), () => 'who', vaultOpen],
  ['calendar', t('settings.calendar'), t('settings.calendar_also'), () => 'calendar', vaultOpen],
  ['remove', t('settings.remove'), t('settings.remove_also'), () => 'remove'],
]) {
  registerAction({
    id: `settings.${id}`, group: 'settings', title, icon: '#i-settings', also, page: true, when,
    run: () => openSettings(control()),
  });
}

// Help's menu, at the foot of the vault panel and on the first screen.
export function showHelpMenu(anchor, options) {
  showMenu(anchor, [
    { label: t('dash.card.setup'), dim: !vaultOpen(), run: () => runAction('help.getting_started') },
    { label: t('lessons.name'), dim: !vaultOpen(), run: () => runAction('help.lessons') },
    store.getState().sample
      ? { label: t('puzzles.name'), run: () => runAction('help.puzzles') }
      : { label: t('sample.name'), run: () => runAction('sample.open') },
    { label: t('palette.shortcuts'), run: () => runAction('keys') },
    { label: t('about.name'), separator: true, run: () => runAction('about') },
  ], options);
}
const helpItem = $('help-item');
helpItem.addEventListener('click', () => showHelpMenu(helpItem, { matchWidth: true }));
store.subscribe([state => state.vault_op, state => state.vault_expanded], ([vault_op, vault_expanded]) => {
  setAria(helpItem, 'aria-current', vault_expanded && vault_op === 'about');
});

// ----------------------------------------------------------------------------
// The tabs, and Settings in Workspace, marked while one of them is shown

const tabsEl = $('settings-tabs');
const settingsItem = $('settings-item');
const TABS = { settings: $('tab-general') }; // op -> its tab
for (const tab of tabsEl.querySelectorAll('[data-vault-op]')) TABS[tab.dataset.vaultOp] = tab;
for (const tab of tabsEl.children) {
  tab.setAttribute('role', 'tab');
  tab.setAttribute('aria-controls', 'vault-area-body');
}
const markTab = tabStrip(tabsEl);
registerPageTabs(tabsEl, Object.keys(TABS));

TABS.settings.addEventListener('click', () => openSettings());
settingsItem.addEventListener('click', () => openSettings());
store.subscribe([state => state.vault_op, state => state.vault_expanded], ([vault_op, vault_expanded]) => {
  const tab = vault_expanded ? TABS[vault_op] : undefined;
  setAria(settingsItem, 'aria-current', !!tab);
  if (tab) markTab(tab);
});
