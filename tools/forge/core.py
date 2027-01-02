"""Core of the fake-vault generator (story.md): ids, dates,
filenames and the envelope, written the way po-vault writes them."""

import datetime as dt
import hashlib
import random
import re
from zoneinfo import ZoneInfo

import yaml

UTC = dt.timezone.utc
ROLE_ORDER = ['topic', 'thread', 'calendar', 'bank-account', 'document', 'message',
              'statement', 'recurring-payment', 'event', 'task', 'contact', 'id-documents',
              'record', 'list', 'email', 'conversation', 'bill']
TYPE_RULES = [('topic', 'tpc'), ('calendar', 'cal'), ('thread', 'thd'),
              ('bank-account', 'bnk'), ('contact', 'cnt'), ('event', 'evt'), ('task', 'tsk'),
              ('list', 'lst'), ('email', 'eml'), ('conversation', 'cvn'),
              ('statement', 'txs'), ('record', 'rec'), ('document', 'doc'),
              ('recurring-payment', 'rcp'), ('message', 'msg')]
FOLD = {'ä': 'ae', 'æ': 'ae', 'ö': 'oe', 'ø': 'oe', 'œ': 'oe', 'ü': 'ue', 'ß': 'ss',
        **dict.fromkeys('àáâãåā', 'a'), **dict.fromkeys('çćč', 'c'),
        **dict.fromkeys('èéêëēę', 'e'), **dict.fromkeys('ìíîï', 'i'),
        **dict.fromkeys('ñń', 'n'), **dict.fromkeys('òóôõ', 'o'), **dict.fromkeys('ùúû', 'u'),
        **dict.fromkeys('ýÿ', 'y'), **dict.fromkeys('šś', 's'), **dict.fromkeys('žźż', 'z'),
        'ł': 'l'}


# ----------------------------------------------------------------------------
class Dumper(yaml.SafeDumper):
    """serde_yaml_ng's look: block style, ISO dates as plain scalars,
    multi-line strings as literal blocks."""


Dumper.yaml_implicit_resolvers = {
    k: [r for r in v if r[0] != 'tag:yaml.org,2002:timestamp']
    for k, v in yaml.SafeDumper.yaml_implicit_resolvers.items()}


def _str(dumper, s):
    style = '|' if '\n' in s else None
    return dumper.represent_scalar('tag:yaml.org,2002:str', s, style=style)


Dumper.add_representer(str, _str)


def dump(data):
    return yaml.dump(data, Dumper=Dumper, sort_keys=False, allow_unicode=True,
                     default_flow_style=False, width=4096)


# ----------------------------------------------------------------------------
def own(eid, source, **flags):
    """The keys that end a frontmatter: its source, and Avelor's own block."""
    name, payload = source
    flags = {k: v for k, v in flags.items() if v is not None}
    return {'via': {name: payload} if payload else name, 'avelor': {'id': eid, **flags}}


SHORTENED = [('topics',), ('message', 'threads'), ('contact', 'email'), ('contact', 'phone'),
             ('contact', 'address'), ('list', 'items'), ('email', 'to'), ('email', 'cc'),
             ('email', 'bcc')]


def shortened(fields):
    """The lists written as their one item, as envelope.rs `shorten` does."""
    for *way, key in SHORTENED:
        place = fields
        for k in way:
            place = place.get(k) or {}
        if len(place.get(key) or []) == 1 and isinstance(place[key], list):
            place[key] = place[key][0]
    return fields


# ----------------------------------------------------------------------------
def slug(title):
    """filename.rs `slug`: lowercase, folded, runs of other characters to
    one '-', at most 20 characters."""
    out, dash = '', False
    for c in title.lower():
        f = c if c.isascii() and c.isalnum() else FOLD.get(c, '')
        if not f:
            dash = bool(out)
            continue
        for ch in f:
            if len(out) == 20:
                break
            if dash:
                out += '-'
                dash = False
                if len(out) == 20:
                    break
            out += ch
    return out.rstrip('-') or 'untitled'


def folder_name(title):
    """filename.rs `folder_name`."""
    name = ''.join('-' if c in '<>:"/\\|?*' or ord(c) < 32 else c for c in title.strip())
    name = name.rstrip('. ')
    return name if name.strip('-. ') else slug(title)


def type_id(roles):
    for role, tid in TYPE_RULES:
        if role in roles:
            return tid
    return None


# ----------------------------------------------------------------------------
class Ref:
    """A reference to another entity's id, resolved when writing."""

    def __init__(self, key):
        self.key = key


