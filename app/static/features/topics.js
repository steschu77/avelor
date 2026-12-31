// A topic's actions (panel.md#topics), the menu of its pill and of its
// header: New here, Star, Archive and Delete, last; the header adds its own
// between them.

import { newGroup } from '../core/rpc.js';
import { t } from '../core/text.js';
import { store } from '../model/state.js';
import { topics } from '../model/entities.js';
import { editEntity, structureCall } from '../model/structure.js';
import { informUndoable } from '../ui/statusbar.js';
import { newTypeItems } from './new.js';

// The menu of the topic `id`: `more`, the header's entries before
// Archive; `beforeDelete`, what goes first (the header saves the
// description). What the host may not do with its file is dim.
export function topicMenu(id, { more = [], beforeDelete = null } = {}) {
  const topic = topics.get(id);
  if (!topic) return [];
  const { starred, archived, writable, deletable } = topic;
  return [
    {
      label: t('topic.new_here'),
      items: newTypeItems({ topic: id }),
    },
    { label: starred ? t('sidebar.unstar') : t('sidebar.star'), run: () => toggleStar(id) },
    ...more,
    { label: archived ? t('header.unarchive') : t('header.archive'), dim: !writable, run: writable ? () => toggleArchive(id) : undefined },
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

// Archive: the host writes `archived` (unarchiving removes it) and pushes
// the topic back, which moves its pill between the active and the
// archived topics. The selection stays.
function toggleArchive(id) {
  const archived = !topics.get(id)?.archived;
  editEntity(id, { archived }, undefined, () => store.getState());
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
