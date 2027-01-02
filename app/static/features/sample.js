// The sample vault, "Alex's papers" (ui.md#the-sample): a made-up vault to
// look around in, a copy the user may change. The ways in (Help, Go to, the
// first screen's Just looking), the line under the vault's name that says what it is and
// leads out, and Start over, with its undo.

import { registerAction, runAction } from '../core/actions.js';
import { everyNewDay, timeNow } from '../core/clock.js';
import { $, newEl } from '../core/dom.js';
import { DAY_LONG_MONTH_YEAR } from '../core/format.js';
import { rpcCall } from '../core/rpc.js';
import { t } from '../core/text.js';
import { forgetPuzzles } from '../model/lessons.js';
import { savePrefs, showError, store } from '../model/state.js';
import { LOCAL_ZONE } from '../model/trip.js';
import { informActions } from '../ui/statusbar.js';
import { whenOpened } from './whose.js';
import { sendEdits } from './workspace/vault.js';

const noteEl = $('sample-note');
const inSample = () => store.getState().sample !== null;

function call(cmd, args) {
  sendEdits();
  return rpcCall(cmd, args).catch(e => showError(e.message));
}

// Its hours are this PC's: 7:00 in the story is 7:00 here.
function open() {
  call('open_sample', { zone: LOCAL_ZONE }).then(answer => {
    if (answer) store.setState({ me: answer.me });
  });
}

function startOver() {
  call('restart_sample', { zone: LOCAL_ZONE }).then(answer => {
    if (answer === undefined) return;
    savePrefs({ sample_trying: '' });
    forgetPuzzles();
    informActions(t('sample.restarted'), [{ label: t('undo.undo'), run: () => call('undo_restart_sample') }], true);
  });
}

// Back to the user's own vault, and then `then`, what was pressed in the
// sample to bring something in (`bringIn`).
function goBack(then) {
  call('leave_sample').then(answer => {
    if (answer && then) whenOpened(then);
  });
}

// ----------------------------------------------------------------------------
function renderNote() {
  const { sample } = store.getState();
  noteEl.hidden = !sample;
  if (!sample) return noteEl.replaceChildren();
  const out = newEl('button', 'btn', sample.back ? t('sample.back') : t('sample.own'));
  out.type = 'button';
  out.addEventListener('click', () => (sample.back ? goBack() : runAction('vault.new')));
  noteEl.replaceChildren(newEl('p', 'note', t('sample.note', { day: DAY_LONG_MONTH_YEAR.format(timeNow()) })), out);
}
store.subscribe(state => state.sample, renderNote);
everyNewDay(renderNote);

// ----------------------------------------------------------------------------
registerAction({
  id: 'sample.open', group: 'help', title: t('sample.name'), icon: '#i-library', also: t('sample.also'),
  when: () => !inSample(), run: open,
});
registerAction({
  id: 'sample.back', group: 'vault', title: t('sample.back'), icon: '#i-library',
  when: () => Boolean(store.getState().sample?.back), run: goBack,
});
registerAction({
  id: 'sample.restart', group: 'vault', title: t('sample.restart_go'), icon: '#i-arrow-undo',
  when: inSample, run: startOver,
});