class ItemLink(Ref):
    """A reference in a field that may hold a text too, as `@<id>`: a record's
    to any item, its key saying what it is."""


class ContactLink(ItemLink):
    """A ContactRef to a contact of the vault."""


class Forge:
    def __init__(self, tz='America/Chicago', shift_days=0, day0=dt.date(2027, 1, 2), sample=False):
        """sample: for the app's copy, which sets the story's wall times into the
        zone of the PC it is opened on. They are written without one, and the
        story's zone, where an event names it (`zone`), as `local`."""
        self.tz = ZoneInfo(tz)
        self.sample = sample
        self.zone = 'local' if sample else tz
        self.shift = dt.timedelta(days=shift_days)
        self.day0 = day0 + self.shift
        self.ids = {}
        self.entities = []   # dicts: key, folder, fields, body, fmt, opts
        self.raw = []        # (relative path, text, opts): files written as given

    # -- dates ---------------------------------------------------------------
    def local(self, s, tz=None):
        """'2026-09-21 09:15[:ss]', story-local -> aware datetime (shifted)."""
        naive = dt.datetime.fromisoformat(s) + self.shift
        return naive.replace(tzinfo=self.tz if tz in (None, self.zone) else ZoneInfo(tz))

    def t(self, s, tz=None):
        when = self.local(s, tz)
        if self.sample and tz in (None, self.zone):
            return when.strftime('%Y-%m-%dT%H:%M:%S')
        return when.astimezone(UTC).strftime('%Y-%m-%dT%H:%M:%SZ')

    def d(self, s):
        return (dt.date.fromisoformat(s) + self.shift).isoformat()

    def rfc(self, s):
        """RFC 5545 local date-time: 20261126T163000."""
        return (dt.datetime.fromisoformat(s) + self.shift).strftime('%Y%m%dT%H%M%S')

    def parse(self, value):
        """What `t` or `d` gave, in UTC."""
        if len(value) == 10:
            return dt.datetime.fromisoformat(value).replace(tzinfo=UTC)
        when = dt.datetime.fromisoformat(value.replace('Z', '+00:00'))
        return when if when.tzinfo else when.replace(tzinfo=self.tz).astimezone(UTC)

    # -- ids -----------------------------------------------------------------
    def rng(self, key):
        return random.Random(hashlib.sha256(key.encode()).digest())

    def new_id(self, key, when):
        """A UUIDv7 for `key` at `when` (a 'Z' string): the same on every run."""
        if key in self.ids:
            raise ValueError(f'duplicate key {key}')
        ms = int(self.parse(when).timestamp() * 1000)
        r = self.rng('id:' + key)
        hi = ms << 16 | 0x7000 | r.getrandbits(12)
        lo = 0b10 << 62 | r.getrandbits(62)
        h = f'{hi:016x}{lo:016x}'
        self.ids[key] = f'{h[:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:]}'
        return self.ids[key]

    def fixed_id(self, key, value):
        self.ids[key] = value
        return value

    def id_time(self, date):
        """Ids carry the creation time: never later than day 0."""
        if date is None:
            return self.t(f'{self.day0 - self.shift} 12:00')
        cap = self.parse(self.t(f'{self.day0 - self.shift} 12:00'))
        return min(self.parse(date), cap).strftime('%Y-%m-%dT%H:%M:%SZ')

    def sub_id(self, key, when):
        """An id inside an entity (a transaction, a message)."""
        return self.new_id(key, self.id_time(when))

    # -- entities ------------------------------------------------------------
    def ent(self, key, folder, title, date, source, roles, body=None, fmt='md',
            topics=(), tags=(), linked=None, attached=None, starred=None, archived=None, rename=None,
            classification=None, extra=None, id=None, id_at=None, filename=None, original=None, **opts):
        """original: the file a document stands for, as (its name, its bytes);
        attached: the email it came with."""
        eid = self.fixed_id(key, id) if id else self.new_id(key, id_at or self.id_time(date))
        fields = {}
        if title is not None:
            fields['title'] = title
        if date is not None:
            fields['date'] = date
        if tags:
            fields['tags'] = list(tags)
        if topics:
            fields['topics'] = [Ref(p) for p in topics]
        if linked:
            fields['linked-to'] = Ref(linked)
        if attached:
            roles['document']['attached-to'] = Ref(attached)
        for role in ROLE_ORDER:
            if role in roles:
                fields[role] = roles[role]
        for k in sorted(extra or {}):
            fields[k] = extra[k]
        fields.update(own(eid, source, classification=classification, rename=rename,
                          starred=starred or None, archived=archived or None))
        unknown = set(roles) - set(ROLE_ORDER)
        if unknown:
            raise ValueError(f'{key}: unknown roles {unknown}')
        self.entities.append(dict(key=key, folder=folder, fields=fields, body=body,
                                  fmt=fmt, roles=roles, filename=filename,
                                  original=original, opts=opts))
        return eid

    def raw_file(self, path, text, **opts):
        self.raw.append((path, text, opts))

    # -- writing -------------------------------------------------------------
    def resolve(self, value):
        if isinstance(value, Ref):
            if value.key not in self.ids:
                raise KeyError(f'unresolved reference {value.key}')
            prefix = '@' if isinstance(value, ItemLink) else ''
            return prefix + self.ids[value.key]
        if isinstance(value, dict):
            return {k: self.resolve(v) for k, v in value.items()}
        if isinstance(value, (list, tuple)):
            return [self.resolve(v) for v in value]
        if isinstance(value, str):
            return self.resolve_text(value)
        return value

    def filename(self, e):
        if e['filename']:
            return e['filename']
        f = e['fields']
        date = f.get('date')
        prefix = self.parse(date).strftime('%Y%m%dT%H%M') if date else '00000000T0000'
        tid = type_id(e['roles']) or ('doc' if e['fmt'] == 'md' else 'rec')
        ext = 'md' if e['fmt'] == 'md' else 'yaml'
        file = (e['original'] or ('',))[0].rsplit('.', 1)[0]
        title = f.get('title') or e['roles'].get('email', {}).get('subject') or file
        return f"{prefix}.{slug(title)}.{f['avelor']['id'][-4:]}.{tid}.{ext}"

    def render(self, e):
        text = dump(shortened(self.resolve(e['fields'])))
        if e['fmt'] == 'md':
            body = self.resolve_text(e['body'] or '')
            if body and not body.endswith('\n'):
                body += '\n'
            return f'---\n{text}---\n{body}'
        return text

    def files(self):
        """(relative path, text, opts) for every file."""
        out = []
        for e in self.entities:
            folder = f"{e['folder']}/" if e['folder'] else ''
            name = self.filename(e)
            if e['original']:
                came_as, data = e['original']
                file = name.rsplit('.', 1)[0] + '.' + came_as.rsplit('.', 1)[1].lower()
                e['fields']['document']['original'] = {
                    'file': file, 'name': came_as, 'size': len(data)}
                out.append((folder + file, data, {}))
            out.append((folder + name, self.render(e), e['opts']))
        for path, text, opts in self.raw:
            out.append((path, self.resolve_text(text), opts))
        return out

    def resolve_text(self, text):
        """A text may name an id as {{key}}, as the `id:` links in it do."""
        return re.sub(r'\{\{([^}]+)\}\}', lambda m: self.ids[m.group(1)], text)

    # -- common shapes -------------------------------------------------------
    @staticmethod
    def created():
        return ('created', {})

    @staticmethod
    def ai():
        return ('ai', {})

    @staticmethod
    def imported(origin, watch=None):
        """A file imported, from the folder watch keyed `watch` if given."""
        payload = {'watch': Ref(watch)} if watch else {}
        payload['origin'] = origin
        return ('import', payload)

    @staticmethod
    def web(url):
        return ('web', {'url': url})

    def scan(self, watch, origin):
        payload = {}
        if watch:
            payload['watch'] = Ref(watch)
        payload['origin'] = origin[0] if len(origin) == 1 else list(origin)
        return ('scan', payload)

    def remote(self, account, *props):
        return ('remote', {'account': Ref(account), 'remote': [dict([p]) for p in props]})

    def google_event_id(self, key):
        r = self.rng('gev:' + key)
        return ''.join(r.choice('0123456789abcdefghijklmnopqrstuv') for _ in range(26))

    def etag(self, key):
        r = self.rng('etag:' + key)
        return f'"3{r.randrange(10**15, 10**16)}"'

    def gmail_id(self, key, when):
        ms = int(self.parse(when).timestamp() * 1000)
        return f'{ms:011x}{self.rng("gm:" + key).getrandbits(20):05x}'

    def message_id(self, key, when, domain):
        stamp = self.parse(when).strftime('%Y%m%d%H%M%S')
        return f'<{stamp}.{self.rng("mid:" + key).getrandbits(16):04x}@{domain}>'
