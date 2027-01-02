"""Generate the forged vault of story.md (§7).

    python tools/forge/forge.py [data] [--tz America/Chicago] [--shift-days N] [--fixtures] [--dry-run]
    python tools/forge/forge.py --sample app/sample

Writes <data>/forged (the vault), <data>/forged-edge (the edge cases, an
overlay), <data>/forged-garage (the second vault) and <data>/forged-config
(account, watch and vault settings files, without secrets, for the vault's
`.avelor/`), and with --fixtures <data>/fixtures, the tests' (`fixtures`);
<data> is the repository's `data` folder unless given. Each folder's
contents are replaced. Ids are stable across runs; --shift-days moves every
date (day 0 is 2027-01-02), --tz sets the zone the story's wall times are
in. --sample writes the vault alone into its folder, as the app carries it:
its times without a zone (`Forge`). Needs Python 3 and PyYAML.

The content is split by kind: p1 structure (topics, threads, calendars),
p2 events, p3 mail, p4 scans, p5 other documents, p6 tasks, contacts,
records and lists, p7 money, p8 conversations, p9 configuration and the
second vault; core.py holds ids, dates, filenames and the YAML layout,
pdf.py writes the files some documents stand for.
"""

import argparse
import os
import shutil
import stat
import sys

import yaml

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from core import Forge  # noqa: E402
import p1_structure, p2_events, p3_mail, p4_scans, p5_docs, p6_people, p7_money, p8_chats  # noqa
import p9_config  # noqa: E402

PARTS = [p1_structure, p2_events, p3_mail, p4_scans, p5_docs, p6_people, p7_money, p8_chats]

# The edge cases of story.md §5.11 that break the rules of
# vault.md on purpose. They go to forged-edge, an overlay copied over
# the vault for a demo, so that data/forged itself stays valid (av-vault's
# `the_forged_vault_loads` checks it, once forged, as CI does).
EDGE = {'README.md', "Recipes/Oma's Lebkuchen.md", 'Documents/Thanksgiving menu.md',
        'Documents/Resignation letter - Copy.md', 'Inbox/untitled.md',
        'Inbox/packing list (2).md', 'Inbox/lisa_room_demands.md'}

OVERLAY = """Edge cases for the forged vault (story.md, 5.11).

Copy everything in this folder (except this file) over data/forged, or over
a copy of it, to show how the app handles files that break the vault's
rules: the Inbox (no ids), hand-named files, rename: false, a duplicate id,
broken frontmatter, and an unreadable YAML topic. data/forged itself stays
valid for the po-vault tests.
"""


def is_edge(path):
    return path in EDGE


def check(path, text):
    """Every file must parse, except the two broken on purpose."""
    if isinstance(text, bytes):
        return True
    try:
        if path.endswith('.yaml'):
            yaml.safe_load(text)
        elif text.startswith('---'):
            yaml.safe_load(text.replace('\r\n', '\n').split('\n---', 1)[0][4:])
        return True
    except yaml.YAMLError:
        return False


def write(root, files):
    def unlock(func, p, _):
        os.chmod(p, stat.S_IWRITE)
        func(p)

    # Empty the folder but keep it: it may be a shell's or Explorer's current folder.
    if os.path.isdir(root):
        for name in os.listdir(root):
            path = os.path.join(root, name)
            if os.path.isdir(path):
                shutil.rmtree(path, onerror=unlock)
            else:
                os.chmod(path, stat.S_IWRITE)
                os.remove(path)
    for rel, text, opts in files:
        path = os.path.join(root, *rel.split('/'))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'wb') as out:
            out.write(text if isinstance(text, bytes) else text.encode('utf-8'))
        if opts.get('readonly'):
            os.chmod(path, stat.S_IREAD)


# The tests' fixtures (<data>/fixtures): a few of the vault's files, so that
# `cargo test` needs no forged vault. `thread`: the thread "ID Card Renewal",
# its members, the conversation about it and what they link to (av-vault's
# `forged_vault_loads_with_multi_roles`); `accounts`: the bank accounts,
# their statements and recurring payments (av-vault's and the bank's tests
# of recurring payments).
THREAD, CONVERSATION = 'ID Card Renewal', 'Preparing the ID card appointment'


