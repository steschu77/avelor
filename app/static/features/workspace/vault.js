// Workspace -> Vault: the open vault, the contacts merged into others with
// Tidy up (`contacts_tidy`), and the files its indexing couldn't read
// (`vault_error`), rendered into the expanded vault area while its op is
// "vault".
// Also `switchVault` and `revealVault`, which the sidebar's vault menu
// offers too.

import { accEl, oncePerFrame, placeChildren } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';

import { newGroup, rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { aliases, vaultSettings } from '../../model/entities.js';
import { showError } from '../../model/state.js';
import { store, vaultOpen } from '../../model/state.js';
import { accSeg, setSeg } from '../../ui/segmented.js';
import { CLASSIFICATIONS } from './models.js';
import { trySave } from '../../model/documents.js';
import { structureCall } from '../../model/structure.js';
import { replaceVaultPage } from '../../ui/page.js';
import { informActions, informUndoable } from '../../ui/statusbar.js';
import { leaveEditModes } from '../header.js';
import { vaultButtons } from '../welcome.js';

const scheduleRenderVault = oncePerFrame(renderVault);
let tidying = false; // while contacts_tidy runs
// contacts_tidy's dry run, `{ key, reply }`, for the aliases and the vault's
// state of `key`; null to ask again, as when the page opens
let counted = null;
let counting = false;

// The page's elements, built as it opens and again as the vault opens or
// closes (`buildVault`); `open`: whether they are an open vault's.
const els = {};

function renderVault() {
  const state = store.getState();
  if (state.vault_op !== 'vault') {
    counted = null;
    return;
  }
  const open = vaultOpen();
  const opening = !els.page?.isConnected || els.open !== open;
  if (opening) buildVault(open);
  if (open) fillVault(state);
  if (opening) replaceVaultPage(els.page);
}

function buildVault(open) {
  els.open = open;
  els.page = accEl('div', 'page vault');
  if (!open) {
    els.page.append(accEl('div', 'page-title', t('workspace.vault')),
      accEl('div', 'page-text', t('vault.none_text')),
      vaultButtons());
    return;
  }
  els.name = accEl('div', 'page-title');
  els.summary = accEl('span', 'meta');
  const head = accEl('div', 'page-head');
  head.append(els.name, els.summary);
  els.path = accEl('div', 'mono truncate-start');
  els.always = [head, els.path, vaultActions(), classificationPart()];
  els.merged = mergedPart();
  els.errors = accEl('div', 'vault__errors');
  els.errorsOf = null;
}

function fillVault(state) {
  els.name.textContent = state.vault_name;
  els.summary.textContent = vaultSummary(state);
  els.path.textContent = state.vault_path;
  fillClassification();
  if (aliases.size) fillMerged(state);
  if (state.vault_errors !== els.errorsOf) fillErrors(state.vault_errors);
  placeChildren(els.page, [
    ...els.always, ...(aliases.size ? [els.merged] : []), ...(state.vault_errors.length ? [els.errors] : []),
  ]);
}

// The file count, marked as indexing until the indexing is done.
function vaultSummary({ vault_state, files_total }) {
  const files = t('count.files', { n: files_total });
  return vault_state === 'indexing' ? t('vault.indexing', { files }) : files;
}

// The open vault's Show in folder, Rebuild index and Switch vault.
function vaultActions() {
  const actions = accEl('div', 'vault__actions');
  const reveal = accEl('button', 'btn', t('sidebar.show_in_folder'));
  reveal.type = 'button';
  reveal.addEventListener('click', revealVault);
  const rebuild = accEl('button', 'btn', t('vault.rebuild'));
  rebuild.type = 'button';
  rebuild.title = t('vault.rebuild_title');
  rebuild.addEventListener('click', rebuildIndex);
  const change = accEl('button', 'btn', t('sidebar.switch_vault'));
  change.type = 'button';
  change.addEventListener('click', switchVault);
  actions.append(reveal, rebuild, change);
  return actions;
}

// What reaches a model of what has no classification of its own
// (vault.md#vault-config, `set_vault_settings`).
const classification = () => vaultSettings().classification ?? 'open';

function classificationPart() {
  const part = accEl('div', 'vault__class');
  part.append(accEl('div', 'label section-head', t('vault.classification')));
  const options = CLASSIFICATIONS.map(([value, label, means]) => [value, label, { title: means }]);
  els.classSeg = accSeg(options, classification(), picked => {
    rpcCall('set_vault_settings', { classification: picked }).catch(e => showError(e.message));
  });
  els.means = accEl('div', 'meta');
  part.append(els.classSeg, els.means);
  return part;
}

function fillClassification() {
  const current = classification();
  setSeg(els.classSeg, current);
  const means = CLASSIFICATIONS.find(([value]) => value === current)?.[2] ?? '';
  els.means.textContent = t('vault.classification_note', { means });
}

// The contacts merged into others, whose old ids still find the kept ones
// (vault.md#contact), how many entries still name them, and Tidy up.
function mergedPart() {
  const part = accEl('div', 'vault__merged');
  els.mergedCount = accEl('span', 'section-head__note');
  const head = accEl('div', 'label section-head', t('vault.merged'));
  head.append(els.mergedCount);
  els.named = accEl('div', 'meta');
  els.tidy = accEl('button', 'btn', t('vault.tidy'));
  els.tidy.type = 'button';
  els.tidy.addEventListener('click', tidyContacts);
  part.append(head, els.named, els.tidy);
  return part;
}

function fillMerged(state) {
  const key = [state.vault_state, ...[...aliases].map(pair => pair.join('>')).sort()].join();
  if (counted?.key !== key) countNamed(key);
  const reply = counted?.key === key ? counted.reply : null;
  els.mergedCount.textContent = String(aliases.size);
  els.named.textContent = reply ? namedText(reply) : t('vault.merged_note');
  els.tidy.disabled = tidying;
}

function countNamed(key) {
  if (counting) return;
  counting = true;
  rpcCall('contacts_tidy', { dry: true }).then(reply => { counted = { key, reply }; },
    () => { counted = { key, reply: null }; }).finally(() => {
    counting = false;
    scheduleRenderVault();
  });
}

function namedText({ rewritten, kept }) {
  const named = rewritten ? t('vault.merged_named', { n: rewritten }) : t('vault.merged_none');
  return kept ? `${named} ${t('contacts_tidy.kept', { n: kept })}` : named;
}

// The files the indexing couldn't read, each with the reason, drawn from
// each list of them.
function fillErrors(errors) {
  els.errorsOf = errors;
  const head = accEl('div', 'label section-head', t('vault.unreadable_files'));
  head.append(accEl('span', 'section-head__note', String(errors.length)));
  els.errors.replaceChildren(head, ...errors.map(({ path, error }) => {
    const row = accEl('div', 'list-row vault__file');
    const name = accEl('span', 'mono truncate-start', path);
    name.title = path;
    row.append(name, accEl('span', 'meta', error));
    return row;
  }));
}

// Re-render while visible when the op or the vault changes.
store.subscribe([
  state => state.vault_op, state => state.vault_state, state => state.vault_errors,
  state => state.files_total, state => state.vault_name, state => state.vault_path,
  state => state.settings_rev, state => state.entities_rev,
], () => scheduleRenderVault());

// ----------------------------------------------------------------------------
// Before the vault opens again (a switch, Rebuild index), every editor
// leaves edit mode and unsaved edits are sent, so they reach the vault they
// belong to and nothing typed while it closes is lost (`forgetVault`).
function sendEdits() {
  leaveEditModes();
  for (const doc_id of store.getState().dirty_docs) trySave(doc_id);
}

// Open another vault, picked on the host; a cancelled picker loses nothing.
export function switchVault() {
  openVault();
}

// Open the vault at `path`, or the one picked; `sure`: without asking. A
// folder the host asks about first (`ask`: the home folder, a drive, one of
// very many files, none a vault yet) is said in the status bar, until its
// x, with Open anyway and Choose another....
function openVault(path = null, sure = false) {
  sendEdits();
  rpcCall('switch_vault', path ? { path, sure } : {}).then(({ path: picked, ask }) => {
    if (ask) askBeforeOpening(picked, ask);
  });
}

function askBeforeOpening(folder, { why, files }) {
  const text = why === 'home' ? t('vault.ask_home', { folder })
    : why === 'root' ? t('vault.ask_root', { folder })
      : t('vault.ask_many', { folder, files: t('count.files', { n: files }) });
  informActions(text, [
    { label: t('vault.open_anyway'), run: () => openVault(folder, true) },
    { label: t('vault.choose_another'), run: () => openVault() },
  ], true);
}

// Read every file of the open vault again: its catalog starts over
// (vault.md#catalog), and the vault opens again as a switch to it does.
function rebuildIndex() {
  sendEdits();
  rpcCall('rebuild_index').catch(e => showError(e.message));
}

// Every entry names the kept contact where it named a merged one, as one
// step; unsaved edits are sent first, as for Rebuild index.
function tidyContacts() {
  if (tidying) return;
  sendEdits();
  tidying = true;
  scheduleRenderVault();
  const group = newGroup('contacts');
  structureCall('contacts_tidy', {}, null, group).then(reply => {
    if (!reply?.conflict) informUndoable(tidiedText(reply), group);
  }, e => showError(e.message)).finally(() => {
    tidying = false;
    counted = null;
    scheduleRenderVault();
  });
}

function tidiedText({ rewritten, kept }) {
  const done = rewritten ? t('contacts_tidy.done', { n: rewritten }) : t('contacts_tidy.done_none');
  return kept ? `${done} ${t('contacts_tidy.kept', { n: kept })}` : done;
}

registerAction({
  id: 'vault.switch', group: 'vault', icon: '#i-library', also: t('vault.switch_also'),
  title: () => (vaultOpen() ? t('sidebar.switch_vault') : t('vault.open_dots')),
  run: switchVault,
});
registerAction({
  id: 'vault.reveal', group: 'vault', title: t('vault.reveal'), icon: '#i-folder', also: t('vault.reveal_also'),
  when: vaultOpen, run: revealVault,
});
registerAction({
  id: 'vault.rebuild', group: 'vault', title: t('vault.rebuild'), icon: '#i-arrow-sync', also: t('vault.rebuild_also'),
  when: vaultOpen, run: rebuildIndex,
});
registerAction({
  id: 'contacts.tidy', group: 'vault', title: t('contacts_tidy.go'), icon: '#i-person', also: t('contacts_tidy.also'),
  when: () => vaultOpen() && aliases.size > 0, run: tidyContacts,
});

// Show the open vault's folder in Explorer (the vault menu, the Vault
// page); on Linux in the file manager.
export function revealVault() {
  rpcCall('reveal_vault').catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}
