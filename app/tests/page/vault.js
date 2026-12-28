// A vault for the page's tests: its entities and projects, put into the model
// as the host's events do (model/events.js), without a filter.

import { parseDate } from '../../static/core/format.js';
import { aliases, entities, keepAliases, projects, threads } from '../../static/model/entities.js';
import { store } from '../../static/model/state.js';

const UNFILTERED = { selected_project: null, selected_source: null, selected_labels: [], word_filter: null };

// The vault of `metas`, each an entity, a project or a thread as its event brings it
// (api.md#events), in place of the one before.
export function vault(...metas) {
  entities.clear();
  aliases.clear();
  projects.clear();
  threads.clear();
  for (const meta of metas) {
    if (meta.kind === 'project') {
      projects.set(meta.id, { name: meta.title, starred: false, archived: false, ...meta });
    } else if (meta.kind === 'thread') {
      threads.set(meta.id, meta);
    } else {
      change(meta);
    }
  }
  raise(UNFILTERED);
}

// The entity of `meta` as it is now, and one that is gone.
export function put(meta) {
  change(meta);
  raise();
}
export function remove(id) {
  keepAliases(id, null);
  entities.delete(id);
  raise();
}

function change(meta) {
  const doc = entity(meta);
  keepAliases(meta.id, doc);
  entities.set(meta.id, doc);
}

function raise(also) {
  store.setState({ ...also, entities_rev: store.getState().entities_rev + 1 });
}

// An entity as the page keeps it.
export function entity(meta) {
  const date = parseDate(meta.date);
  return {
    ...meta,
    doc_id: meta.id,
    date,
    end: parseDate(meta.event?.end),
    due: parseDate(meta.task?.due),
    done: parseDate(meta.task?.done),
    all_day: date && meta.date.length === 10,
  };
}
