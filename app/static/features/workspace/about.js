// About (ui.md#about): Avelor's version and licenses, what leaves this PC,
// and how to report a problem. Its page, rendered into the expanded vault
// area while its op is "about", from what `about` answers (about.rs), asked
// once.

import { accEl, oncePerFrame } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { showError, store } from '../../model/state.js';
import {
  closeVaultArea, fillPartRow, openVaultOp, partRow, partsPage, registerVaultPage, replaceVaultPage,
} from '../../ui/page.js';
import { openLink } from '../selection.js';

const REPOSITORY = 'https://github.com/steschu77/avelor';

const scheduleRenderAbout = oncePerFrame(renderAbout);

let about = null; // the answer to `about`
const els = {}; // the page's elements, built as it opens (`buildAbout`)

function renderAbout() {
  if (store.getState().vault_op !== 'about' || !about) return;
  const opening = !els.parts?.page.isConnected;
  if (opening) buildAbout();
  fillLicense();
  if (opening) replaceVaultPage(els.parts.page);
}

function buildAbout() {
  els.parts = partsPage({
    title: t('about.name'), text: t('about.intro'), elsewhere: t('about.elsewhere'),
    places: [[t('settings.pc'), t('settings.name'), () => runAction('settings')]],
    ids: ['avelor', 'privacy', 'report'],
  });
  els.parts.fill('avelor', avelorPart());
  els.parts.fill('privacy', privacyPart());
  els.parts.fill('report', reportPart());
}

function button(label, key, run) {
  const el = accEl('button', 'btn', label);
  el.type = 'button';
  el.dataset.focusKey = key;
  el.addEventListener('click', run);
  return el;
}

// ----------------------------------------------------------------------------
// Avelor: its version, its copyright and license, the license's text on a
// press, and the third-party licenses, in the repository
// (development.md#notices).

let licenseShown = false;

function avelorPart() {
  const [name] = about.license.split('\n');
  const copyright = about.license.split('\n').find(line => line.startsWith('Copyright')) ?? '';
  els.toggle = button('', 'license', () => {
    licenseShown = !licenseShown;
    scheduleRenderAbout();
  });
  els.license = partRow(name, [t('about.license_note')], els.toggle);
  els.text = accEl('pre', 'about__text', about.license.trim());
  return {
    title: 'Avelor', scope: '', now: about.version,
    rows: [
      partRow(t('about.version', { version: about.version }), [copyright],
        button(t('about.source'), 'source', () => openLink(REPOSITORY))),
      els.license,
      partRow(t('about.licenses'), [t('about.licenses_note')],
        button(t('about.on_github'), 'notices', () => openLink(`${REPOSITORY}/blob/main/THIRD-PARTY-NOTICES.txt`))),
    ],
  };
}

function fillLicense() {
  els.toggle.textContent = licenseShown ? t('about.hide') : t('about.show');
  els.toggle.setAttribute('aria-expanded', String(licenseShown));
  fillPartRow(els.license, [t('about.license_note')], [els.toggle], licenseShown ? [els.text] : []);
}

// ----------------------------------------------------------------------------
// What leaves this PC

function privacyPart() {
  return {
    title: t('about.privacy'), scope: '', now: '',
    rows: [
      partRow(t('about.google'), [t('about.google_note')]),
      partRow(t('about.ai'), [t('about.ai_note')]),
      partRow(t('about.nothing_else'), [t('about.nothing_else_note')]),
      partRow(t('about.web_view'), [t('about.web_view_note')]),
    ],
  };
}

// ----------------------------------------------------------------------------
// Report a problem: on GitHub, a vulnerability privately, and the log's
// folder, looked through before it is attached.

function reportPart() {
  const log = accEl('span', 'mono about__path', about.log);
  return {
    title: t('about.report'), scope: '', now: '',
    rows: [
      partRow(t('about.issue'), [t('about.issue_note')],
        button(t('about.open_issue'), 'issue', () => openLink(`${REPOSITORY}/issues/new`))),
      partRow(t('about.vulnerability'), [t('about.vulnerability_note')],
        button(t('about.report_privately'), 'vulnerability', () => openLink(`${REPOSITORY}/security/advisories/new`))),
      partRow(t('about.log'), [log, t('about.log_note')],
        button(t('sidebar.show_in_folder'), 'log', () => rpcCall('reveal_log').catch(e => showError(e.message)))),
    ],
  };
}

// ----------------------------------------------------------------------------
function openAbout() {
  licenseShown = false;
  openVaultOp('about');
  if (about) {
    scheduleRenderAbout();
    return;
  }
  rpcCall('about').then(answer => {
    about = answer;
    scheduleRenderAbout();
  }).catch(e => showError(e.message));
}

registerVaultPage('about', { close: closeVaultArea, ofVault: false });
store.subscribe([state => state.vault_op], () => scheduleRenderAbout());

registerAction({
  id: 'about', group: 'go', title: t('about.name'), icon: '#i-info', also: t('about.also'),
  page: true, place: 'page', end: () => t('palette.page'), run: openAbout,
});
