// What an entry has, as the filter asks for it, and its lack (`not`) where it
// leaves that out (ui.md#filter-bar).

import { t } from '../core/text.js';
import { attachmentsOf, linksOf } from './links.js';

const isLinked = doc => {
  const { to, from, items } = linksOf(doc.doc_id);
  return to.length + from.length + items.length > 0;
};

export const HAS = new Map([
  ['file', { name: t('filter.has_file'), not: t('filter.has_no_file'), holds: doc => Boolean(doc.document?.original) }],
  ['attachments', { name: t('filter.has_attachments'), not: t('filter.has_no_attachments'), holds: doc => attachmentsOf(doc.doc_id).length > 0 }],
  ['links', { name: t('filter.has_links'), not: t('filter.has_no_links'), holds: isLinked }],
]);
