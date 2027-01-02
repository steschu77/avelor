// Are these your own? (ui.md#whose): in the sample vault, asked before
// something of the user's own comes in, an import, a source, a bank account:
// it would lie among made-up papers. `bringIn(run)` runs what was pressed,
// at once outside the sample and after Just trying, else as answered here, in
// the user's own vault once that is open (`whenOpened`).

import { runAction } from '../core/actions.js';
import { newEl } from '../core/dom.js';
import { t } from '../core/text.js';
import { savePrefs, store } from '../model/state.js';
import { iconEl } from '../ui/icons.js';
import { closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';

export function bringIn(run) {
  const { sample, prefs } = store.getState();
  if (!sample || prefs.sample_trying === 'yes') return run();
  openVaultOp('whose', t('whose.title'));
  const page = newEl('div', 'page whose');
  const ways = newEl('div', 'whose__ways');
  const own = sample.back
    ? way('#i-library', t('whose.back'), t('whose.back_note'), t('sample.back'), () => runAction('sample.back', run))
    : way('#i-library', t('whose.own'), t('whose.own_note'), t('whose.own_go'), () => runAction('vault.new', run));
  own.querySelector('.btn').classList.add('btn--primary');
  ways.append(own, way('#i-search', t('whose.trying'), t('whose.trying_note'), t('whose.trying_go'), () => {
    savePrefs({ sample_trying: 'yes' });
    closeVaultArea();
    run();
  }));
  const cancel = newEl('button', 'btn btn--ghost', t('field.cancel'));
  cancel.type = 'button';
  cancel.addEventListener('click', closeVaultArea);
  page.append(newEl('div', 'page-title', t('whose.title')), newEl('p', 'page-text', t('whose.text')), ways, cancel);
  replaceVaultPage(page);
  own.querySelector('.btn').focus({ preventScroll: true });
}
registerVaultPage('whose', { close: closeVaultArea });

function way(icon, name, note, label, run) {
  const el = newEl('div', 'whose__way');
  const go = newEl('button', 'btn', label);
  go.type = 'button';
  go.addEventListener('click', run);
  el.append(iconEl(icon), newEl('span', 'subtitle', name), newEl('span', 'note', note), go);
  return el;
}

// ----------------------------------------------------------------------------
let waiting = null; // { run, path, dropped }: what runs once the user's own vault is open

// Run `run` once a vault that isn't the sample is open and read, which may
// be so already; with `path`, once that very one is, as the one before stays
// open while its jobs end; if another opens instead, `dropped` runs.
export function whenOpened(run, path = null, dropped = () => {}) {
  waiting = { run, path, dropped };
  runWaiting();
}

function runWaiting() {
  const { sample, vault_state, vault_path } = store.getState();
  if (!waiting || sample || vault_state !== 'open' || (waiting.path ?? vault_path) !== vault_path) return;
  const { run } = waiting;
  waiting = null;
  run();
}
store.subscribe([state => state.sample, state => state.vault_state], runWaiting);
store.subscribe(state => state.vault_path, path => {
  if (!waiting?.path || waiting.path === path) return;
  const { dropped } = waiting;
  waiting = null;
  dropped();
});
