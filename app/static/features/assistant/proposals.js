// The proposals under a reply (assistant.md#proposals): a row each with
// why, ticked at first; Apply makes the ticked ones' tasks as one step,
// and the x drops one. One is applied while the vault has an entity with
// its id: it offers Open then, and Apply waits until the vault is read.

import { newEl, titled } from '../../core/dom.js';
import { DAY_MONTH, WEEKDAY, parseDate } from '../../core/format.js';
import { newGroup, rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { entities } from '../../model/entities.js';
import { canRun } from '../../model/state.js';
import { docIcon, iconEl } from '../../ui/icons.js';
import { proposalRow } from '../../ui/proposal.js';
import { informUndoable } from '../../ui/statusbar.js';
import { selectDocument } from '../selection.js';

// the proposals the user unticked, this session's
const unticked = new Set();
// the conversations whose proposals are being applied
const applying = new Set();

const isOpen = proposal => !entities.has(proposal.id);
const isTicked = proposal => isOpen(proposal) && !unticked.has(proposal.id);

// Draw the `proposals` of a reply in `conversation` into `el`, unless it
// shows them as they are; `failed` is told what went wrong.
export function renderProposals(el, conversation, proposals, failed) {
  const waits = !canRun('apply_proposals');
  const shown = JSON.stringify([conversation, waits, applying.has(conversation), proposals.map(p => [p.id, isOpen(p)])]);
  if (el.shown === shown) return;
  el.shown = shown;
  const redraw = () => renderProposals(el, conversation, proposals, failed);
  const focused = el.contains(document.activeElement) ? document.activeElement.dataset.focusKey : null;

  const head = newEl('div', 'proposal-head');
  head.append(newEl('span', 'label', t('proposal.head')), newEl('span', 'meta', t('proposal.note')));
  const apply = newEl('button', 'btn btn--primary');
  apply.type = 'button';
  apply.dataset.focusKey = 'proposal:apply';
  if (waits) apply.title = t('vault.being_read');
  const updateApply = () => {
    const n = proposals.filter(isTicked).length;
    apply.textContent = n ? t('proposal.apply_n', { n }) : t('proposal.apply');
    apply.disabled = waits || !n || applying.has(conversation);
  };
  apply.addEventListener('click', () => applyTicked(conversation, proposals, redraw, failed));
  updateApply();

  const list = newEl('ul', 'proposal');
  list.append(...proposals.map(proposal => rowEl(conversation, proposal, updateApply, failed)));
  el.replaceChildren(head, list);
  if (proposals.some(isOpen)) {
    const foot = newEl('div', 'chat__actions');
    foot.append(apply);
    el.append(foot);
  }
  if (!focused) return;
  const keyed = [...el.querySelectorAll('[data-focus-key]')].find(one => one.dataset.focusKey === focused && !one.disabled);
  (keyed ?? el.querySelector('button:not(:disabled)'))?.focus({ preventScroll: true });
}

function rowEl(conversation, proposal, onTicked, failed) {
  const { id, title, why, task } = proposal;
  const open = isOpen(proposal);
  const busy = applying.has(conversation);
  const due = task.due ? parseDate(task.due) : null;
  const end = due ? [newEl('span', 'meta', t('timeline.due', { day: `${WEEKDAY.format(due)} ${DAY_MONTH.format(due)}` }))] : [];
  const button = newEl('button', 'tool', open ? '' : t('context.open'));
  button.type = 'button';
  button.dataset.focusKey = `proposal:${id}:end`;
  if (open) {
    titled(button, t('proposal.drop'));
    button.append(iconEl('#i-dismiss'));
    button.disabled = busy;
    button.addEventListener('click', () => {
      button.disabled = true;
      rpcCall('drop_proposal', { conversation, proposal: id }).catch(e => {
        button.disabled = false;
        failed(e.message);
      });
    });
  } else {
    button.addEventListener('click', () => selectDocument(id));
  }
  end.push(button);
  return proposalRow({
    key: `proposal:${id}`, icon: docIcon({ kind: 'task' }), title, why, end,
    ticked: !open || isTicked(proposal), disabled: busy || !open,
    onTick: ticked => {
      if (ticked) unticked.delete(id);
      else unticked.add(id);
      onTicked();
    },
  });
}

// Make the ticked ones' tasks, said with Undo. A failure stops there: what
// was made is there, and Apply again makes the rest.
async function applyTicked(conversation, proposals, redraw, failed) {
  const ticked = proposals.filter(isTicked);
  if (!ticked.length || applying.has(conversation)) return;
  const step = newGroup('proposals');
  applying.add(conversation);
  redraw();
  try {
    await rpcCall('apply_proposals', { conversation, proposals: ticked.map(p => p.id) }, { step });
    informUndoable(t('undo.apply_proposals', { n: ticked.length, title: ticked[0].title }), step);
  } catch (e) {
    failed(e.message);
  }
  applying.delete(conversation);
  redraw();
}
