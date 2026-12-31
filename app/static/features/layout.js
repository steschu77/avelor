// The shell's layout (architecture.md#page): the grips that resize the
// vault panel, the panel and its context column, with the widths kept in
// the preferences; the vault area's and the panel's layout, which follow
// `vault_expanded` and `panel_size`; the page items and the sidebar's
// sections; the panel's close, open and expand buttons; F6 between the
// areas; Tab going round.

import { $, setAria, titled } from '../core/dom.js';
import { registerAction, runAction } from '../core/actions.js';
import { t } from '../core/text.js';
import { savePrefs, store } from '../model/state.js';
import { closeVaultArea, openVaultOp, registerVaultPage } from '../ui/page.js';

const root = document.documentElement;
const shell = document.querySelector('.shell');
const topbar = document.querySelector('.topbar');
const main = $('main');
const panel = $('panel');
const sidebar = $('sidebar');
const sidebarDivider = $('sidebar-divider');
const vaultArea = $('vault-area');
const panelContext = panel.querySelector('.panel__context');
const panelDivider = $('panel-divider');
const contextDivider = $('context-divider');
const btnClose = $('doc-close-btn');
const btnOpen = $('panel-open-btn');
const btnExpand = $('doc-expand-btn');

let draggingSidebar = false;
let draggingPanel = false;
let draggingContext = false;
// the CSS defaults (--w-vault-list, --w-panel, --w-expanded-context)
let sidebarWidth = 232;
let panelWidth = 400;
let contextWidth = 400;
let vaultMode = 'normal';

function applyVaultLayout() {
  /* the list keeps its width in both modes */
  root.style.setProperty('--w-vault-list', `${sidebarWidth}px`);
  applyInert();

  if (vaultMode === 'expanded') {
    sidebar.classList.add('is-expanded');
    root.style.setProperty('--w-sidebar', '100vw');
  }
  else if (vaultMode === 'normal') {
    sidebar.classList.remove('is-expanded');
    root.style.setProperty('--w-sidebar', `${sidebarWidth}px`);
  }
}

// What the expanded vault area covers, the area itself while it is closed, the
// closed panel and the panel's context column while it isn't open take neither
// the focus nor a click: the last three are still there, out of sight.
function applyInert() {
  const { panel_size } = store.getState();
  const covered = vaultMode === 'expanded';
  main.toggleAttribute('inert', covered);
  vaultArea.toggleAttribute('inert', !covered);
  panel.toggleAttribute('inert', covered || panel_size === 'closed');
  panelContext.toggleAttribute('inert', panel_size !== 'expanded' && panel_size !== 'chat');
}

function applyPanelLayout() {
  const { panel_size } = store.getState();
  applyInert();
  panel.classList.toggle('is-expanded', panel_size === 'expanded');
  panel.classList.toggle('is-chat', panel_size === 'chat');
  if (panel_size === 'closed') {
    root.style.setProperty('--w-panel', '0px');
    root.style.setProperty('--o-panel', `${panelWidth}px`);

    /* disable resizing */
    panelDivider.style.display = 'none';
  }
  else if (panel_size === 'expanded') {
    root.style.setProperty('--w-panel', '100vw');
    root.style.setProperty('--o-panel', '0px');

    /* disable resizing */
    panelDivider.style.display = 'none';
  }
  else {
    /* normal or half-open: half-open, the panel opens wider over the main
       view by its context column (.panel.is-chat), as it does at full width */
    root.style.setProperty('--w-panel', `${panelWidth}px`);
    root.style.setProperty('--o-panel', '0px');
    panelDivider.style.display = '';
  }
}

const clampSidebarWidth = w => Math.max(180, Math.min(420, w));
const clampPanelWidth = w => Math.max(300, Math.min(800, w));
const clampContextWidth = w => Math.max(240, Math.min(800, w));

