// New entities (panel.md#new-entries): New makes one at once, untitled, and
// the panel shows its card (`selected_new`) until it is left. The host knows
// it as one in edit mode until then (`reportEditing`, model/documents.js)
// and takes one left untouched back.

import { isoInstant, localDay, zonedInstant } from '../core/format.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { serializeMarkdown } from '../editor/markdown.js';
import { projectCalendar } from './blueprint.js';
import { calendarDayOf, newEventCalendar, writableCalendar, writableTaskList } from './calendar.js';
import { entities, projectScope, selectedTaskList } from './entities.js';
import { trySave } from './documents.js';
import { SELECTION, setSelection } from './selection.js';
import { showError, store } from './state.js';
import { LOCAL_ZONE } from './trip.js';

// What an untitled entity's title is asked for with, by its kind.
export function titleHint(kind) {
  return { task: t('new.hint.task'), list: t('new.hint.list'), contact: t('docs.name') }[kind] ?? t('new.label.title');
}

// ----------------------------------------------------------------------------
// What `create_entity` (api.md#structure) takes for a new `kind` (document,
// task, event, contact, list, record): in the project selected in the
// sidebar, an event today from 9:00 to 10:00 in this PC's zone, in that
// project's calendar if it can take new events, else in the one picked for
// them (`newEventCalendar`), a task in the task list selected there, a subtask
// in its parent's, if Google lets it be changed (`writableTaskList`). `prefill`: an event's `day`, or fields of its
// block (`event`: a gap's stay or journey, features/gaps.js); a contact's
// `type`; the `project`
// it starts in, in place of the selected one (a project's New here,
// features/projects.js), or its `projects`; what it is `linked_to`; the task
// it is a `subtask_of`; its body as `html`; its `classification`.
function newEntryArgs(kind, prefill = {}) {
  const scope = prefill.project ?? projectScope();
  const args = { roles: rolesOf(kind, scope, prefill), title: '', projects: prefill.projects ?? (scope ? [scope] : []), labels: [] };
  if (prefill.linked_to) args.linked_to = prefill.linked_to;
  if (prefill.classification) args.classification = prefill.classification;
  if (prefill.html) args.content = serializeMarkdown(new DOMParser().parseFromString(prefill.html, 'text/html').body);
  return args;
}

function rolesOf(kind, scope, { day, event, subtask_of, type = 'person' }) {
  if (kind === 'document') return { document: { type: 'note' } };
  if (kind === 'task') {
    const list = writableTaskList(subtask_of ? entities.get(subtask_of)?.task?.list : selectedTaskList());
    return { task: { status: 'todo', ...(list && { list }), ...(subtask_of && { 'subtask-of': subtask_of }) } };
  }
  if (kind === 'contact') return { contact: { type } };
  if (kind === 'list') return { list: { items: [] } };
  if (kind === 'record') return { record: {} };
  const start = zonedInstant(day ?? localDay(new Date()), '09:00', LOCAL_ZONE);
  const calendar = (scope && writableCalendar(projectCalendar(scope))) || newEventCalendar();
  const block = {
    start: isoInstant(start), end: isoInstant(new Date(start.getTime() + 3600e3)), tz: LOCAL_ZONE,
    ...(calendar && { calendar }), ...event,
  };
  // a day only has no zone
  if (block.start.length === 10) delete block.tz;
  return { event: block };
}

// ----------------------------------------------------------------------------
let making = false; // New was picked and the host hasn't answered yet
let before = null; // the selection the new entity's card took the place of

// Make a new `kind` with `prefill` (`newEntryArgs`) and show its card,
// selected; with `beside` (+ Task, features/new.js) over the entry shown,
// which stays selected, so what is beside it stays about it, and shows again
// once the card is left.
export async function makeNew(kind, { beside = false, ...prefill } = {}) {
  if (making) return;
  making = true;
  try {
    const { id } = await rpcCall('create_entity', newEntryArgs(kind, prefill));
    open(id, beside);
  } catch (e) {
    if (e.code !== 'cancelled') showError(e.message);
  } finally {
    making = false;
  }
}

// Copy the entity `id` and show the copy as a new one, its title to be typed
// over: what is typed in the entity's editor is saved first, so the copy has
// it. An event's goes into the same calendar, or, if Google keeps that one as
// it is, the one picked for new events.
export async function duplicateEntity(id) {
  const doc = entities.get(id);
  if (making || !doc) return;
  making = true;
  trySave(id);
  const calendar = doc.event?.calendar;
  try {
    const copy = await rpcCall('duplicate_entity', {
      id,
      title: doc.title ? t('card.copy_title', { title: doc.title }) : '',
      ...(calendar && { calendar: writableCalendar(calendar) ?? newEventCalendar() }),
    });
    open(copy.id, false);
  } catch (e) {
    if (e.code !== 'cancelled') showError(e.message);
  } finally {
    making = false;
  }
}

// Show the entity `id`, made by a command of its own (New recurring payment,
// features/panel/recurring-payment.js), as a new one.
export function openNew(id) {
  open(id, false);
}

// The panel opens for the card if it is closed, and an open vault page,
// which covers it, closes.
function open(id, beside) {
  const state = store.getState();
  // New picked again on a new entity's card: back to before the first
  const again = state.selected_new && state.selected_new === state.selected_entity;
  if (!beside && !again) before = Object.fromEntries(SELECTION.map(key => [key, state[key]]));
  const day = state.selected_lens === 'calendar' && calendarDayOf(entities.get(id));
  setSelection({
    selected_new: id,
    ...(!beside && { selected_entity: id, selected_thread: null }),
    ...(!beside && day && { selected_day: day }),
  }, { vault_expanded: false, ...(state.panel_size === 'closed' && { panel_size: 'normal' }) });
}

// `id` left the vault (`entity_deleted`, model/events.js): if it is the new
// one shown, the selection is what it was before New.
export function forgetNew(id) {
  const { selected_new, selected_entity } = store.getState();
  if (selected_new !== id) return;
  setSelection({ ...(selected_entity === id && before), selected_new: null });
}
