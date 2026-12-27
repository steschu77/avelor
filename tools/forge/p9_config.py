"""The app configuration of the story (story.md §4) and the
second vault, Garage. Secrets are left out: the accounts show as needing a
reconnect, except Ollama, which needs none."""

from core import dump
from p1_structure import FAMILY_CAL, SCHOOL_CAL, WORK_CAL

README = """# Fake configuration for the forged vault

Account, folder-watch and vault settings files of the story in
`story.md` §4. All belong to the vault: copy the account files
(`google_*.yaml` and the AI providers' `*.yaml`) into
`data/forged/.avelor/accounts/`, the folder watches (`watch_*.yaml`) into
`data/forged/.avelor/watches/`, and `vault.yaml` into `data/forged/.avelor/`.
Only a `config.yaml` whose `vault` is `data/forged` goes into
`%LOCALAPPDATA%\\Avelor\\`, ideally a separate test profile.

The watches' folders are the story's. To try the December statement's
import, point the checking account's watch at the repository's
`data/statements`.

No tokens or API keys are included: the Google and cloud AI accounts show as
"needs reconnect" (Mistral as disconnected), and can't be connected, since
the addresses are fictional. Ollama works if one runs on this PC.
"""


def build(f):
    """(file name, text) pairs for the configuration folder."""
    ids, t = f.ids, f.t
    files = [('README.md', README)]

    def google(email, aid, scopes, calendars, connected, extra=None, last_sync=None):
        g = {'email': email, 'scopes': [{k: v} for k, v in scopes],
             'calendars': [{'id': i, 'name': n, 'color': c} for i, n, c in calendars],
             'connected': connected}
        if not calendars:
            del g['calendars']
        g.update(extra or {})
        data = {'id': ids[aid], 'google': g}
        if last_sync:
            data['last-sync'] = last_sync
        files.append((f'google_{email}.yaml', dump(data)))

    google('alex@example.com', 'acc:alex',
           [('email', 'full'), ('calendar', 'full'), ('contacts', 'read')],
           [('alex@example.com', 'Personal', '#3B82F6'), (FAMILY_CAL, 'Family', '#10B981'),
            (WORK_CAL, 'Work', '#8B5CF6')],
           t('2026-08-10 20:55'),
           {'fetch-email': {'filter': {'labels': ['House', 'Eleanor', 'Oma'],
                                       'from': ['pivot-movers.example', 'shadypines.example',
                                                'cogsworth-restoration.example', 'hanseflug.example'],
                                       'since': 'week', 'after': t('2026-12-25 00:00')},
                            'attachments': {'enabled': True, 'patterns': ['*.pdf'],
                                            'max-size': 10},
                            'auto-update': True, 'last-fetch': t('2027-01-01 21:05')}},
           last_sync=t('2027-01-01 21:10'))
    google('mustang67@example.net', 'acc:mustang', [('email', 'read')], [],
           t('2026-09-14 21:30'),
           {'fetch-email': {'filter': {'from': ['classicwheels.example'], 'words': 'Mustang',
                                       'since': 'custom', 'after': t('2026-09-15 00:00')},
                            'auto-update': False, 'last-fetch': t('2026-12-30 19:00')}},
           last_sync=t('2026-12-30 19:00'))
    google('lisa.yahnek@example.org', 'acc:lisa', [('calendar', 'read')],
           [(SCHOOL_CAL, 'Springfield Middle School — 8B', '#F59E0B')], t('2026-09-01 19:10'),
           last_sync=t('2027-01-01 21:10'))

    def ai(provider, name, block):
        files.append((name, dump({'id': ids['ai:' + provider], provider: block})))

    ai('anthropic', 'anthropic.yaml', {
        'offered': ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-4-5'],
        'spend-limit': 10, 'connected': t('2026-08-12 20:00')})
    ai('openai', 'openai.yaml', {
        'offered': ['gpt-6-sol', 'gpt-6-luna'], 'connected': t('2026-08-12 20:05')})
    ai('gemini', 'gemini.yaml', {
        'offered': ['gemini-3.8-flash'], 'connected': t('2026-09-05 12:40')})
    ai('ollama', 'ollama.yaml', {
        'address': 'http://localhost:11434', 'offered': ['qwen3'],
        'connected': t('2026-09-04 22:15')})
    ai('mistral', 'mistral.yaml', {
        'offered': ['mistral-small-latest'], 'connected': t('2026-08-12 20:10'),
        'disconnected': t('2026-09-12 21:00')})

    def model(provider, name):
        return {'account': ids['ai:' + provider], 'model': name}

    # The vault's settings: the assistant answers with Sonnet.
    files.append(('vault.yaml', dump({'chat-model': model('anthropic', 'claude-sonnet-5-5')})))

    def watch(key, name, kind, folder, patterns, when, label=None, collect=None, account=None,
              read=None, analysis=None, keep_original=False):
        w = {'type': kind}
        if label:
            w['name'] = label
        w['folder'] = folder
        w['patterns'] = patterns
        if collect:
            w['collect'] = collect
        if account:
            w['account'] = ids[account]
        if read:
            w['models'] = {'read': read}
        if analysis:
            w['analysis'] = analysis
        if keep_original:
            w['keep-original'] = True
        w['added'] = t(when)
        files.append((name, dump({'id': ids['watch:' + key], 'folder-watch': w})))

    # Gemini reads the scans; the analysis runs on this PC (Maya's rule).
    gemini = model('gemini', 'gemini-3.8-flash')
    medium = {'level': 'medium', 'model': model('ollama', 'qwen3')}
    watch('shoebox', 'watch_images.yaml', 'images', '%USERPROFILE%\\Pictures\\Shoebox',
          ['*.jpg', '*.jpeg', '*.png', '*.heic'], '2026-09-05 12:50', label='Shoebox',
          collect='together', read=gemini, analysis=medium, keep_original=True)
    watch('downloads', 'watch_pdf.yaml', 'pdf', '%USERPROFILE%\\Downloads', ['*.pdf'],
          '2026-08-21 19:30', label='Downloads', read=gemini, analysis=medium)
    # One Bank folder for both accounts: the patterns keep their files apart.
    watch('bank', 'watch_statements.yaml', 'statements', '%USERPROFILE%\\Documents\\Bank',
          ['statement_*.csv'], '2026-09-02 20:00', account='bnk:checking')
    watch('housefund', 'watch_statements_2.yaml', 'statements',
          '%USERPROFILE%\\Documents\\Bank', ['housefund_*.csv'], '2026-10-12 20:00',
          account='bnk:housefund')
    return files


