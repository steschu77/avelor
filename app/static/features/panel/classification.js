// Which models may read an entity (vault.md#metadata): its own
// classification, else the stricter of its kind's (a bank account, a
// statement: masked) and the vault's. The card's menu offers it
// (features/panel/card-menu.js), and its details show it where its own
// differs from that (features/panel/details.js).

import { t } from '../../core/text.js';
import { vaultSettings } from '../../model/entities.js';
import { setFieldsLocal } from '../../model/structure.js';
import { CLASSIFICATIONS } from '../workspace/models.js';

// `doc`'s classification: `own` (null: none), `fallback` (what it has
// without one), `byKind` (whether that is its kind's), a value's `name`
// and what it `means`, and `choices`, the items of a menu that sets its
// own: none, then each, the one it has checked.
export function classificationOf(doc) {
  const own = doc.classification ?? null;
  const vault = vaultSettings().classification ?? 'open';
  const rank = value => (i => (i < 0 ? CLASSIFICATIONS.length : i))(CLASSIFICATIONS.findIndex(([v]) => v === value));
  const byKind = !!(doc['bank-account'] || doc.statement) && rank('masked') > rank(vault);
  const fallback = byKind ? 'masked' : vault;
  const name = value => CLASSIFICATIONS.find(([v]) => v === value)?.[1] ?? value;
  const means = value => CLASSIFICATIONS.find(([v]) => v === value)?.[2] ?? '';
  const set = value => {
    if (value !== own) setFieldsLocal(doc.doc_id, { classification: value });
  };
  const choices = [
    { label: byKind ? t('class.type_s', { name: name(fallback) }) : t('class.vault_s', { name: name(fallback) }), checked: !own, run: () => set(null) },
    ...CLASSIFICATIONS.map(([value, label, what]) => ({ label, desc: what, checked: own === value, run: () => set(value) })),
  ];
  return { own, fallback, byKind, name, means, choices };
}
