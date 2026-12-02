// The status bar (index.html footer.statusbar), a snackbar: it floats over
// the bottom of the main area and slides in while the store's `notices` has
// one to show -- the newest -- and out when it has none. A notice is
// something the host reported:
// - an error (`showError`, model/state.js; the `notice` event at level
//   error, or a failed call nobody handled, below): a failed save,
//   settings it couldn't write, an email a fetch couldn't write. It stays
//   until its x dismisses it; the same text again doesn't stack up (autosave
//   retries a failed save every 4 s).
// - an error of the page's own (below), which the host logs too.
// - what an undo or a redo did, or an auto-sync's new email (the `notice`
//   event at level info). It goes on its own after `NOTICE_INFO_MS`, not
//   while the mouse is over the bar.
// - what a job the user started wrote (the `notice` event with `stays`,
//   jobs.rs's `Answer`), or an import of the page's own (`informResult`):
//   it stays until its x.
// - what the page did that Ctrl+Z takes back, a delete or a link replaced,
//   with Undo (`informUndoable`), an info notice too; so is what needs a
//   vault while none is open, with what makes or opens one
//   (`informActions`, features/welcome.js). A folder asked about before it
//   opens as a vault stays (features/workspace/vault.js).
// One about an entity has Show, which shows it where it lives (the
// `documents.show_made` action, features/lenses/documents.js); one about a
// source's entries shows them filtered to it, in their lens (`sources.show`,
// features/sources.js).
// A file changed outside the app is asked about in a dialog instead
// (features/conflict.js).

import { accEl } from '../core/dom.js';
import { titled } from '../core/dom.js';
import { RpcError, rpcCall, rpcOn } from '../core/rpc.js';
import { runAction } from '../core/actions.js';
import { t, textOf } from '../core/text.js';
import { commitExistingSelection } from '../model/entities.js';
import { showError, store } from '../model/state.js';
import { setNotice } from '../model/state.js';

const NOTICE_INFO_MS = 6000;

const statusbarEl = document.querySelector('footer.statusbar');
// The live region that reads a new notice out: always there, unlike the
// bar, which is hidden while it has nothing to tell.
const saidEl = document.getElementById('statusbar-said');
const noticeTimers = new Map(); // key of an info notice -> the timeout that removes it
let statusbarHovered = false;

function clearNotice(key) {
  clearTimeout(noticeTimers.get(key));
  noticeTimers.delete(key);
  const { notices } = store.getState();
  if (notices.some(n => n.key === key)) {
    store.setState({ notices: notices.filter(n => n.key !== key) });
  }
}

// What the host or the page tells: `show`, what its Show button runs;
// `actions`: more buttons after it, `{ label, run }`, each taking the notice
// away; `stays`: until its x, else it goes after `NOTICE_INFO_MS`.
function showInfo(text, { show = null, actions = [], stays = false } = {}) {
  const key = `info\n${text}`;
  const buttons = show ? [{ label: t('status.show'), run: show }, ...actions] : actions;
  setNotice({ key, text, level: 'info', actions: buttons, stays });
  if (!stays) startNoticeTimer(key);
}

// What Show runs for a notice about `entity`, or about the entries of
// `source` (a vault panel's key, `sourceKeyOf`); none for neither.
function showOf(entity, source) {
  if (entity) return () => runAction('documents.show_made', entity);
  if (source) return () => runAction('sources.show', source);
  return null;
}

// What an import of the page's own wrote, until its x: `entity`, the one
// entity, or `source`, whose entries it wrote.
export function informResult(text, { entity = null, source = null } = {}) {
  showInfo(text, { show: showOf(entity, source), stays: true });
}

// What the page tells with what can be done about it: `actions`, buttons
// `{ label, run }`, each taking the notice away; it goes on its own as an
// info notice does, unless it `stays` until its x.
export function informActions(text, actions, stays = false) {
  showInfo(text, { actions, stays });
}

