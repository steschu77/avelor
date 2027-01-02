// A topic's actions (panel.md#topics), the menu of its pill and of its
// page: New here, Star, how it ended (Done, Sold, ...), or Unarchive, and
// Delete, last; the page adds its own between them.

import { timeNow } from '../core/clock.js';
import { DATE_FORMAT, localDay, parseDate } from '../core/format.js';
import { newGroup } from '../core/rpc.js';
import { t } from '../core/text.js';
import { store } from '../model/state.js';
import { topics } from '../model/entities.js';
import { ENDS, kindOf } from '../model/blueprint.js';
import { editEntity, structureCall } from '../model/structure.js';
import { showMenu } from '../ui/menu.js';
import { informUndoable } from '../ui/statusbar.js';
import { newTypeItems } from './new.js';

// The menu of the topic `id`, whose button is `anchor`: `more`, the
// page's entries before its end; `beforeDelete`, what goes first (the
// page saves the description). What the host may not do with its file is
// dim.
export function topicMenu(id, anchor, { more = [], beforeDelete = null } = {}) {
  const topic = topics.get(id);
  if (!topic) return [];
  const { starred, archived, writable, deletable } = topic;
  const ends = (kindOf(topic.topic)?.ends ?? []).map(end => ({
    label: ENDS[end].ask, dim: !writable, run: writable ? () => askEnd(id, end, anchor) : undefined,
  }));
  return [
    {
      label: t('topic.new_here'),
      items: newTypeItems({ topic: id }),
    },
    { label: starred ? t('sidebar.unstar') : t('sidebar.star'), run: () => toggleStar(id) },
    ...more,
    ...(archived ? [{ label: t('header.unarchive'), dim: !writable, run: writable ? () => writeEnd(id, null) : undefined }] : ends),
    {
      label: t('header.delete'), armed: t('topic.delete_armed'), separator: true, dim: !deletable,
      run: deletable ? () => deleteTopic(id, beforeDelete) : undefined,
    },
  ];
}

// The star: the host writes `starred` (unstarring removes it) and pushes
// the topic back as `entity`, which re-sorts the pills. The selection,
// the filter and an open page stay.
export function toggleStar(id) {
  const starred = !topics.get(id)?.starred;
  editEntity(id, { starred }, undefined, () => store.getState());
}

// The day the topic `id` ended, asked for at its button, today at first;
// Enter writes it.
function askEnd(id, end, anchor) {
  const { label } = ENDS[end];
  const rows = day => [{
    label: t('topic.ended_on', { how: label, day: DATE_FORMAT.format(parseDate(day)) }),
    run: () => writeEnd(id, { on: day, as: end }),
  }];
  showMenu(anchor, [], { head: label, filter: { type: 'date', placeholder: t('props.date'), value: localDay(timeNow()), rows } });
}

// The end of a topic: the host writes `ended` and `archived` (Unarchive
// removes both) and pushes the topic back, which moves its pill between the
// active and the archived topics. The selection stays.
function writeEnd(id, ended) {
  editEntity(id, { ended }, undefined, () => store.getState());
}

// Delete: the host takes the topic out of its members and moves its file
// to `.trash`, and `onEntityDeleted` clears the filter; said with Undo.
// `before` runs first, so if the delete fails no edit is lost.
function deleteTopic(id, before = null) {
  before?.();
  const title = topics.get(id)?.name || t('untitled');
  const group = newGroup('delete');
  structureCall('delete_entity', { id }, () => store.getState(), group).then(() =>
    informUndoable(t('undo.delete_entity', { title }), group));
}
