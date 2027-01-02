// The page's entry (architecture.md#page): it starts the lenses, wires the
// renders to the model (the lenses, the sidebar, the dirty dots), closes a
// page about the old vault when another opens, and tells the host the page
// listens (`ready`). Nothing imports it.
//
// Its imports run the page's modules (development.md#the-bundled-page): each
// module that acts when it loads -- registers an action, a page, a tab or a
// lens, subscribes to the store, listens to the host or the DOM -- is
// imported here, in the order it acts: the menu's Esc before the vault pages'
// (core/actions.js), the context tabs as the strip shows them
// (features/context.js). A module that only declares names runs when
// another first imports it.

import { rpcCall, rpcOn } from './core/rpc.js';
import { store } from './model/state.js';
import { isDirty } from './model/documents.js';
import './model/events.js';
import { startLessons } from './model/lessons.js';
import './ui/menu.js';
import './ui/dropzone.js';
import { shownVaultPage } from './ui/page.js';
import './ui/statusbar.js';
import { invalidateLenses, restoreLens } from './features/lenses/registry.js';
import { shownCards } from './features/panel/panel.js';
import './features/dashboard/dashboard.js';
import './features/close.js';
import './features/jobs.js';
import './features/filter-bar.js';
import './features/words.js';
import './features/panel/find.js';
import './features/conflict.js';
import './features/workspace/sources-page.js';
import './features/import/files.js';
import './features/import/scans.js';
import './features/import/email.js';
import './features/merge-contacts.js';
import './features/workspace/ai-accounts.js';
import './features/workspace/trash.js';
import './features/workspace/settings.js';
import './features/workspace/about.js';
import './features/lessons.js';
import './features/assistant/assistant.js';
import './features/new.js';
import './features/linked.js';
import './features/undo.js';
import './features/layout.js';
import './features/window.js';
import './features/welcome.js';
import './features/start.js';
import './features/sample.js';
import { scheduleRenderSidebar } from './features/sidebar.js';
import { getDocRows, initDocumentsLens, revealInDocuments } from './features/lenses/documents.js';
import { restoreSelection } from './features/selection.js';
import './features/lenses/assistant.js';
import './features/lenses/topics.js';
import './features/lenses/timeline.js';
import { initCalendarLens } from './features/lenses/calendar.js';
import './features/lenses/bank.js';
import './features/lenses/people.js';
import './features/panel/transaction.js';
import './features/panel/recurring-payment.js';
import './features/panel/id-documents.js';
import './features/panel/contact-parts.js';
import './features/import/notes.js';
import './features/history.js';
import './features/palette.js';

initDocumentsLens();
initCalendarLens();
restoreLens();
restoreSelection(revealInDocuments);

// The lenses and the sidebar follow the model (model/events.js): the
// entities as they are now, the topics, accounts and folder watches the
// sidebar lists, the threads and topics the Documents lens groups by
// (`commitThreadChange`), the topics the Timeline lens's rows name,
// those the Bank lens's transactions are in through their links, those
// the People lens's contacts are in, and the Topics lens's tiles and page; the Bank lens also follows the watches
// (an account's source).
store.subscribe(state => state.entities_rev, () => {
  invalidateLenses();
  scheduleRenderSidebar();
});
store.subscribe([state => state.topics_rev, state => state.accounts_rev, state => state.watches_rev],
  () => scheduleRenderSidebar());
store.subscribe([state => state.cards_rev, state => state.topics_rev],
  () => invalidateLenses('topics', 'documents', 'timeline', 'bank', 'people'));
store.subscribe(state => state.watches_rev, () => invalidateLenses('bank'));

function updateDirtyIndicator(doc_id) {
  for (const row of getDocRows(doc_id)) row.querySelector('.dirty-dot').hidden = !isDirty(doc_id);
  const controller = shownCards.get(doc_id);
  if (controller) controller.dirtyDot.hidden = !isDirty(doc_id);
}

// The dots of the documents with unsaved edits, in the table's rows and on
// the cards, follow `dirty_docs` (`setDirty`, model/documents.js); a row or
// a card built later shows its own (`isDirty`).
let dirtyShown = new Set();
store.subscribe(state => state.dirty_docs, dirty_docs => {
  for (const doc_id of dirtyShown) if (!dirty_docs.has(doc_id)) updateDirtyIndicator(doc_id);
  for (const doc_id of dirty_docs) if (!dirtyShown.has(doc_id)) updateDirtyIndicator(doc_id);
  dirtyShown = dirty_docs;
});

// The filter changed: re-render the filtered lenses and the sidebar's
// highlights.
store.subscribe(state => state.filter, () => {
  invalidateLenses();
  scheduleRenderSidebar();
});

// Another vault opens (`forgetVault`, model/events.js): the page shown
// closes, unless it isn't about a vault (`ofVault: false`: Accounts, the
// Vault page, Settings and About).
rpcOn('vault', ({ state }) => {
  const page = shownVaultPage();
  if (state === 'indexing' && page && page.ofVault !== false) page.close();
});

// Once the page has rendered a vault open, the host no longer counts it as
// being opened (`vault_shown`): the renders run in the next frame, and a
// task queued there runs after them.
store.subscribe(state => state.vault_state, vault_state => {
  if (vault_state === 'open') requestAnimationFrame(() => setTimeout(() => rpcCall('vault_shown')));
});

// The page listens: the host opens the vault of the last session, and
// says which (none: the first screen, or why it didn't open the
// last one, `closed`), Google's client, the language, the zoom, who the user is,
// where a new vault goes, what the commands need, and whether the
// lessons start (`--lessons`).
rpcCall('ready').then(({ vault, closed, google_client, language, zoom, me, vaults_in, env_keys, proposed_models, needs, lessons }) => {
  store.setState({ welcome: !vault, closed, google_client, language, zoom, me, vaults_in, env_keys, proposed_models, needs });
  if (lessons) startLessons();
});