def garage(g):
    """The second vault: Eleanor's manuals."""
    c = g.created()
    g.ent('doc:manual', 'Manuals', 'Shop manual notes — 289 V8', g.t('2016-01-10 10:00'), c,
          {'document': {'type': 'manual'}},
          '## 289 V8, 2-barrel\n\n- Firing order: 1-5-4-2-6-3-7-8\n- Oil: 5 quarts with '
          'filter, 10W-40\n- Idle: 600 rpm in gear\n\nNever trust a gasket you didn\'t install.')
    g.ent('doc:torque', 'Manuals', 'Torque specs', g.t('2016-01-12 10:00'), c,
          {'document': {'type': 'manual'}},
          '| Part | Torque |\n| --- | --- |\n| Cylinder heads | 65–72 ft-lb |\n'
          '| Intake manifold | 23–25 ft-lb |\n| Main bearings | 60–70 ft-lb |\n'
          '| Spark plugs | 15–20 ft-lb |\n| Wheel lugs | 70–115 ft-lb |')
    g.ent('doc:wiring', 'Manuals', 'Wiring notes', g.t('2018-03-03 10:00'), c,
          {'document': {'type': 'note'}},
          'The previous owner used speaker wire for the tail lights. All of it is gone now.\n\n'
          '- Green with red stripe: turn signal, left\n- Green with white stripe: turn signal, '
          'right\n- Black: ground (mostly)')
    g.ent('lst:suppliers', 'Lists', 'Parts suppliers', g.t('2016-02-01 10:00'), c,
          {'list': {'items': ['Mustang parts, Ohio (best for trim)',
                              'Salvage yard, Texas (the 289 block)',
                              'Upholstery shop, Michigan (the seats)',
                              'Gus (anything, eventually)']}}, fmt='yaml')
    g.ent('doc:log', '', 'Restoration log 2015–2026', g.t('2015-06-13 10:00'), c,
          {'document': {'type': 'log'}},
          '- 2015-06-13: Bought her. $1,967. It was a sign.\n- 2017-05-02: First start of the '
          'rebuilt 289. Cried.\n- 2019-08-20: Highland Green.\n- 2021-11-30: Seats are in.\n'
          '- 2026-10-10: Sold to Dom. Cried again.')
