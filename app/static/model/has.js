// What an entry has or lacks, as the filter asks for it (ui.md#filter-bar).

import { t } from '../core/text.js';
import { attachmentsOf, linksOf } from './links.js';

const isLinked = doc => {
  const { to, from, items } = linksOf(doc.doc_id);
  return to.length + from.length + items.length > 0;
};

export const HAS = new Map([
  ['file', { name: t('filter.has_file'), holds: doc => Boolean(doc.document?.original) }],
  ['attachments', { name: t('filter.has_attachments'), holds: doc => attachmentsOf(doc.doc_id).length > 0 }],
  ['links', { name: t('filter.has_links'), holds: isLinked }],
  ['no-links', { name: t('filter.has_no_links'), holds: doc => !isLinked(doc) }],
]);
