"""Write a statement of the forged vault as a comdirect CSV export.

    python tools/forge/comdirect.py <statement.json> [<out.csv>]

The JSON (data/statements/statement_2026-12.json) lists the transactions
bank-neutrally, in the story's wall times; the CSV goes next to it unless
given. The layout is that of comdirect's "Umsätze Girokonto" export as of
2026-10: Windows-1252, CRLF, a blank first line, quoted cells each followed
by `;`, German dates and amounts, open card payments first, then the
bookings newest first. "Neuer Kontostand" counts only the booked rows.

The Buchungstext copies the bank's quirks:
- transfers and direct debits: the sender's purpose (at most 140
  characters) is cut into 35-character lines joined by a space, so words
  split ("Pri meVideo") and a line ending in a space leaves two;
- an outgoing transfer: the recipient's name runs into "Kto/IBAN:";
- a booked card payment or cash withdrawal: merchant, city and country cut
  to one 35-character line, then the card's time, sequence number (KFN) and
  expiry (VJ);
- an open card payment: merchant>city cut to 25 characters in fixed-width
  fields, the account number in place of an IBAN, no Ref;
- the card fee has no Auftraggeber, so its cell starts with a space.
Refs are hashed from each transaction, so every run writes the same file.
"""

import hashlib
import json
import os
import sys
from datetime import date

VORGANG = {'direct-debit': 'Lastschrift / Belastung', 'card': 'Lastschrift / Belastung',
           'transfer-in': 'Übertrag / Überweisung', 'transfer-out': 'Übertrag / Überweisung',
           'atm': 'Auszahlung GAA', 'fee': 'Kontoführungsentgelt'}
REF_CHARS = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ'


def money(x):
    s = f'{abs(x):,.2f}'.replace(',', ' ').replace('.', ',').replace(' ', '.')
    return ('-' if x < 0 else '') + s


def day(iso):
    return date.fromisoformat(iso).strftime('%d.%m.%Y')


def lines35(text):
    assert len(text) <= 140, text
    return ' '.join(text[i:i + 35] for i in range(0, len(text), 35))


def ref(tx):
    h = hashlib.sha256(json.dumps(tx, sort_keys=True).encode()).digest()
    code = ''.join(REF_CHARS[b % 36] for b in h[:16])
    # The real exports' Refs end in 3 to 6 digits, mostly 5.
    digits = str(int.from_bytes(h[16:24], 'big'))[:(4, 5, 5, 5, 6)[h[24] % 5]]
    return f'{code}/{digits}'


def text(tx, account):
    card = account['card']
    vj = card['expires'][2:4] + card['expires'][5:7]
    kind = tx['kind']
    if tx['status'] == 'pending':
        place = f"{tx['merchant']}>{tx['city']}"[:25]
        digits = account['number'].replace('-', '')
        return (f"Kto/IBAN: {digits}  Buchungstext: {place:<25} {tx['country']}        "
                f"{tx['time']}                 ")
    if kind == 'card':
        line = f"{tx['merchant']}//{tx['city']}/{tx['country']}"[:35]
        body = f"{line} {tx['time']} KFN {card['sequence']} VJ {vj}"
    elif kind == 'atm':
        line = f"{tx['merchant']}/{tx['city']}/{tx['country']}"[:35]
        body = f"{line} {tx['time']} KFN {card['sequence']} VJ {vj} Bargeldauszahlung"
    elif kind == 'fee':
        return f" Buchungstext: {tx['purpose']} Ref. {ref(tx)}"
    else:
        body = lines35(tx['purpose'])
    if kind == 'transfer-out':
        return (f"Empfänger: {tx['party']}Kto/IBAN: {tx['account']} BLZ/BIC: {tx['bic']}  "
                f"Buchungstext: {body} Ref. {ref(tx)}")
    return f"Auftraggeber: {tx['party']} Buchungstext: {body} Ref. {ref(tx)}"


def row(tx, account):
    if tx['status'] == 'pending':
        cells = ['offen', '--', 'Kartenverfügung']
    else:
        cells = [day(tx['booked']), day(tx['value']), VORGANG[tx['kind']]]
    cells += [text(tx, account), money(tx['amount'])]
    assert not any('"' in c for c in cells), cells
    return ''.join(f'"{c}";' for c in cells)


def render(data):
    account, st, txs = data['account'], data['statement'], data['transactions']
    exported = st['exported']
    booked = [t for t in txs if t['status'] == 'booked']
    pending = [t for t in txs if t['status'] == 'pending']
    assert all(t['booked'] <= exported[:10] for t in booked)
    assert all(t['time'] <= exported for t in pending)
    closing = round(st['opening-balance'] + sum(t['amount'] for t in booked), 2)
    assert closing == st['closing-balance'], (closing, st['closing-balance'])

    # Newest first; bookings of one day in the reverse of the JSON's order.
    rows = sorted(pending, key=lambda t: t['time'], reverse=True)
    rows += sorted(reversed(booked), key=lambda t: t['booked'], reverse=True)
    lines = ['', f'"Umsätze Girokonto";"Zeitraum: {st["days"]} Tage";',
             f'"Neuer Kontostand";"{money(closing)} EUR";', '',
             '"Buchungstag";"Wertstellung (Valuta)";"Vorgang";"Buchungstext";"Umsatz in EUR";',
             *(row(t, account) for t in rows), '',
             f'"Alter Kontostand";"{money(st["opening-balance"])} EUR";', '', '']
    return '\r\n'.join(lines).encode('cp1252')


def main():
    src = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(src)[0] + '.csv'
    with open(src, encoding='utf-8') as f:
        data = json.load(f)
    with open(out, 'wb') as f:
        f.write(render(data))
    print(f'{out}: {len(data["transactions"])} transactions')


if __name__ == '__main__':
    main()
