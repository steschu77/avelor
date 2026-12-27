"""Bank accounts, monthly statements and recurring payments (story.md §5.7)."""

from core import ContactLink, Ref

ALEX = 'Alexander Yahnek'
# Each account's statements watch (p9).
WATCHES = {'bnk:checking': 'watch:bank', 'bnk:housefund': 'watch:housefund'}
PLANT = 'Springfield Power Station'
SHADY = 'Shady Pines Properties'
POWER = 'Springfield Power & Light'
# A transaction of a recurring payment, as a statement row's fields.
RENT = {'recurring-payment': Ref('rcp:rent')}
SALARY = {'recurring-payment': Ref('rcp:plant')}
LIGHT = {'recurring-payment': Ref('rcp:power')}

# Existing September transaction ids, kept.
SEP_IDS = ['01a05b8d-9300-7ac7-a8cc-ad4534c97b58', '01a05bdf-f8c0-72e2-9833-76b178de839f',
           '01a072a9-b640-7110-9d7a-5bcc198eb23d', '01a0a414-7800-7be3-a746-f61921449d53',
           '01a0c9dd-03e0-720d-b003-d648f0ef5a3d', '01a0d2f1-8a00-7a90-b9e4-03f81ee5e338',
           '01a0d314-5440-7f08-9d18-a0c75bd9e696']