// The widths saved in the preferences are the starting layout, not a
// change: applied before the first frame, without easing. A missing one
// keeps the default.
function applySavedWidths(prefs) {
  const saved = key => {
    const width = Number(prefs[key]);
    return width > 0 ? width : null;
  };
  const savedSidebar = saved('sidebar_width');
  const savedPanel = saved('panel_width');
  const savedContext = saved('context_width');
  if (!savedSidebar && !savedPanel && !savedContext) return;

  const eased = [shell, main, panel];
  for (const el of eased) el.classList.add('is-resizing');
  if (savedSidebar) {
    sidebarWidth = clampSidebarWidth(savedSidebar);
    applyVaultLayout();
  }
  if (savedPanel) {
    panelWidth = clampPanelWidth(savedPanel);
    applyPanelLayout();
  }
  if (savedContext) {
    contextWidth = clampContextWidth(savedContext);
    root.style.setProperty('--w-expanded-context', `${contextWidth}px`);
  }
  void shell.offsetWidth; // the widths take effect while easing is off
  for (const el of eased) el.classList.remove('is-resizing');
}
applySavedWidths(store.getState().prefs);

// Remember a width dragged or stepped, unless it is the one saved already.
function saveWidth(key, width) {
  const value = String(Math.round(width));
  if (store.getState().prefs[key] !== value) savePrefs({ [key]: value });
}

sidebarDivider.addEventListener('mousedown', e => {
  draggingSidebar = true;
  shell.classList.add('is-resizing');
  document.body.style.cursor = 'col-resize';
  e.preventDefault();
});

panelDivider.addEventListener('mousedown', e => {
  const { panel_size } = store.getState();
  if (panel_size === 'normal' || panel_size === 'chat') {
    draggingPanel = true;
    panel.classList.add('is-resizing');
    main.classList.add('is-resizing');
    document.body.style.cursor = 'col-resize';
    e.preventDefault();
  }
});

contextDivider.addEventListener('mousedown', e => {
  const { panel_size } = store.getState();
  if (panel_size === 'expanded' || panel_size === 'chat') {
    draggingContext = true;
    panel.classList.add('is-resizing');
    document.body.style.cursor = 'col-resize';
    e.preventDefault();
  }
});

document.addEventListener('mousemove', e => {
  if (draggingContext) {
    /* the panel ends at the window's right edge, so the context's width is the distance to it;
       half-open, the panel grows with it (.panel.is-chat) */
    contextWidth = clampContextWidth(window.innerWidth - e.clientX);
    root.style.setProperty('--w-expanded-context', `${contextWidth}px`);
  }
  if (draggingSidebar) {
    sidebarWidth = clampSidebarWidth(e.clientX);
    applyVaultLayout();
  }
  if (draggingPanel) {
    /* half-open, the context column is right of the card */
    const beside = store.getState().panel_size === 'chat' ? contextWidth : 0;
    panelWidth = clampPanelWidth(window.innerWidth - e.clientX - beside);
    applyPanelLayout();
  }
});

document.addEventListener('mouseup', () => {
  if (draggingSidebar) saveWidth('sidebar_width', sidebarWidth);
  if (draggingPanel) saveWidth('panel_width', panelWidth);
  if (draggingContext) saveWidth('context_width', contextWidth);
  draggingSidebar = false;
  draggingPanel = false;
  draggingContext = false;
  shell.classList.remove('is-resizing');
  panel.classList.remove('is-resizing');
  main.classList.remove('is-resizing');
  document.body.style.cursor = '';
});