def meta(path, text):
    """A file's YAML: a .yaml file's, a markdown file's front matter."""
    if isinstance(text, bytes):
        return {}
    if path.endswith('.yaml'):
        return yaml.safe_load(text) or {}
    if text.startswith('---'):
        return yaml.safe_load(text.split('\n---', 1)[0][4:]) or {}
    return {}


def fixtures(vault):
    metas = {p: meta(p, text) for p, text, _ in vault}
    by_id = {m['avelor']['id']: p for p, m in metas.items() if m.get('avelor')}
    thread = next(p for p, m in metas.items() if 'thread' in m and m.get('title') == THREAD)
    tid = metas[thread]['avelor']['id']
    picked = {thread}
    picked |= {p for p, m in metas.items() if tid in ((m.get('message') or {}).get('threads') or '')}
    picked |= {p for p, m in metas.items() if 'conversation' in m and m.get('title') == CONVERSATION}
    todo = list(picked)
    while todo:
        links = metas[todo.pop()].get('linked-to')
        for to in [links] if isinstance(links, str) else links or []:
            p = by_id.get(to)
            if p and p not in picked:
                picked.add(p)
                todo.append(p)
    accounts = {p for p in metas if p.startswith('Accounts/')}
    return [x for x in vault if x[0] in picked], [x for x in vault if x[0] in accounts]


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser()
    ap.add_argument('data', nargs='?', default=os.path.join(here, '..', '..', 'data'))
    ap.add_argument('--tz', default='America/Chicago')
    ap.add_argument('--shift-days', type=int, default=0)
    ap.add_argument('--fixtures', action='store_true')
    ap.add_argument('--dry-run', action='store_true')
    ap.add_argument('--sample', metavar='FOLDER')
    args = ap.parse_args()

    f = Forge(args.tz, args.shift_days, sample=bool(args.sample))
    for part in PARTS:
        part.build(f)
    files = f.files()
    vault = [x for x in files if not is_edge(x[0])]
    edge = [x for x in files if is_edge(x[0])]

    # Lisa's edit of Pickles' topic, a colon too many: unreadable on purpose.
    path, text, _ = next(x for x in vault if '.pickles.' in x[0])
    edge.append((path, text.replace('title: Pickles\n', 'title: Pickles: the goodest boy\n'), {}))
    edge.append(('OVERLAY.txt', OVERLAY, {}))

    broken = [p for p, text, _ in vault if not check(p, text)]
    if broken:
        sys.exit(f'vault files that do not parse: {broken}')
    broken = sorted(p for p, text, _ in edge if not check(p, text))
    if len(broken) != 2 or 'Documents/Thanksgiving menu.md' not in broken:
        sys.exit(f'unexpected parse results in the overlay: {broken}')

    g = Forge(args.tz, args.shift_days)
    p9_config.garage(g)
    config = [(name, text, {}) for name, text in p9_config.build(f)]

    names = [p for p, _, _ in vault]
    dupes = {n for n in names if names.count(n) > 1}
    if dupes:
        sys.exit(f'duplicate paths: {dupes}')

    if args.sample:
        write(args.sample, [(path, text, {}) for path, text, _ in vault])
        print(f'sample: {len(vault)} files')
        return

    print(f'vault: {len(vault)} files, edge overlay: {len(edge)}, garage: {len(g.files())}, '
          f'config: {len(config)}')
    if args.dry_run:
        for p in sorted(names):
            print(' ', p)
        return
    write(os.path.join(args.data, 'forged'), vault)
    write(os.path.join(args.data, 'forged-edge'), edge)
    write(os.path.join(args.data, 'forged-garage'), g.files())
    write(os.path.join(args.data, 'forged-config'), config)
    if args.fixtures:
        thread, accounts = fixtures(vault)
        write(os.path.join(args.data, 'fixtures', 'thread'), thread)
        write(os.path.join(args.data, 'fixtures', 'accounts'), accounts)
        print(f'fixtures: thread {len(thread)}, accounts {len(accounts)}')


if __name__ == '__main__':
    main()