def build(f):
    f.ent('bnk:checking', 'Accounts', 'Checking account', f.t('2025-03-03 09:00'), f.created(),
          {'bank-account': {'type': 'checking', 'number': '0042-7318-5520', 'currency': 'USD',
                            'balance': 28911.28, 'holder': ALEX,
                            'bank': 'First Bank of Springfield'}},
          fmt='yaml', id='01955b3b-ca80-7fef-afbe-46d15556d9a1')
    f.ent('bnk:housefund', 'Accounts', 'House fund', f.t('2023-01-02 09:00'), f.created(),
          {'bank-account': {'type': 'savings', 'number': '0042-7318-5539', 'currency': 'USD',
                            'balance': 0.0,
                            'bank': 'First Bank of Springfield',
                            'holders': [ContactLink('cnt:alex'), ContactLink('cnt:maya')]}},
          fmt='yaml', projects=['prj:pit'])

    def statement(key, title, month, origin, account, rows, *, id=None):
        """rows: (when, title, amount, other party, linked key or None[, status[, fields]]),
        fields: more of the transaction's, as {'type': 'transfer'}"""
        transactions = []
        for i, row in enumerate(rows):
            when, ttl, amount, party, linked = row[:5]
            status = row[5] if len(row) > 5 else 'posted'
            fields = row[6] if len(row) > 6 else {}
            date = f.t(when)
            bid = f.fixed_id(f'{key}#{i}', id[1][i]) if id else f.sub_id(f'{key}#{i}', date)
            transaction = {'id': bid, 'title': ttl, 'date': date, 'status': status, 'amount': amount}
            if amount >= 0:
                transaction['sender'], transaction['receiver'] = party, ALEX
            else:
                transaction['sender'], transaction['receiver'] = ALEX, party
            if linked:
                transaction['linked-to'] = Ref(linked)
            transaction.update(fields)
            transactions.append(transaction)
        total = round(sum(r[2] for r in rows), 2)
        date = f'{f.d(month + "-01")}T00:00:00Z'
        return f.ent(key, 'Accounts', title, date, f.imported(origin, WATCHES[account]),
                     {'statement': {'account': Ref(account), 'amount': total,
                                    'transactions': transactions}},
                     fmt='yaml', id=id[0] if id else None)

    def recurring_payment(key, title, start, party, schedule, amount, category, *, until=None,
                          vary=None, linked=None, projects=()):
        """A recurring payment of the checking account, a file of its own."""
        rec = {'account': Ref('bnk:checking'), 'party': party, 'schedule': [schedule],
               'from': f.d(start)}
        if until:
            rec['until'] = f.d(until)
        rec['amounts'] = [{'from': f.d(start), 'amount': amount}]
        if vary is not None:
            rec['vary'] = vary
        rec['category'] = category
        return f.ent(key, 'Accounts', title, f'{f.d(start)}T00:00:00Z', f.created(),
                     {'recurring-payment': rec}, fmt='yaml', linked=linked, projects=projects)

    monthly = 'RRULE:FREQ=MONTHLY;BYMONTHDAY='
    recurring_payment('rcp:rent', 'Rent, Unit 4B', '2026-08-01', SHADY, monthly + '1', -1150.00,
                      'housing', until='2026-10-31', linked='doc:lease')
    recurring_payment('rcp:plant', 'Salary, Springfield Power Station', '2026-08-01', PLANT,
                      monthly + '1', 3120.00, 'income', until='2026-11-30')
    recurring_payment('rcp:power', POWER, '2026-08-15', POWER, monthly + '15', -60.00, 'utilities',
                      vary=5.00)
    recurring_payment('rcp:cogsworth', 'Salary, Cogsworth', '2026-12-15',
                      'Cogsworth Classic Restoration', monthly + '15,-1', 1872.46, 'income',
                      linked='doc:offer')
    recurring_payment('rcp:mortgage', 'Mortgage', '2026-12-01', 'First Bank of Springfield',
                      monthly + '1;COUNT=360', -1927.35, 'housing', linked='doc:closing',
                      projects=['prj:pit'])

    ck = 'bnk:checking'
    statement('txs:2026-08', 'Checking account, August 2026', '2026-08', 'statement_2026-08.csv',
              ck, [
                  ('2026-08-01 06:00', 'Salary August', 3120.00, PLANT, None, 'posted', SALARY),
                  ('2026-08-01 07:30', 'Rent August', -1150.00, SHADY, None, 'posted', RENT),
                  ('2026-08-15 08:00', POWER, -61.90, POWER, None, 'posted', LIGHT),
                  ('2026-08-20 17:10', 'Home inspection, 1313 Mockingbird Lane', -450.00,
                   'Plain Truth Home Inspections', 'doc:inspection'),
                  ('2026-08-22 18:31', 'Speedy Mart', -17.35, 'Speedy Mart', None),
                  ('2026-08-28 03:00', 'StreamFlix', -15.99, 'StreamFlix', None),
              ])
    statement('txs:2026-09', 'Checking account, September 2026', '2026-09',
              'statement_2026-09.csv', ck, [
                  ('2026-09-01 06:00', 'Salary September', 3120.00, PLANT, None, 'posted',
                   SALARY),
                  ('2026-09-01 07:30', 'Rent September', -1150.00, SHADY, None, 'posted', RENT),
                  ('2026-09-05 17:42', 'Speedy Mart', -23.85, 'Speedy Mart', None),
                  ('2026-09-15 08:00', POWER, -64.20, POWER, None, 'posted', LIGHT),
                  ('2026-09-22 16:05', 'Photo booth, passport photos', -12.00,
                   'Springfield Photo Express', 'tsk:idcard'),
                  ('2026-09-24 10:24', 'ID card fee', -37.00,
                   'City of Springfield, Registration Office', 'tsk:idcard'),
                  ('2026-09-24 11:02', 'Big Dough Donuts', -8.40, 'Big Dough Donuts', None),
              ], id=('01a0f61a-16a0-7a60-a0cd-3c68045b675b', SEP_IDS))
    statement('txs:2026-10', 'Checking account, October 2026', '2026-10', 'statement_2026-10.csv',
              ck, [
                  ('2026-10-01 06:00', 'Salary October', 3120.00, PLANT, None, 'posted', SALARY),
                  ('2026-10-01 07:30', 'Rent October (the last one)', -1150.00, SHADY, None,
                   'posted', RENT),
                  ('2026-10-03 10:20', 'Speedy Mart', -14.50, 'Speedy Mart', None),
                  ('2026-10-10 14:55', 'Bill of sale: 1967 Ford Mustang Fastback', 48500.00,
                   'Dom Castellano', 'doc:billofsale'),
                  ('2026-10-12 11:00', 'Transfer to House fund', -25300.00,
                   'House fund 0042-7318-5539', None, 'posted',
                   {'type': 'transfer', 'iban': '0042-7318-5539',
                    'transfer': Ref('txs:housefund-2026-10#0')}),
                  ('2026-10-12 09:40', 'Title transfer fee', -28.00,
                   'Springfield Motor Vehicle Office', None),
                  ('2026-10-14 09:00', 'Insurance refund, Mustang', 212.40,
                   'Steady Hands Insurance', 'tsk:insurance'),
                  ('2026-10-15 08:00', POWER, -58.40, POWER, None, 'posted', LIGHT),
                  ('2026-10-16 09:20', 'Brothers Plumbing', -380.00, 'Brothers Plumbing',
                   'doc:plumbing'),
                  ('2026-10-19 14:30', 'Pivot! Movers, deposit', -250.00, 'Pivot! Movers',
                   'doc:quote'),
                  ('2026-10-24 11:45', 'Springfield Animal Shelter', -150.00,
                   'Springfield Animal Shelter', 'doc:adoption'),
                  ('2026-10-24 13:10', 'PetPal Supplies', -186.73, 'PetPal Supplies', None),
                  ('2026-10-28 18:10', 'Springfield Vet Clinic', -95.00,
                   'Springfield Vet Clinic', 'doc:vetinvoice'),
                  ('2026-10-28 03:00', 'StreamFlix', -15.99, 'StreamFlix', None),
                  ('2026-10-31 15:35', 'Pivot! Movers, final invoice', -1140.00,
                   'Pivot! Movers', 'doc:pivotfinal'),
                  ('2026-10-31 07:52', 'Big Dough Donuts', -31.80, 'Big Dough Donuts',
                   'evt:movers-conflict'),
              ])
    statement('txs:2026-11', 'Checking account, November 2026', '2026-11',
              'statement_2026-11.csv', ck, [
                  ('2026-11-02 06:00', 'Salary November', 3120.00, PLANT, None, 'posted',
                   SALARY),
                  ('2026-11-02 09:41', 'Speedy Mart', -9.99, 'Speedy Mart', None),
                  ('2026-11-06 04:00', 'Für Lisa 🎂', 100.00, 'Ingrid Brenner', None),
                  ('2026-11-07 18:40', 'Slice of Heaven Pizza', -48.60,
                   'Slice of Heaven Pizza', None),
                  ('2026-11-10 08:00', POWER, -72.15, POWER, None, 'posted', LIGHT),
                  ('2026-11-12 09:15', 'Critter Busters', -165.00, 'Critter Busters',
                   'doc:crittersinvoice'),
                  ('2026-11-13 21:12', 'GameVault, in-game currency', -19.99, 'GameVault', None),
                  ('2026-11-13 10:00', 'Security deposit refund (partial)', 775.00, SHADY,
                   'msg:depositstatement'),
                  # Nov 14-30, appended: a row's id comes from its index
                  ('2026-11-15 10:05', 'Speedy Mart, two coffees', -4.98, 'Speedy Mart', None),
                  ('2026-11-18 19:50', 'Microchip registration, Pickles', -19.95,
                   'Found Paws Microchip Registry', 'tsk:microchip'),
                  ('2026-11-23 10:00', 'Security deposit refund (the rest)', 375.00, SHADY,
                   'eml:shadyrefund'),
                  ('2026-11-23 19:10', 'Springfield Grocers, the turkey', -64.80,
                   'Springfield Grocers', 'tsk:turkey'),
                  ('2026-11-24 17:05', 'Airport parking', -12.00, 'Springfield Regional Airport',
                   None),
                  ('2026-11-27 06:50', 'Big Dough Donuts, the last day', -28.80,
                   'Big Dough Donuts', None),
                  ('2026-11-28 03:00', 'StreamFlix', -15.99, 'StreamFlix', None),
                  ('2026-11-30 17:45', "Storage of Oma's suitcase, including labor", -75.00,
                   SHADY, 'doc:storage'),
                  # Summer with Oma 2027, appended: the rows above keep their ids
                  ('2026-11-27 21:20', 'Hanseflug, X7K2PL', -3075.00, 'Hanseflug',
                   'eml:hanseconf'),
                  ('2026-11-29 16:40', 'Miniaturbahn Speicherstadt, 3 tickets', -73.00,
                   'Miniaturbahn Speicherstadt', 'evt:wunderland'),
              ])
    statement('txs:housefund-2026-10', 'House fund, October 2026', '2026-10',
              'housefund_2026-10.csv', 'bnk:housefund', [
                  ('2026-10-12 11:00', 'Transfer from checking', 25300.00,
                   'Checking 0042-7318-5520', None, 'posted',
                   {'type': 'transfer', 'transfer': Ref('txs:2026-10#4')}),
                  ('2026-10-15 10:40', 'Down payment, 1313 Mockingbird Lane', -45000.00,
                   'Springfield Title & Escrow', 'doc:closing'),
              ])