// What the page did as the step of `group` (a delete, a link replaced, a
// task made for an entry), said with Undo, which takes that step back alone
// (`undo {group}`: not if another came after it, which the host says), the
// selection kept as far as it is there, then runs `after` if it took the
// step back; `show`, what a Show before it runs.
export function informUndoable(text, group, after = null, show = null) {
  showInfo(text, {
    show,
    actions: [{
      label: t('undo.undo'),
      run: () => rpcCall('undo', { group }).then(undone => {
        commitExistingSelection(store.getState());
        if (undone) after?.();
      }),
    }],
  });
}

// (Re)start the time the info notice `key` is shown; while the mouse is
// over the bar, it waits until the mouse leaves.
function startNoticeTimer(key) {
  clearTimeout(noticeTimers.get(key));
  noticeTimers.delete(key);
  if (!statusbarHovered) noticeTimers.set(key, setTimeout(() => clearNotice(key), NOTICE_INFO_MS));
}

statusbarEl.addEventListener('mouseenter', () => {
  statusbarHovered = true;
  for (const timer of noticeTimers.values()) clearTimeout(timer);
  noticeTimers.clear();
});
statusbarEl.addEventListener('mouseleave', () => {
  statusbarHovered = false;
  for (const notice of store.getState().notices) {
    if (notice.level === 'info' && !notice.stays) startNoticeTimer(notice.key);
  }
});

function renderStatusbar(notices) {
  const notice = notices.at(-1);
  // Empty, it slides out with what it showed last.
  statusbarEl.classList.toggle('is-shown', !!notice);
  saidEl.textContent = notice?.text ?? '';
  if (!notice) return;

  statusbarEl.replaceChildren();
  const el = accEl('div', notice.level === 'info' ? 'statusbar__notice' : 'statusbar__notice error-note');
  const text = accEl('span', 'statusbar__text', notice.text);
  text.title = notice.text;
  const actions = (notice.actions ?? []).map(({ label, run }) => {
    const btn = accEl('button', 'tool label', label);
    btn.type = 'button';
    btn.addEventListener('click', () => {
      clearNotice(notice.key);
      run();
    });
    return btn;
  });
  const dismiss = accEl('button', 'tool', '\u00d7');
  dismiss.type = 'button';
  titled(dismiss, t('status.dismiss'));
  dismiss.addEventListener('click', () => clearNotice(notice.key));
  el.append(text, ...actions, dismiss);
  if (notices.length > 1) el.append(accEl('span', 'meta', t('status.more', { n: notices.length - 1 })));
  statusbarEl.append(el);
}

store.subscribe(state => state.notices, renderStatusbar);
rpcOn('notice', ({ level, text, entity = null, source = null, stays = false }) => {
  if (level === 'info') showInfo(textOf(text), { show: showOf(entity, source), stays });
  else showError(textOf(text));
});

// A failed call nobody handled is shown here too, so no failure is only a
// console line: its text, the command's name is the host's log's.
// Superseded and cancelled calls are expected, and stay quiet.
window.addEventListener('unhandledrejection', e => {
  const error = e.reason;
  if (!(error instanceof RpcError)) {
    showPageError(error);
    return;
  }
  e.preventDefault();
  if (error.code === 'superseded' || error.code === 'cancelled') return;
  showError(error.message);
});
window.addEventListener('error', e => showPageError(e.error ?? e.message));

// An error of the page's own, which no code expected: shown, and logged by
// the host (`page_error`) with where it was thrown, its stack's first frame
// (Chromium's `at ...`, WebKit's `name@...`). Each message once per load, and
// `PAGE_ERRORS_MAX` at most, so a loop can't flood the log.
const PAGE_ERRORS_MAX = 20;
const pageErrors = new Set();

function showPageError(error) {
  const message = String(error?.message ?? error);
  if (pageErrors.has(message) || pageErrors.size >= PAGE_ERRORS_MAX) return;
  pageErrors.add(message);
  const frames = String(error?.stack ?? '').split('\n').map(line => line.trim());
  const at = frames.find(line => line.startsWith('at ') || line.includes('@')) ?? '';
  showError(t('page.failed', { message }));
  rpcCall('page_error', { message, at }).catch(() => {});
}
