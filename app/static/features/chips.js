// The chips (panel.md#cards): projects, labels, links, contacts and entities
// by name, each selecting what it names, with an x where it can be taken
// away; and a task's tags.

import { accEl, titled } from '../core/dom.js';
import { compareText, parseDate } from '../core/format.js';
import { t } from '../core/text.js';
import { isOverdue } from '../model/calendar.js';
import { entities, entityById, parseContact, projects, projectsInOrder, threads } from '../model/entities.js';
import { KIND_ICONS, docIcon, iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { selectById, selectTransaction } from './selection.js';

// The x at a chip's end: `title` says what it takes away, `run` does it;
// `key` is its focus key, for a chip `drawRows` draws.
export function chipRemove(title, run, key = null) {
  const remove = titled(accEl('button', 'chip__remove', '\u00d7'), title);
  remove.type = 'button';
  if (key) remove.dataset.focusKey = key;
  remove.addEventListener('click', run);
  return remove;
}

// ----------------------------------------------------------------------------
// The projects `project_ids` as chips, each with an x that calls
// `onRemove(project_id)` -- no x without it (an entity the host can't
// write). Projects not in the vault are left out. `renameProjectChips`
// (features/panel/panel.js) keeps the names in the panel current.
export function projectChips(project_ids, onRemove) {
  return project_ids.filter(project_id => projects.has(project_id)).map(project_id => {
    const chip = accEl('span', 'chip');
    chip.dataset.project = project_id;
    const name = accEl('span', '', projects.get(project_id).name);
    chip.append(name);
    if (onRemove) chip.append(chipRemove(t('panel.remove_project'), () => onRemove(project_id), `project-remove:${project_id}`));
    return chip;
  });
}

// ----------------------------------------------------------------------------
// Labels as chips, each with an x that calls `onChange(labels)` with
// the label removed -- no x without it; `removeTitle(label)` titles the x.
export function labelChips(labels, onChange, removeTitle = label => t('panel.remove_label', { label })) {
  return labels.map(label => {
    const chip = accEl('span', 'chip chip--label', label);
    if (onChange) chip.append(chipRemove(removeTitle(label), () => onChange(labels.filter(t => t !== label)), `label-remove:${label}`));
    return chip;
  });
}

const STAR_ICON = '#i-star-filled';

// The "+" chip after a row of project and label chips. It opens a menu with
// a filter: the active projects, starred first (none without `onJoin`), and
// the labels in use -- but those in `has` ({ projects, labels }) -- and "New
// label" for a text that names none. A pick calls `onJoin(project_id)` or
// `onAddLabel(label)`.
export function addChip(has, { onJoin = null, onAddLabel }) {
  const add = accEl('button', 'chip chip--action', '+');
  add.type = 'button';
  add.dataset.focusKey = 'chip-add';
  titled(add, onJoin ? t('panel.add_project_label') : t('panel.add_label'));
  add.addEventListener('click', () => {
    const projectItems = !onJoin ? [] : projectsInOrder()
      .filter(p => !p.archived && !has.projects.includes(p.id))
      .map(p => ({ label: p.name, icon: p.starred ? STAR_ICON : '', run: () => onJoin(p.id) }));
    const used = new Set();
    for (const doc of entities.values()) for (const label of doc.labels ?? []) used.add(label);
    const labelItems = [...used].filter(label => !has.labels.includes(label)).sort(compareText)
      .map(label => ({ label: label, run: () => onAddLabel(label) }));
    const known = new Set([...used, ...has.labels].map(label => label.toLowerCase()));
    const newLabel = text => known.has(text.toLowerCase())
      ? []
      : [{ label: t('panel.new_label', { label: text }), run: () => onAddLabel(text) }];
    const projectHead = onJoin ? [{ head: t('sidebar.projects') }, ...projectItems] : [];
    showMenu(add, [...projectHead, { head: t('panel.labels') }, ...labelItems],
      { filter: { placeholder: t('panel.filter_or_label'), extra: newLabel } });
  });
  return add;
}

// ----------------------------------------------------------------------------
// The entity, thread or project `id` as a link shows it: its title and
// icon; null if it isn't in the vault.
export function linkTarget(id) {
  const doc = entityById(id);
  if (doc) return { title: doc.title, icon: docIcon(doc), date: doc.date };
  const thread = threads.get(id);
  if (thread) return { title: thread.title, icon: KIND_ICONS.thread.icon, date: parseDate(thread.date) };
  const project = projects.get(id);
  if (project) return { title: project.name, icon: KIND_ICONS.project.icon, date: undefined };
  return null;
}

// A link to `id` as a chip: an arrow for its direction (`incoming`: `id`
// links here; `pair`: a transfer's other half, `id` its account), its icon
// and title -- `label` instead of the title, for a transaction -- which select
// it (`onSelect` instead, a transaction's), and an x that calls `onRemove` (none
// without it). `key`, one of its own among the chips beside it, makes the
// focus keys: `id` alone doesn't, several transactions name one statement.
export function linkChip(id, { incoming = false, pair = false, label = null, key = null, onSelect = null, onRemove = null } = {}) {
  const target = linkTarget(id);
  const title = label ?? (target?.title || t('untitled'));
  const chip = accEl('span', 'chip chip--link');
  chip.title = pair ? t('panel.transfer_half')
    : incoming ? t('panel.linked_from', { title }) : t('panel.links_to', { title });
  const name = accEl('button', 'chip__name', title);
  name.type = 'button';
  if (key) name.dataset.focusKey = key;
  name.addEventListener('click', onSelect ?? (() => selectById(id)));
  const icon = iconEl(target?.icon ?? '');
  chip.append(pair ? '\u21c4' : incoming ? '\u2190' : '\u2192', icon, name);
  if (onRemove) chip.append(chipRemove(t('panel.unlink'), onRemove, key && `${key}:remove`));
  return chip;
}

// The other half of a transfer, `pair` (`pairOf`, model/bank.js), as a chip
// of its account that selects that half.
export function pairChip(pair) {
  return linkChip(pair.account?.id ?? null, {
    pair: true,
    label: pair.account?.title || t('untitled'),
    onSelect: () => selectTransaction(pair.statement.doc_id, pair.transaction.id),
  });
}

// ----------------------------------------------------------------------------
// A contact as a chip by its name: the vault's selects it on a click, an
// email is the tooltip.
export function contactChip(ref) {
  const { id, name, email } = parseContact(ref);
  if (id) return entityChip(id, name);
  const chip = accEl('span', 'chip', name);
  if (email) chip.title = email;
  return chip;
}

// ----------------------------------------------------------------------------
// The entity `id` as a chip titled `title`; a click selects it.
export function entityChip(id, title) {
  const chip = accEl('span', 'chip');
  const name = accEl('button', 'chip__name', title);
  name.type = 'button';
  name.addEventListener('click', () => selectById(id));
  chip.append(name);
  return chip;
}

// ----------------------------------------------------------------------------
// A task's tag: the warning icon, filled when the task is overdue -- the
// only emphasis the grid uses.
export function taskTag(doc) {
  const overdue = isOverdue(doc);
  return iconEl(overdue ? '#i-warning-filled' : '#i-warning', 'cal__event-icon');
}

// ----------------------------------------------------------------------------
export function dueTag(text) {
  return accEl('span', 'cal__event-icon', text);
}
