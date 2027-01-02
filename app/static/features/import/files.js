// Import, under New in the vault panel (import.md#files): a menu of what
// brings files in without a folder watch: files, each at once, or a folder's
// through Import scans or Import PDFs (scans.js), its emails through Fetch
// email's page (email.js).

import { $ } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { canRun } from '../../model/state.js';
import { topicsFor } from '../../model/entities.js';
import { IMPORT_ICON, KIND_ICONS } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { selectById } from '../selection.js';
import { bringIn } from '../whose.js';

registerAction({
  id: 'import.files', group: 'get', title: t('import.files'), icon: IMPORT_ICON, also: t('import.files_also'),
  when: () => canRun('import_files'), run: () => bringIn(() => importFiles()),
});

$('import-item').addEventListener('click', e => showMenu(e.currentTarget, [
  { label: t('import.file'), icon: KIND_ICONS.document.icon, dim: !canRun('import_files'), run: () => runAction('import.files') },
  { label: t('import.images_from'), icon: '#i-image', dim: !canRun('scan_list'), run: () => runAction('import.images') },
  { label: t('import.pdfs_from'), icon: '#i-document-pdf', dim: !canRun('scan_list'), run: () => runAction('import.pdf') },
  { label: t('import.emails_from'), icon: KIND_ICONS.email.icon, dim: !canRun('email_folder_search'), run: () => runAction('import.emails') },
], { head: t('sidebar.import') }));

// Files the user picks, each a document of its own in the topic selected in
// the sidebar; one alone shows its card. `picked`: those picked before
// (`pick_files`).
export function importFiles(picked = false) {
  rpcCall('import_files', { topics: topicsFor(''), ...(picked ? { picked } : {}) }).then(({ imported }) => {
    if (imported.length === 1) selectById(imported[0]);
  });
}
