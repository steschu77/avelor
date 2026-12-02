"""The third-party notices: the licenses of what Avelor's exe is built from,
for Windows and Linux together (docs/development.md#notices).

Usage: python tools/notices.py          writes THIRD-PARTY-NOTICES.txt
       python tools/notices.py --check  fails if it isn't what it would write

The crates come from `cargo metadata` (Cargo.lock), for each platform:
those the app reaches along normal dependencies, without the proc-macros,
which run in the build only, and without the workspace's own. Of a crate's
licenses an OR offers, the first of PREFERRED is taken, MIT where it is
offered, as Avelor's own is; an AND takes each. A text is the crate's own
file for that license, else the one tools/notices/extra.json names for it;
a crate with neither, or a license not in MARKS, fails the script.
extra.json also lists what isn't a crate. The standard library only.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'THIRD-PARTY-NOTICES.txt'
EXTRA = ROOT / 'tools' / 'notices' / 'extra.json'
TARGETS = ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu']

PREFERRED = ['MIT', 'BSL-1.0', 'Zlib', 'Unicode-3.0', 'Apache-2.0']
# Words a license's text has, so a file of another license isn't taken.
MARKS = {
    'MIT': 'Permission is hereby granted',
    'Apache-2.0': 'Apache License',
    'BSL-1.0': 'Boost Software License',
    'Unicode-3.0': 'UNICODE LICENSE',
    'Zlib': "provided 'as-is'",
}
# A license's own file in a crate that has several.
FILES = {
    'MIT': ['LICENSE-MIT', 'license-mit'],
    'Apache-2.0': ['LICENSE-APACHE', 'license-apache-2.0'],
    'BSL-1.0': ['LICENSE-BOOST', 'LICENSE-BSL'],
    'Unicode-3.0': ['LICENSE-UNICODE'],
    'Zlib': ['LICENSE-ZLIB'],
}
# The file of a crate under one license only.
ONLY = ['LICENSE', 'LICENSE.md', 'LICENSE.txt', 'COPYING']
RULE = '-' * 72
HEAD = """Third-party notices

Avelor is built with these third-party components, each under its license;
Avelor's own is in LICENSE. Written by tools/notices.py from Cargo.lock
(docs/development.md#notices)."""


def metadata(target):
    run = subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', target],
                         cwd=ROOT, capture_output=True, check=True)
    return json.loads(run.stdout)


def shipped(meta):
    """The packages the app holds for the metadata's platform."""
    packages = {p['id']: p for p in meta['packages']}
    nodes = {n['id']: n for n in meta['resolve']['nodes']}
    own = set(meta['workspace_members'])
    is_macro = {i: any('proc-macro' in t['kind'] for t in p['targets']) for i, p in packages.items()}
    app = next(i for i in own if packages[i]['name'] == 'avelor')
    seen, todo = {app}, [app]
    while todo:
        for dep in nodes[todo.pop()]['deps']:
            normal = any(kind['kind'] is None for kind in dep['dep_kinds'])
            if normal and not is_macro[dep['pkg']] and dep['pkg'] not in seen:
                seen.add(dep['pkg'])
                todo.append(dep['pkg'])
    return [packages[i] for i in seen - own]


def picked(expression):
    """The licenses taken of an SPDX `expression`: one of each OR, each of an
    AND."""
    taken = []
    for part in re.split(r'\s+AND\s+', expression.strip()):
        offered = [x.strip() for x in re.split(r'\s+OR\s+|/', part.strip('() '))]
        known = [x for x in PREFERRED if x in offered]
        if not known:
            sys.exit(f'{expression}: none of {offered} is known (tools/notices.py, MARKS)')
        taken.append(known[0])
    return taken


def read(path):
    return path.read_text(encoding='utf-8').replace('\r\n', '\n').strip('\n')


def own_text(package, license, single, extra):
    """The text of `license` for `package`: its own file, else extra.json's."""
    folder = Path(package['manifest_path']).parent
    names = FILES[license] + (ONLY if single else [])
    path = next((folder / n for n in names if (folder / n).is_file()), None)
    if path is None and package['name'] in extra['crates']:
        path = EXTRA.parent / extra['crates'][package['name']]
    if path is None:
        sys.exit(f"{package['name']} {package['version']}: no text of {license}; "
                 'add it to tools/notices/ and name it in extra.json')
    text = read(path)
    if MARKS[license] not in text:
        sys.exit(f'{path}: not a text of {license}')
    return text


def notices():
    """The file's text: its head, then each text after the components that
    are under it."""
    extra = json.loads(EXTRA.read_text(encoding='utf-8'))
    found = {}  # (name, version) -> (the line naming it, its texts)
    for target in TARGETS:
        for package in shipped(metadata(target)):
            key = (package['name'], package['version'])
            if key not in found:
                licenses = picked(package['license'] or '')
                single = len(licenses) == 1 and ' ' not in package['license']
                texts = tuple(own_text(package, x, single, extra) for x in licenses)
                found[key] = (f"{key[0]} {key[1]}, {' AND '.join(licenses)}", texts)
    for item in extra['components']:
        found[(item['name'], '')] = (f"{item['name']} ({item['note']}), {item['license']}", (read(ROOT / item['text']),))

    groups = {}  # the texts, in the order first met -> the lines naming their components
    for key in sorted(found, key=lambda k: (k[0].lower(), k[1])):
        line, texts = found[key]
        groups.setdefault(texts, []).append(line)
    out = [HEAD]
    for texts, lines in groups.items():
        out += ['', RULE, *lines, RULE, '', '\n\n'.join(texts)]
    return '\n'.join(out) + '\n'


def main(args):
    if args not in ([], ['--check']):
        sys.exit(__doc__)
    now = notices()
    if args == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != now:
            sys.exit(f'{OUT.name} is out of date: run python tools/notices.py')
        return
    OUT.write_text(now, encoding='utf-8', newline='\n')


if __name__ == '__main__':
    main(sys.argv[1:])
