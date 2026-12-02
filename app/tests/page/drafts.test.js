import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { store } from '../../static/model/state.js';
import { currentDraft, draftBack, draftHtml, dropDraft, openDraft } from '../../static/model/drafts.js';

const project = id => ({ id, kind: 'project', title: id, project: {} });

test('a draft starts in the selected project, or in the one New here names', () => {
  vault(project('p'), project('q'));
  store.setState({ selected_project: 'q' });
  openDraft('task');
  equal(currentDraft().projects, ['q']);
  openDraft('task', { project: 'p' });
  equal(currentDraft().projects, ['p']);
  store.setState({ selected_project: null });
  openDraft('document');
  equal(currentDraft().projects, []);
  dropDraft();
});

test('a task made for an entry starts linked to it, in its projects, and goes back to it', () => {
  vault(project('p'), project('q'));
  store.setState({ selected_project: 'q' });
  openDraft('task', { linked_to: 'letter', projects: ['p'], back: 'letter', html: '<p>Pay it</p>' });
  equal(currentDraft().linked_to, 'letter');
  equal(currentDraft().projects, ['p']);
  equal(draftBack(), 'letter');
  equal(draftHtml(), '<p>Pay it</p>');
  openDraft('task');
  equal(currentDraft().linked_to, null);
  equal(currentDraft().projects, ['q']);
  equal(draftBack(), null);
  equal(draftHtml(), '');
  store.setState({ selected_project: null });
  dropDraft();
});