// A focused grip moves by its arrow keys, a step at a time, in the modes
// its drag works in; each step is saved.
const GRIP_STEP = 16;
function gripKeys(grip, move) {
  grip.addEventListener('keydown', e => {
    if (e.altKey || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
    e.preventDefault();
    move(e.key === 'ArrowLeft' ? -GRIP_STEP : GRIP_STEP);
  });
}
gripKeys(sidebarDivider, step => {
  sidebarWidth = clampSidebarWidth(sidebarWidth + step);
  applyVaultLayout();
  saveWidth('sidebar_width', sidebarWidth);
});
gripKeys(panelDivider, step => {
  const { panel_size } = store.getState();
  if (panel_size !== 'normal' && panel_size !== 'chat') return;
  panelWidth = clampPanelWidth(panelWidth - step);
  applyPanelLayout();
  saveWidth('panel_width', panelWidth);
});
gripKeys(contextDivider, step => {
  const { panel_size } = store.getState();
  if (panel_size !== 'expanded' && panel_size !== 'chat') return;
  contextWidth = clampContextWidth(contextWidth - step);
  root.style.setProperty('--w-expanded-context', `${contextWidth}px`);
  saveWidth('context_width', contextWidth);
});

// The vault area's layout follows `vault_expanded` (`openVaultOp`,
// `closeVaultArea`, ui/page.js).
store.subscribe(state => state.vault_expanded, vault_expanded => {
  vaultMode = vault_expanded ? 'expanded' : 'normal';
  applyVaultLayout();
});

// A page item is highlighted only while its page is shown; a click opens its
// page, and Esc closes it. A tab of Settings is one too, its icon only for Go
// to. Sources, AI models and Vault stay while a vault opens (Rebuild index
// opens the same one again).
const vaultOpNavs = [sidebar, topbar].flatMap(el => [...el.querySelectorAll('[data-vault-op]')]);
const NOT_OF_A_VAULT = new Set(['sources', 'models', 'vault']);
for (const nav of vaultOpNavs) {
  const op = nav.dataset.vaultOp;
  nav.addEventListener('click', () => openVaultOp(op));
  registerVaultPage(op, { close: closeVaultArea, ofVault: !NOT_OF_A_VAULT.has(op) });
  registerAction({
    id: `workspace.${op}`, group: 'go', title: nav.textContent.trim(), icon: nav.dataset.icon ?? nav.querySelector('use').getAttribute('href'),
    also: nav.dataset.also, page: true, place: 'page', end: () => t('palette.page'),
    run: () => openVaultOp(op),
  });
}
store.subscribe([state => state.vault_op, state => state.vault_expanded], ([vault_op, vault_expanded]) => {
  for (const nav of vaultOpNavs) setAria(nav, 'aria-current', vault_expanded && nav.dataset.vaultOp === vault_op);
});

// New, its menu of types at the item (`new`, features/new.js)
$('new-item').addEventListener('click', e => runAction('new', e.currentTarget));

// collapsible sections: a label owns the siblings up to the next label
for (const section of sidebar.querySelectorAll('.nav-section')) {
  section.setAttribute('aria-expanded', 'true');
  section.addEventListener('click', () => {
    const expanded = section.getAttribute('aria-expanded') !== 'true';
    section.setAttribute('aria-expanded', String(expanded));
    for (let el = section.nextElementSibling; el && !el.classList.contains('nav-section'); el = el.nextElementSibling) {
      el.hidden = !expanded;
    }
  });
}

for (const btn of sidebar.querySelectorAll('.nav-section__add')) {
  btn.addEventListener('click', e => e.stopPropagation());
}

// Close and Open are at the same place, and the focus goes from one to the
// other, not scrolled to: the panel is still sliding.
function closePanel() {
  store.setState({ panel_size: 'closed' });
  btnOpen.focus({ preventScroll: true });
}
function openPanel() {
  store.setState({ panel_size: 'normal' });
  btnClose.focus({ preventScroll: true });
}
btnClose.addEventListener('click', closePanel);
btnOpen.addEventListener('click', openPanel);

function toggleFullWidth() {
  store.setState({ panel_size: store.getState().panel_size === 'expanded' ? 'normal' : 'expanded' });
}
btnExpand.addEventListener('click', toggleFullWidth);

registerAction({
  id: 'panel.open', group: 'window', title: t('panel.open_panel'), icon: '#i-panel-right',
  when: () => store.getState().panel_size === 'closed', run: openPanel,
});
registerAction({
  id: 'panel.close', group: 'window', title: t('panel.close_panel'), icon: '#i-panel-right-contract',
  when: () => store.getState().panel_size !== 'closed', run: closePanel,
});
registerAction({
  id: 'panel.full_width', group: 'window', icon: '#i-panel-right-expand',
  title: () => (store.getState().panel_size === 'expanded' ? t('panel.restore') : t('panel.full_width')),
  run: toggleFullWidth,
});

// The layout follows `panel_size`; the expand button shows and says what it
// does, Open is there while the panel is closed.
store.subscribe(state => state.panel_size, panel_size => {
  btnOpen.hidden = panel_size !== 'closed';
  const icon = panel_size === 'expanded' ? '#i-panel-right-contract' : '#i-panel-right-expand';
  btnExpand.querySelector('use').setAttribute('href', icon);
  titled(btnExpand, panel_size === 'expanded' ? t('panel.restore') : t('panel.expand'));
  applyPanelLayout();
});

// F6 and Shift+F6 move the focus between the areas, the top bar, the
// vault panel, the main view and the panel, as many desktop apps do: onto
// what is current or selected there, else its first control.
const AREA_STOPS = 'button:not(:disabled), input:not(:disabled), select, textarea, [tabindex="0"]';
function focusArea(step) {
  const areas = [topbar, sidebar, main, panel]
    .filter(el => !el.hasAttribute('inert') && (el !== panel || store.getState().panel_size !== 'closed'));
  const at = areas.findIndex(el => el.contains(document.activeElement));
  const n = areas.length;
  const area = areas[at < 0 ? (step > 0 ? 0 : n - 1) : (at + step + n) % n];
  const stops = [...area.querySelectorAll(AREA_STOPS)].filter(el => el.getClientRects().length);
  const stop = stops.find(el => el.matches('[aria-current="true"]'))
    ?? stops.find(el => el.matches('[aria-selected="true"]')) ?? stops[0];
  stop?.focus();
}
registerAction({
  id: 'layout.next_area', group: 'go', title: t('layout.next_area'), icon: '#i-arrow-right', also: t('layout.area_also'),
  shortcut: 'F6', run: () => focusArea(1),
});
registerAction({
  id: 'layout.previous_area', group: 'go', title: t('layout.previous_area'), icon: '#i-arrow-right', also: t('layout.area_also'),
  shortcut: 'Shift+F6', run: () => focusArea(-1),
});

// Tab past the last control goes to the first, Shift+Tab before the first
// to the last: beyond them the web view gives the focus away, and Shift+Tab
// doesn't bring it back. Inert parts, closed dialogs, what is hidden (the
// status bar fades out with its buttons) and a modal dialog's outside don't
// count; a key the editor or a menu took is left alone. With nothing
// focused (a control lost the focus as it was disabled or taken out) Tab
// goes on from the control focused last, or from where the pointer was
// pressed since.
const TAB_STOPS = 'a[href], button, input:not([type="hidden"]), select, textarea, summary, [tabindex], [contenteditable]:not([contenteditable="false"])';
function tabCandidates() {
  let root = document;
  try {
    root = document.querySelector('dialog:modal') ?? document;
  } catch {
    // no :modal in this engine
  }
  return [...root.querySelectorAll(TAB_STOPS)];
}
const tabbable = el => el.tabIndex >= 0 && !el.disabled && !el.closest('[inert], dialog:not([open])')
  && el.getClientRects().length && getComputedStyle(el).visibility === 'visible';
function tabStop(last) {
  const found = tabCandidates();
  if (last) found.reverse();
  return found.find(tabbable);
}
// The first control after `from`, or with `back` the last before it.
function tabStopBeside(from, back) {
  const side = back ? Node.DOCUMENT_POSITION_PRECEDING : Node.DOCUMENT_POSITION_FOLLOWING;
  const found = tabCandidates().filter(el => from.compareDocumentPosition(el) & side);
  if (back) found.reverse();
  return found.find(tabbable);
}
let tabFrom = null; // the control focused last, or what the pointer pressed since
document.addEventListener('pointerdown', e => { tabFrom = e.target; }, true);
document.addEventListener('focusin', e => {
  // WebKit's own way back into the view (Tab past the last control with
  // nothing focused) lands on the page's first control even when it is inert
  if (e.target.closest?.('[inert]')) {
    tabStop(false)?.focus();
    return;
  }
  tabFrom = e.target;
});
document.addEventListener('keydown', e => {
  // by its place: WebKitGTK names the key `Unidentified` with Shift
  if (e.code !== 'Tab' || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return;
  const active = document.activeElement ?? document.body;
  if (active === document.body) {
    const next = (tabFrom?.isConnected && tabStopBeside(tabFrom, e.shiftKey)) || tabStop(e.shiftKey);
    if (!next) return;
    e.preventDefault();
    next.focus();
    return;
  }
  const edge = tabStop(!e.shiftKey);
  if (!edge) return;
  const past = e.shiftKey
    ? edge === active || edge.compareDocumentPosition(active) & Node.DOCUMENT_POSITION_PRECEDING
    : edge === active || (edge.compareDocumentPosition(active) & Node.DOCUMENT_POSITION_FOLLOWING && !edge.contains(active));
  if (!past) return;
  e.preventDefault();
  tabStop(e.shiftKey)?.focus();
});
