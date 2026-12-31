// Import, under New in the vault panel (import.md#files): a menu of what
// brings files in without a folder watch: files, each at once, or a folder's
// through Import scans or Import PDFs (scans.js).

import { $ } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { canRun } from '../../model/state.js';
import { projectsFor } from '../../model/entities.js';
import { IMPORT_ICON, KIND_ICONS } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { selectById } from '../selection.js';

registerAction({
  id: 'import.files', group: 'get', title: t('import.files'), icon: IMPORT_ICON, also: t('import.files_also'),
  when: () => canRun('import_files'), run: importFiles,
});

$('import-item').addEventListener('click', e => showMenu(e.currentTarget, [
  { label: t('import.file'), icon: KIND_ICONS.document.icon, dim: !canRun('import_files'), run: () => runAction('import.files') },
  { label: t('import.images_from'), icon: '#i-image', dim: !canRun('scan_list'), run: () => runAction('import.images') },
  { label: t('import.pdfs_from'), icon: '#i-document-pdf', dim: !canRun('scan_list'), run: () => runAction('import.pdf') },
], { head: t('sidebar.import') }));

// Files the user picks, each a document of its own in the project selected in
// the sidebar; one alone shows its card.
function importFiles() {
  rpcCall('import_files', { projects: projectsFor('') }).then(({ imported }) => {
    if (imported.length === 1) selectById(imported[0]);
  });
}
