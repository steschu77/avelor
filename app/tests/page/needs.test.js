import { equal, test } from './harness.js';
import { canRun, store } from '../../static/model/state.js';

test('a command waits for the vault it needs', () => {
  store.setState({ needs: { vault: ['search'], indexed: ['set_me'] } });
  const now = vault_state => {
    store.setState({ vault_state });
    return ['about', 'search', 'set_me'].map(canRun);
  };
  equal(now('none'), [true, false, false]);
  equal(now('indexing'), [true, true, false]);
  equal(now('open'), [true, true, true]);
});
