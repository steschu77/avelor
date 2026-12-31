import { equal, posted, test } from './harness.js';
import { later } from './clock.js';
import { editorRoots, forgetDocuments, isDirty, onEdited, onFilesChanged, onTicked, reportEditing, trySave } from '../../static/model/documents.js';
import { store } from '../../static/model/state.js';
import { entity, vault } from './vault.js';

globalThis.Node = { ELEMENT_NODE: 1, TEXT_NODE: 3 };
globalThis.requestAnimationFrame = run => setImmediate(run);

// The editor of `doc_id`, with a paragraph of `text`.
function editor(doc_id, text) {
  forgetDocuments();
  posted.length = 0;
  const p = { nodeType: 1, tagName: 'P', childNodes: [{ nodeType: 3, data: text }] };
  editorRoots.set(doc_id, { childNodes: [p], getAttribute: () => 'true' });
}

const saves = () => posted.filter(m => m.cmd === 'save_doc_content');

// The host answers the latest save.
async function answer(reply) {
  globalThis.host.receive(JSON.stringify({ re: saves().at(-1).id, ...reply }));
  await new Promise(setImmediate);
}

const FAILED = { err: { code: 'io', message: 'not saved' } };

test('an edit is saved once the typing pauses', async () => {
  editor('a', 'typed');
  onEdited('a');
  later(750);
  equal(saves().length, 0);
  later(500);
  equal(saves().map(m => m.args.markdown), ['typed\n']);
  await answer({ ok: { source: 'typed\n', html: '<p>typed</p>' } });
  equal(isDirty('a'), false);
  later(10000);
  equal(saves().length, 1);
});

test('typing that goes on is saved at the latest 4 s after its first edit', () => {
  editor('a', 'typed');
  for (let i = 0; i < 4; i++) {
    onEdited('a');
    later(600);
  }
  equal(saves().length, 0);
  onEdited('a');
  later(1600);
  equal(saves().length, 1);
});

test('a failed save is tried again, without an edit, until it goes through', async () => {
  editor('a', 'typed');
  onEdited('a');
  later(1250);
  await answer(FAILED);
  equal([isDirty('a'), store.getState().notices.length], [true, 1]);
  later(3000);
  equal(saves().length, 1);
  later(1250);
  equal(saves().length, 2);
  await answer(FAILED);
  later(4250);
  equal(saves().length, 3);
  await answer({ ok: { source: 'typed\n', html: '<p>typed</p>' } });
  later(10000);
  equal([isDirty('a'), saves().length], [false, 3]);
});

test('a save that fails on leaving edit mode is tried again too', async () => {
  editor('a', 'typed');
  trySave('a');
  await answer(FAILED);
  later(4250);
  equal(saves().length, 2);
});

test('a box ticked while reading is saved at once, each a step of its own', () => {
  editor('a', 'typed');
  onTicked('a');
  onTicked('a');
  const steps = saves().map(m => m.step);
  equal([steps.length, new Set(steps).size, steps.includes(undefined)], [2, 2, false]);
  later(10000);
  equal(saves().length, 2);
});

// ----------------------------------------------------------------------------
const filesChanged = ids => onFilesChanged({ ids });
const rebuilds = () => store.getState().cards_rev;

test('a file changed outside rebuilds the panel only if it shows it', () => {
  vault(entity({ id: 'a' }), entity({ id: 'b' }));
  forgetDocuments();
  store.setState({ selected_entity: 'a', selected_thread: null, selected_lens: 'documents' });
  const before = rebuilds();
  filesChanged(['b']);
  equal(rebuilds(), before);
  filesChanged(['b', 'a']);
  equal(rebuilds(), before + 1);
});

test("a project's description is looked at as well, but not once it is gone", () => {
  vault({ id: 'p', kind: 'project', title: 'Move' });
  editor('p', '');
  filesChanged(['p', 'q']);
  const asked = () => posted.filter(m => m.cmd === 'check_files').map(m => m.args.ids);
  equal(asked(), [['p']]);
  vault();
  filesChanged(['p']);
  equal(asked(), [['p']]);
});

test('the panel is not rebuilt under an edit, but once it ends', async () => {
  vault(entity({ id: 'a' }));
  editor('a', '');
  store.setState({ selected_entity: 'a', selected_thread: null, selected_lens: 'documents' });
  reportEditing();
  const before = rebuilds();
  filesChanged(['a']);
  equal(posted.filter(m => m.cmd === 'check_files').map(m => m.args.ids), [['a']]);
  equal(rebuilds(), before);
  editorRoots.get('a').getAttribute = () => 'false';
  reportEditing();
  await new Promise(resolve => setTimeout(resolve, 5));
  equal(rebuilds(), before + 1);
});
