// A lens row's read-only tag (ui.md#documents, ui.md#timeline): after the
// title, and the signs of its files, of a file not imported yet
// (vault.md#files), of an entity whose file the host can't write, or of an
// event or task Google keeps as it is (`googleLocked`), its tooltip saying
// which.

import { newEl } from '../../core/dom.js';
import { t } from '../../core/text.js';
import { googleKept, googleLocked } from '../../model/calendar.js';

// The tag of `doc`, as the nodes after its title; none for one it can
// change.
export function readOnlyTag(doc) {
  const why = doc.imported === false ? t('lens.not_imported')
    : !doc.writable ? t('lens.read_only_file')
      : googleKept(doc) ? t('event.kept_title')
        : !googleLocked(doc) ? null
          : doc.task ? t('task.list_read_only_title') : t('event.calendar_read_only_title');
  if (!why) return [];
  const tag = newEl('span', 'label', t('lens.read_only'));
  tag.title = why;
  return [' ', tag];
}
