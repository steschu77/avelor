# The forged vault — "Gone in 60 Documents"

> The story behind the forged vault that `forge.py` writes into
> `data/forged`: who the people are, what happens to them, and which file
> in the vault shows which feature of the app. It is the spec for
> generating the vault and the script for demos.
>
> Everything here is invented. Films and shows are referenced as nods in
> names and lines; brands, domains and phone numbers are fictional.

**Story "now"**: Saturday, 2027-01-02 (day 0). The vault holds data from
2025-03 to 2027-02; what lies after day 0 is planned (events, due dates).
`forge.py --shift-days` shifts every date by the same number of days, so
that day 0 is the day of a demo.

**Place**: Springfield (time zone `America/Chicago`).

## 1. Logline

Alex Yahnek is a mechanic. His filing system is a shoebox labelled
"IMPORTANT??". In the next 30 days he has to sell Eleanor, the 1967 Mustang
he has restored for eleven years, to pay the down payment on a creaky house
at 1313 Mockingbird Lane; land the job he has always wanted; and move his
family in on Halloween. The bank wants the money by October 15. Eleanor's
title is somewhere in the shoebox.

He calls her Eleanor, after the car in *Gone in 60 Seconds*. She is not a
Shelby. Everyone knows this, including the AI, which will not say otherwise
no matter how often he asks.

Then Oma comes for Thanksgiving and can't get home: first Hamburg has snow,
then the airports strike. Between two jobs, and waiting for "after
Christmas", Alex fixes the air pump at Speedy Mart and finds out that its
owner, Diesel, drives electric.

### Running gags

| Gag | Where it shows |
|---|---|
| Eleanor is not a Shelby | AI chat with three retries and an edited prompt, all "No" (§5.8 C2) |
| The shoebox "IMPORTANT??" | Shoebox Day: the photographed lid becomes a document titled "IMPORTANT??" (§5.10) |
| "Is this still available?" | Six classifieds mails, one offer of "$500 and my cousin's jet ski" (§5.10) |
| "I know what I have" | Alex's answer to all of them; the AI agrees: he has a $48,000 car (C2) |
| The car's extended warranty | Robocall mails for a car built in 1967, after it was sold (C8); Oma answers the call on Dec 24 and talks for 45 minutes in German, and the next notice comes in German |
| PIVOT! | The couch on the stairs on moving day; the movers are called Pivot! Movers (§5.2 T5); Lisa yells it at the turkey; Ross makes the two couches a sectional |
| Raccoons, not ghosts | Inspection finding 31, Lisa's "the house is haunted", Critter Busters' invoice: "0 ghosts found" (T7); the third raccoon, Herr Waschbär, likes Lebkuchen |
| Oma says "Guten Morgen" at 4 pm | The family chat export; Oma lives in Hamburg (§5.9); in Springfield, jet-lagged, she says it at 4 am, and her cuckoo clock keeps Hamburg time |
| Lisa tags things `sus` | Tags, chat lines, the README she sabotaged (§5.11) |
| Two "Movers arrive" events | The calendar conflict: 7:00 from Google, 8:00 with the donuts from the vault (§5.3) |
| Everything comes in twos | Two "Movers arrive", two couches, two birds at Thanksgiving, two Christmases, two "After Christmas" events |
| "After Christmas" | Maya's answer to the next project car. Alex: Dec 26 at 00:01 (the auction registration); Gus: "so January 2nd"; Oma: Lichtmess, February 2nd (lists, §5.6) |
| Diesel drives electric | The gas station owner hides his pickup behind the car wash; Volt Club and Lisa's rules (T10) |
| 47 minutes | The skills test, Diesel's pickup, every Friday at Cogsworth; 45:58 at the Christmas party |
| Beagles 2, Oma 0 | The airport's beagle takes her Mettwurst, Pickles her Lebkuchen |

## 2. Cast

| Name | Who | Email | Phone | Running gag |
|---|---|---|---|---|
| Alexander "Alex" Yahnek | the user, 35, mechanic | alex@example.com, mustang67@example.net | +1-555-0167 | talks in movie quotes; Eleanor |
| Maya Yahnek | his wife, 33, nurse at Little Sprouts Kindergarten | maya93@example.org | +1-555-0193 | colour-codes everything; runs the Family calendar |
| Lisa Yahnek | their daughter, 13 (14 on Nov 7), Springfield Middle School, 8th grade | lisa.yahnek@example.org | +1-555-0113 | Gen-Alpha slang, `sus`, wants the big room |
| Ingrid Brenner ("Oma") | Maya's mother, Hamburg | ingrid.brenner@example.net | — | chain mails, Minion GIFs, wrong time zone |
| Pickles | the dog, beagle mix (mostly snack), adopted Oct 24 | — | — | "the goodest boy" broke a YAML file |
| Dom Castellano | Eleanor's buyer | dom.castellano@example.com | +1-555-0108 | "I want a family car" |
| Gus Pappas | Alex's mechanic friend | (Signal only) | +1-555-0111 | answers everything with "F" |
| Rita Cogsworth | owner, Cogsworth Classic Restoration | rita@cogsworth-restoration.example | +1-555-0150 | her carburetor record: 46 minutes |
| Bill Lundberg | Alex's supervisor at the Springfield Power Station | b.lundberg@springfield-power.example | — | "Yeahhh… if you could go ahead and…" |
| Mr. Keating | Lisa's science teacher | keating@sms.springfield.example | +1-555-0122 | still mentions "the volcano incident" |
| Ross (Pivot! Movers) | crew lead | claims@pivot-movers.example | +1-555-0177 | PIVOT! |
| Mrs. Petrillo (Shady Pines Properties) | the old landlord | office@shadypines.example | +1-555-0185 | $50 per nail hole |
| Ray (Critter Busters) | pest control | ray@critterbusters.example | +1-555-0128 | "Who you gonna call?" |
| Brothers Plumbing | plumber | service@brothers-plumbing.example | +1-555-0199 | "Your leak is in another castle." |
| "DON'T ANSWER — car warranty" | robocaller | notices@warranty-center.example | +1-555-0100 | a car from 1967 |
| Brad (DreamJobz) | scam recruiter | brad@dreamjobz.example | — | "We're like a family here 🚀" |
| Earl "Diesel" Mahoney | owner, Speedy Mart | (WhatsApp only) | +1-555-0147 | drives electric; "you didn't hear it from me" |
| Herr Petersen | Oma's neighbour, Hamburg | — | — | "Moin"; photos of snow |
| Mrs. Dalrymple | director, Little Sprouts Kindergarten | director@littlesprouts.example | — | "a story in which nobody is put in an oven" |
| Hanseflug | Oma's airline | service@hanseflug.example | — | cancels: snow, then a strike |

**Alex** (born 1991-03-14) fixes forklifts and the managers' golf carts in
the motor pool of the Springfield Power Station, and wants to restore
classic cars instead. He bought Eleanor in 2015 as a rusted shell for $1,967
("it was a sign"). She is a Dearborn-built Fastback with the 289, painted
Highland Green "like Bullitt's" (Bullitt's was a '68; don't tell him). He
keeps her in Springfield Self Storage, Unit 12. He has never filed anything
in his life; the shoebox is his archive.

**Maya** (born 1993-06-02) is the reason the family has a calendar. Her
Family calendar is shared with Alex, colour-coded, and always right. She
edits vault files in Obsidian when Alex isn't looking, and insists that
anything about money is read by a model on the family PC (Ollama), "not in
some cloud".

**Lisa** (born 2012-11-07) is in 8th grade and applies to Springfield High's
STEM track in January. Her science fair project, "Does the five-second rule
hold up?" (it doesn't), wins second place. She wants the big bedroom, a dog,
and for her dad to sign permission slips on time. She gets one of the
three.

**Oma Ingrid** (born 1956-02-29, "seventeen and a half") lives in
Musterstraße 12, 20095 Hamburg. She sends birthday money by bank transfer,
paper letters with recipes, chain mails in German, and Minion GIFs to the
family chat at any hour, Hamburg time. She arrives for Thanksgiving.

**Dom Castellano** answers Eleanor's ad with the same "Is this still
available?" as everyone else, but he doesn't offer $500. He asks whether
she is the real Eleanor, and is glad she isn't: "I don't want a movie car.
I want a family car."

**Diesel** (Earl Mahoney) has run Speedy Mart on Depot Road since 1989; a
customer named him after the pump he stood at, and it stuck. His air pump
has said OUT OF ORDER since 2014. He drives an electric pickup, parks it
behind the car wash and charges it from the slushie machine's outlet: "If
my customers find out, I'm done."

### Places

| Place | Address |
|---|---|
| The old apartment | Shady Pines Apartments, Unit 4B, 400 Pine Street, Springfield 12345 |
| The new house | 1313 Mockingbird Lane, Springfield 12345 (built 1924, "with character") |
| Eleanor's garage | Springfield Self Storage, Unit 12, 77 Depot Road |
| Registration Office | Main Street 123, Springfield 12345 |
| Cogsworth Classic Restoration | 12 Gear Street, Springfield 12345 |
| Springfield Title & Escrow | 5 Bank Plaza, Springfield 12345 |
| Springfield Middle School | 800 School Lane, Springfield 12345 |
| Speedy Mart | 88 Depot Road (on the way to Eleanor's old garage) |
| Springfield Regional Airport | 1 Airport Road |
| Little Sprouts Kindergarten | 3 Daisy Lane |

## 3. The story

### Before: the offer (Aug 2026)

| Date | What happens |
|---|---|
| Aug 9 | The Family calendar's open house at 22 Elm Street is cancelled: Maya has found 1313 Mockingbird Lane. |
| Aug 14 | The offer on 1313 Mockingbird Lane ($289,000) is accepted. Closing: Oct 15. Down payment: $45,000. The House fund holds $19,700. |
| Aug 20 | Home inspection: 34 pages, 47 findings. Finding 31: "unexplained noises in the attic at night". |
| Aug 21 | Alex asks the AI what the report says (C5). |
| Aug 25 | First Bank of Springfield's mortgage pre-approval (PDF). |
| Aug 27 | The Registration Office's letter: Alex's ID card is due for renewal (the existing ID-card thread). |
| Aug 28 | Shady Pines confirms the end of the lease on Oct 31. |

### Act I: the shoebox (Sep 2026)

The bank needs $25,300 more by Oct 15. Eleanor is worth more than that, but
selling her needs her title, and the title is in the shoebox.

| Date | What happens |
|---|---|
| Sep 5 (Sat) | **Shoebox Day.** Alex photographs the whole shoebox with his phone, 13 photos in under an hour, and imports them (§5.10). The title turns up stuck to a pizza coupon from 2009. He celebrates at Speedy Mart. |
| Sep 15 | Eleanor's ad goes up on ClassicWheels: "$67,000 because she's a '67." (The first draft, "$67,000 FIRM. I know what I have.", is in the trash.) |
| Sep 15–27 | Six "Is this still available?" mails. One offers "$500 and my cousin's jet ski." |
| Sep 16 | "Is Eleanor a real Shelby?" (C2). No. |
| Sep 18 | The first extended-warranty mail. |
| Sep 21–24 | The ID card: email, booking, appointment, passport photos, fee (existing data). |
| Sep 28 | Dom writes. |
| Sep 30 | Alex applies at Fast Lane Auto (never heard of again). |

### Act II: the deadline (Oct 2026)

| Date | What happens |
|---|---|
| Oct 1 | Alex applies at Cogsworth Classic Restoration. The AI's first cover letter talks about "leveraging synergies"; he stops it (C4). |
| Oct 2 | The ID card is ready. DreamJobz offers a job "like a family" and asks for his bank login (C3). |
| Oct 3 (Sat) | Test drive with Dom. |
| Oct 5 | Alex picks up the ID card. |
| Oct 8 | Pivot! Movers' quote: "3 movers, 1 truck, unlimited pivoting." |
| Oct 10 (Sat) | Bill of sale. $48,500 arrives the same day. |
| Oct 12 | Title transfer. $25,300 to the House fund. |
| Oct 13 | Interview and skills test at Cogsworth: a four-barrel carburetor rebuilt in 47 minutes. Rita's record is 46. |
| Oct 14 | Dom sends a photo: "She's home." Eleanor's insurance refunds $212.40. |
| Oct 15 | Closing. House fund: $0.00. Maya: "Perfect." |
| Oct 16 | First morning with the keys: a burst pipe. Brothers Plumbing, 7:30. |
| Oct 20 | Cogsworth's offer. Lisa's field-trip permission slip is due; Alex signs it on Oct 21. Lisa: "DAD." |
| Oct 22 | Alex accepts. Lisa's science fair: second place. |
| Oct 23 | Alex writes his resignation, ending in "P.S. Hasta la vista, baby." Maya deletes the P.S. in Obsidian while he is still editing (§5.11). Bill answers with "the memo about the TPS reports." |
| Oct 24 | Pickles is adopted. |
| Oct 29 | Maya moves "Movers arrive" from 8:00 to 7:00 in Google; Alex adds the donuts to it in the vault. The next sync keeps both (§5.3). |
| Oct 30 | The internet is installed, "between 8 and 5". |

### Act III: Halloween (Oct 31 – Nov 14)

| Date | What happens |
|---|---|
| Oct 31 (Sat) | **Moving day.** The movers come at 7:00, the donuts at 8:00. The couch gets stuck on the stairs; Ross yells PIVOT until it is two couches. Oma wishes everyone "Guten Morgen" at 4 pm Hamburg time. |
| Nov 1 | Lisa edits the house README: "LISA GETS THE BIG ROOM. NON-NEGOTIABLE. no cap 🔒". Alex restores it from the vault's history. |
| Nov 2 | Move-out inspection of Unit 4B. Lisa, at midnight: "the house is haunted". Alex files the couch claim. |
| Nov 3 | Alex asks the AI about the haunting (C5): finding 31, raccoons. A task is made from the answer. |
| Nov 5 | Pivot!: the couch was "already like that". |
| Nov 7 (Sat) | Lisa turns 14. Video call with Oma at 19:00 Hamburg time, noon in Springfield. |
| Nov 9 | Shady Pines keeps $375 of the $1,150 deposit: six nail holes at $50 each, and $75 for a light bulb "including labor". |
| Nov 10 | The AI drafts the reply; Alex's first prompt asked for "scathing", the one he sends asks for "polite but firm" (C6). |
| Nov 11 | Extended warranty, final notice. Eleanor has been gone a month (C8). |
| Nov 12 | Critter Busters: two raccoons relocated, zero ghosts found. |
| Nov 13 | Shady Pines' partial refund of $775 is pending. Gus asks about the next project; Maya's answer is "after Christmas". |

### Act IV: Oma (Nov 15 – Dec 6)

| Date | What happens |
|---|---|
| Nov 15 (Sun) | Speedy Mart. The air pump, OUT OF ORDER since 2014, works again after 20 minutes of Alex. A queue forms. Diesel: free coffee for life. |
| Nov 18 | Lisa registers Pickles' microchip as "Pickles: the goodest boy"; the registry doesn't take colons either. Alex fixes Speedy Mart's ice machine. |
| Nov 19 | Parent-teacher conference. Alex mentions the volcano in the first minute. |
| Nov 20 | Mr. Keating: "We don't talk about the volcano." Alex follows up on the couch claim. |
| Nov 21 (Sat) | Alex fixes the car wash. Diesel pulls up without a sound: an electric pickup, which he parks behind the car wash. "If my customers find out, I'm done." |
| Nov 23 | Shady Pines refunds the $375 as a payment of its own, so the readme's script would never have fired (C11). Pivot! will send Ross. Alex buys the turkey. |
| Nov 24 | Oma lands at 15:40. At customs in Chicago a beagle found her Mettwurst; in Springfield one suitcase is missing, and on the form she gives the old address. "Bring the big car": Alex borrows Diesel's pickup. Oma: "Ist der kaputt?" Ten minutes later: "Wie ein Zeppelin." At home Pickles finds the Lebkuchen in her handbag. Beagles 2, Oma 0. |
| Nov 25 | Oma, jet-lagged: "Guten Morgen!" at 4 am, breakfast on the table. Her cuckoo clock goes up on Hamburg time and cuckoos seven times at midnight; Alex could fix it but doesn't: "So Oma is always home." Oma moves into Lisa's room, Lisa onto the longer half of the couch, and the big room is up for negotiation again. |
| Nov 26 | Thanksgiving. Alex works the morning shift (Bill: "if you could go ahead and work through Thanksgiving"). The turkey doesn't fit the 1924 oven; Lisa: "PIVOT!" Oma has bought a goose, which fits. Oma: "You are seven weeks late." (She means Erntedankfest.) Over the goose: "Next summer you come to me." Maya makes the topic, Summer with Oma 2027. |
| Nov 27 | Black Friday, and Alex's last day at the Power Station. Oma, awake since four, takes Lisa to the sales and buys a 110-volt air fryer for Hamburg's 230 volts. Alex: "It'll work for about one second." The farewell cake says "Hasta la vista, baby", and this time Maya can't delete it. The red stapler goes home with Alex. In the evening he books Hanseflug's Black Friday fares for July: "They can't get Oma home, but they'll get us there." |
| Nov 28 (Sat) | The airline has delivered Oma's suitcase: to Shady Pines, the address on her form ("she'll write to the old address anyway"). |
| Nov 29 | First Advent, with the wreath from Oma's other suitcase. Maya reserves Hotel Spreeblick in Berlin, for two nights (they need three); Lisa gets the miniature railway tickets. |
| Nov 30 | Alex picks the suitcase up at Shady Pines. Mrs. Petrillo charges $75 storage, "including labor", the price of the light bulb. Maya buys the train tickets from Hamburg to Berlin, and tells nobody, least of all the vault. |
| Dec 1 | First day at Cogsworth, with donuts. Rita: "Fridays at four: the carburetor clock." |
| Dec 2 | Ross screws the two halves of the couch together at a right angle: "It's a sectional now." Claim closed. Alex registers the family for the Reichstag dome in July. |
| Dec 3 | Diesel's pickup won't start, and the dealer wants six weeks. Alex asks the AI (C10). |
| Dec 4 | Carburetor clock: 47 minutes. The final pay from the Power Station says "Red stapler: not returned"; Bill writes about the stapler. |
| Dec 5 (Sat) | 6:10: Hanseflug cancels Oma's flight home, HF 229: snow in Hamburg, the airport is closed (C9). Oma walked to school in snow, "uphill both ways". In the afternoon Alex finds the dead 12-volt battery behind the car wash: 47 minutes. "It's a golf cart with a mortgage." |
| Dec 6 | Nikolaus. Oma's boots by the door are filled; so are Alex's, until Pickles eats the chocolate. |

### Act V: Christmas (Dec 7 – Jan 2)

| Date | What happens |
|---|---|
| Dec 7 | Vet: Pickles vs. Nikolaus. Oma is rebooked for December 17. |
| Dec 8 | Diesel pays by bank transfer: "Thanks for the 12V. Not a word to anyone. D." |
| Dec 9 | Oma adds Herr Petersen to the family chat by mistake. He sends her snowed-in balcony; Springfield stays green. |
| Dec 10 | Oma's note on the fridge: "Alex, der Waschbär ist wieder da." A third raccoon; Oma has named him Herr Waschbär and feeds him Lebkuchen (C12). |
| Dec 11 | Oma reads Hansel and Gretel at Maya's kindergarten Christmas party. Carburetor clock: 47. |
| Dec 12 (Sat) | The Christmas tree. EV owners start coming to Speedy Mart after dark: an electric minivan at pump 4. |
| Dec 13 | Lisa names it Volt Club and writes its rules. Third Advent: Alex gives Oma's Christmas pyramid a motor, his first electric conversion. At 300 rpm the angels leave. |
| Dec 14 | The kindergarten's parents ask for a story "in which nobody is put in an oven"; Maya forwards it. Lisa's exams begin. |
| Dec 15 | Critter Busters, again: "1 raccoon relocated. It had Lebkuchen." |
| Dec 16 | A strike at the German airports cancels HF 229 again. Rita hears about Volt Club: "Over my dead carburetor." |
| Dec 17 | Oma is rebooked for January 2. Gus: "told you". |
| Dec 18 | Exams are over: pizza. Carburetor clock: 47. Alex pays Gus half the Scottsdale motel. Hanseflug moves July's flight home by two hours. |
| Dec 19 (Sat) | Oma puts real candles on the tree. Alex buys a fire extinguisher and adds a line to the home insurance record. |
| Dec 20 | The tree stand lacks a screw. In the attic Alex finds a small wooden box instead, left by the owners before; in it is a mechanical hand. Critter Busters' invoices never mentioned it. 47 minutes later it drums its fingers, and Pickles brings it the leash. Lisa files it: "it literally says Thing." Maya: "Is it a tool or a pet?" Lisa: "yes." Oma shakes it every morning: "Ach, ein eiskaltes Händchen." |
| Dec 21 | Oma's Christmas money for Lisa comes by bank transfer, though Oma is in the living room: "Das macht man so." |
| Dec 22 | Rita asks whether Alex could look at her mother's e-scooter. "Don't tell anyone I asked." |
| Dec 23 | Cogsworth's Christmas party: Alex rebuilds the carburetor in 45:58. Rita: "Again in January." |
| Dec 24 | Heiligabend: presents, Oma's way. A few flakes fall; Oma: "Das ist kein Schnee." The warranty people call, and Oma talks to them for 45 minutes, in German. Dom sends Eleanor under a bow. |
| Dec 25 | Christmas morning: presents again, the American way. Lisa: "oma should stay forever, no cap." |
| Dec 26 (Sat) | 00:01: Alex registers for the Scottsdale auction. After Christmas. Oma: "Bei uns geht Weihnachten bis Lichtmess" (nobody in Hamburg does that; Oma does). Maya: "We're a German household now." |
| Dec 27 | "After Christmas" in the Family calendar: Maya's on February 2 in Google, Alex's on December 26 in the vault. The sync keeps both (§5.3). Alex fixes Rita's mother's scooter. |
| Dec 28 | Lisa finds Isle Royale in her geography book: moose, wolves, no Wi-Fi. Alex sketches it for August 2028, its days open. |
| Dec 29 | Maya starts the packing list for Hamburg. It is December. |
| Dec 30 | The next warranty notice comes in German. Diesel offers to drive to Scottsdale. |
| Dec 31 | Alex exports December from the bank into the Bank folder. |
| **Jan 2 (Sat)** | **Day 0.** Oma flies home. "After Christmas", says Gus. |

### Epilogue: ahead of day 0

| Date | What is planned |
|---|---|
| Jan 2, evening | Alex imports the December statement. Maya reads it in the vault: "Who is D?" (the statement import, §5.7) |
| Jan 15 | Lisa's high school application is due. |
| Jan 15–17 | Road trip to Scottsdale in Diesel's pickup: Diesel, Alex and Gus, a charging stop every few hours. Gus: "F". |
| Jan 16 | Scottsdale Classic Car Auction, "just looking". The sequel. |
| Feb 2 | After Christmas, according to Oma. |

## 4. App setup

### 4.1 Google accounts

| Account file | Scopes | Calendars | State |
|---|---|---|---|
| `google_alex@example.com.yaml` (id `01a0c342-0940-7d5a-b215-6123a44c9144`, as in the existing mails) | email full, calendar full, contacts read | Personal, Family, Work | connected |
| `google_mustang67@example.net.yaml` | email read | — | needs reconnect: the config was copied from the old laptop |
| `google_lisa.yahnek@example.org.yaml` | calendar read | Springfield Middle School — 8B | connected |

The files in `data/forged-config` (§7) carry no tokens or keys, so in the
app every Google and cloud AI account shows "needs reconnect" (Mistral:
disconnected); the addresses are fictional and can't be connected. The
states above are the story's.

Remembered mail filters (`fetch-email.filter`):

- alex@example.com: labels `House`, `Eleanor`, `Oma` (any); from
  `pivot-movers.example`, `shadypines.example`,
  `cogsworth-restoration.example`, `hanseflug.example`; since `week`;
  auto-update on; attachments on, PDFs only; `last-fetch` 2027-01-01T21:05
  (story time).
- mustang67: words `Mustang`; from `classicwheels.example`; since `custom`,
  after 2026-09-15.

### 4.2 AI accounts

| File | Provider | Uses | Notes |
|---|---|---|---|
| `anthropic.yaml` | Anthropic | default, chat (`claude-sonnet-5-5`) | offered: `claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-4-5`; spend limit $10 |
| `openai.yaml` | OpenAI | summary (`gpt-6-luna`) | offered: `gpt-6-sol`, `gpt-6-luna` |
| `gemini.yaml` | Gemini | OCR (`gemini-3.8-flash`) | "cheap, and it reads Oma's handwriting" |
| `ollama.yaml` | Ollama, `http://localhost:11434` | import (`qwen3`) | Maya's rule: money stays on this PC. Lisa picks it in the chat too: "it's free, Dad" |
| `mistral.yaml` | Mistral | — | disconnected: key forgotten after the free credits ran out |

The uses are the story's; the files name no model, the vault picks one for
each use (`accounts.md#model-choice`) in `vault.yaml`, for its `.avelor/`:
Sonnet answers, Gemini reads the scans, Ollama (`qwen3`) analyses what comes
in, at Medium. Mistral's
file marks it `disconnected`.

### 4.3 Folder watches

| File | Type | Name | Folder | Patterns | Notes |
|---|---|---|---|---|---|
| `watch_images.yaml` | images | Shoebox | `%USERPROFILE%\Pictures\Shoebox` | `*.jpg` `*.jpeg` `*.png` `*.heic` | collect: together; keep-original |
| `watch_pdf.yaml` | pdf | Downloads | `%USERPROFILE%\Downloads` | `*.pdf` | |
| `watch_statements.yaml` | statements | Checking account (its account's) | `%USERPROFILE%\Documents\Bank` | `statement_*.csv` | account: Checking account |
| `watch_statements_2.yaml` | statements | House fund (its account's) | `%USERPROFILE%\Documents\Bank` | `housefund_*.csv` | account: House fund |

The two statements watches share the Bank folder; their patterns keep each
account's files apart. Pair transfers is on in both (the default).

Files in the folders:

- **Shoebox**: the 13 photos of Shoebox Day (§5.10), `IMG_0502.jpg` (the
  permission slip, Oct 19), `IMG_0533.jpg` and `IMG_0534.jpg` (the bill of
  sale, Oct 10), `IMG_0611.jpg` (the deposit statement, Nov 9),
  `IMG_0612.jpg` and `IMG_0613.jpg` (the lease, Nov 10), `IMG_0640.jpg` (Critter Busters' invoice, Nov 12), and the photos of
  Acts IV and V: `IMG_0652.jpg` (the air pump's sign, Nov 15),
  `IMG_0671.jpg` (Oma's baggage form, Nov 24), `IMG_0688.jpg` (the air
  fryer's receipt, Nov 27), `IMG_0702.jpg` (the farewell card, Nov 27),
  `IMG_0710.jpg` and `IMG_0711.jpg` (Maya's passport, Nov 28),
  `IMG_0731.jpg` (the storage invoice, Nov 30), `IMG_0760.jpg` (Oma's
  fridge note, Dec 10), `IMG_0772.jpg` (Critter Busters' second invoice,
  Dec 15).
- **Downloads**: `home_inspection_report.pdf`, `mortgage_preapproval.pdf`,
  `pivot_movers_quote.pdf`, `brothers_plumbing_invoice.pdf`,
  `closing_disclosure_SIGNED.pdf`, `cogsworth_offer_letter.pdf`,
  `shelter_adoption_contract.pdf`, `vet_invoice_2026-10-28.pdf`,
  `pivot_movers_final_invoice.pdf`, `vet_invoice_2026-12-07.pdf`.
- **Bank**: `statement_2026-08.csv` … `statement_2026-11.csv`
  (checking), `housefund_2026-10.csv`, all imported; `statement_2026-12.csv`,
  exported on Dec 31 and not imported at day 0 (§5.7). To try its import,
  point the checking account's watch at the repository's `data/statements`.

Two more folders have no watch, since the app watches images, PDFs and
statements only:

- **Chats** (`%USERPROFILE%\Documents\Chats`, with subfolders): `WhatsApp
  Chat with Yahnek HQ 🏠.txt`, `WhatsApp Chat with Dom Castellano.txt`,
  `WhatsApp Chat with Diesel.txt`, `Signal/gus-pappas.txt`.
- **Old notes** (`%USERPROFILE%\Documents\Notes`): `eleanor_todo_2019.txt`,
  `movie_quotes_for_every_occasion.md`, `passwords.txt` (content: "Nice
  try. Use a password manager. — Maya").

## 5. The vault

Every entity follows `vault.md`: one source, any roles, the derived type in
the filename. Ids are generated, except for the existing entities (§7).

### 5.1 Topics

The projects, then the things, each with its blueprint:

| Topic | Starred | Body (readme) | Notes |
|---|---|---|---|
| The Money Pit | ⭐ | the editor showcase (§5.12) | house, closing, move, deposit, raccoons; a blueprint of its own: the address, three documents it expects (the inspection report and the closing disclosure are there, the home insurance policy isn't), the deposit back (paid) |
| Operation Eleanor | (unstarred after Oct 10) | "Sell her to someone who deserves her." | the sale; the bill of sale is also in The Money Pit |
| Mission: Employable | | "Mission accepted." | Cogsworth, Fast Lane, DreamJobz, the resignation, the carburetor clock |
| Lisa vs. 8th Grade | | Lisa's: "pls don't read this dad" | school, science fair, Pickles, high school |
| Adulting (Hard Mode) | | "Paperwork. The final boss." | the ID card, insurance, change of address, warranty |
| Planes, Trains & Oma | | "Oma is coming for Thanksgiving. Then Oma is staying." | Oma's flights, the suitcase, a German Christmas |
| Volt Club | | Lisa's: "The first rule of Volt Club: you don't talk about Volt Club." | Speedy Mart, Diesel's pickup, the EV owners after dark |
| Summer with Oma 2027 | | "Ten days in July: Oma in Hamburg, then three days in Berlin." | a trip (blueprint `travel`): its days fixed (Jul 8–18), home, the three travelers, the Family calendar, a $6,000 budget, the hotel to pay on arrival; mostly booked (§5.3) |
| Isle Royale 2028 | | "Moose, wolves, a ferry, no Wi-Fi." | a trip sketched, its days open: August 2028, 4–5 nights; Duluth for a night by car, Isle Royale for three by car and ferry, back by ferry and car; When's lanes: Lisa's school (only its summer break), the Duluth folk festival, Pickles' sitter (Diesel's fishing trip, Aug 1–5), and Alex's Work by itself |
| Eurotrip 2025 | | | archived |
| Eleanor Restoration 2015–2026 | | "11 years, 4 states, 1 very patient wife." | archived |
| Eleanor — 1967 Ford Mustang Fastback | | "Eleven years, and she started first time on the day she left." | `car`, sold on 2026-10-10 and archived; plate `ELNR 67`, VIN `7F02C112358`, make, bought 2015-06-13 for 1,967; model, year 1967, color "Highland Green", engine, sold-to *Dom Castellano*, sold-for 48,500 |
| 1313 Mockingbird Lane | | "1924, three bedrooms, one and a half baths, one attic." | `home` of *Alex* and *Maya*: the address, bought 2026-10-15 for 289,000, built 1924, 3 bedrooms, 1.5 baths, mortgage *the recurring payment*, note "with character" |
| Pickles | | | `pet` of *Alex*: dog, "Beagle mix (mostly snack)", adopted 2026-10-24, microchip `985141000012345` (registered 2026-11-18, Found Paws). **Broken** in the overlay (§5.11) |
| Diesel's pickup | | "Electric. You didn't see it here. (Diesel)" | `car` of *Diesel*, so not one of the household's: electric, parked behind the car wash, charged from the slushie machine's outlet, 12-volt battery replaced 2026-12-05 (47 minutes) |
| Thing | | Lisa's: "it literally says Thing." | `thing` of *Lisa*: species "hand (right)", fingers 5, found 2026-12-20 in the attic, food "one AA battery", tricks "fetches the mail, points at raccoons"; no serial number: "it won't hold still" |

### 5.2 Threads

Members are listed in date order. `msg` = a letter or document with the
`message` role.

**T1 — ID Card Renewal** (Adulting; existing): the letter (scan, Aug 27) ·
task "Renew ID card" · Alex's email (Sep 21 09:15) · the office's reply ·
"Appointment booked" · the appointment (event, Sep 24) · "ID Card Pickup"
(scan, Oct 2). Linked: two transactions (photo booth, fee), conversation C1, the ID card on Alex's contact.

**T2 — Eleanor — Dom** (Operation Eleanor):

| Date | Member | Type, source |
|---|---|---|
| Sep 28 19:04 | "Re: 1967 Mustang Fastback — is she the real Eleanor?" | eml, remote (mustang67) |
| Oct 3 11:00 | Test drive with Dom | evt, Personal |
| Oct 10 14:30 | Bill of sale — 1967 Ford Mustang Fastback (type contract; also in The Money Pit) | doc, scan |
| Oct 12 09:00 | Title transfer at the Motor Vehicle Office | evt, Personal |
| Oct 14 20:15 | "She's home." (photo attached: `eleanor_home.jpg`) | eml, remote |
| Dec 24 11:00 | "Merry Christmas from Eleanor": she started at minus five, first try, under a bow | eml, remote |

**T3 — Cogsworth application** (Mission: Employable):

| Date | Member | Type, source |
|---|---|---|
| Oct 1 21:40 | "Application: Restoration Mechanic" (sent by Alex) | eml, remote |
| Oct 1 21:40 | "Thanks for your application!" (auto-reply; same minute, ordered by id) | eml, remote |
| Oct 6 10:02 | "Interview invitation": "Bring your own 7/16 wrench." | eml, remote |
| Oct 13 14:00 | Interview + skills test at Cogsworth | evt, Personal |
| Oct 13 18:30 | "Skills test": "47 minutes. My record is 46. — Rita" | eml, remote |
| Oct 20 09:12 | Offer letter — Restoration Mechanic | doc, scan (pdf watch) |
| Oct 22 08:05 | "Re: Offer": "Yes. Also: yes." | eml, remote |

**T4 — Leaving the plant** (Mission: Employable): Resignation letter (doc,
created, Oct 23; §5.11) · Bill's reply: "Yeahhh… if you could go ahead and
work through Thanksgiving, that'd be great. Also, did you get the memo about
the TPS reports?" (Oct 23) · HR's exit checklist: badge, forklift keys,
"return the red stapler" (Oct 26) · Thanksgiving shift (event, Nov 26) ·
Last day at the Power Station (event, Nov 27) · the farewell card from the
motor pool (scan, Nov 27) · Bill: "Yeahhh… I'm gonna need you to go ahead
and bring back that red stapler" (Dec 4).

**T5 — Couch vs. Stairs** (The Money Pit):

| Date | Member | Type, source |
|---|---|---|
| Oct 8 | Moving quote — Pivot! Movers (type quote) | doc, scan (pdf watch) |
| Oct 19 | "Booking confirmed: Oct 31, 08:00" | eml, remote |
| Oct 31 | Moving day (all-day; also in T6) | evt, Family |
| Oct 31 07:00 | Movers arrive | evt, Family |
| Nov 2 21:10 | "Damage claim: sofa": "It used to be one couch." (cc Maya) | eml, remote |
| Nov 5 | "Re: Damage claim": "already like that. Also, the crew yelled PIVOT as per our training." | eml, remote |
| Nov 6 | "Re: Re: Damage claim": "Exhibit A" (photos named at the end) | eml, remote |
| Nov 20 | "Re: Re: Re: Damage claim": "The couch is still two couches." | eml, remote |
| Nov 23 | Pivot!: "We'll send Ross." | eml, remote |
| Dec 2 17:30 | Ross fixes the couch | evt, Family |
| Dec 2 | "Claim resolved": "your sofa is now a sectional. Sectionals are very popular this year." | eml, remote |

**T6 — Shady Pines deposit** (The Money Pit, Adulting):

| Date | Member | Type, source |
|---|---|---|
| Aug 28 | Lease termination confirmation (3 pages, Shoebox Day), linked to the lease (§5.10) | doc, scan |
| Oct 31 | Moving day (also in T5) | evt, Family |
| Nov 2 10:00 | Move-out inspection, Unit 4B | evt, Personal |
| Nov 9 | Security deposit statement: −$300 nail holes, −$75 light bulb; linked to the lease | doc, scan |
| Nov 9 | "Normal wear and tear: what landlords can't charge for" | doc, web (`springfield-tenants.example`) |
| Nov 10 | Reply: security deposit deductions (saved from C6) | doc, ai |
| Nov 10 | "Security deposit: deductions disputed" (cc Maya, bcc Springfield Tenants' Union) | eml, remote |
| Nov 23 | Shady Pines: the remaining $375 refunded | eml, remote |
| Nov 30 | Storage invoice: one suitcase, $75 "including labor" (also in T9) | doc, scan |

**T7 — Raccoon situation** (The Money Pit): task "Call pest control about
the attic (raccoons, NOT ghosts)" (ai, from C5, Nov 3) · "Who you gonna
call? Your appointment" (eml, Nov 4) · Critter Busters: attic (evt, Nov 12
08:00) · Invoice: "2 raccoons relocated. 0 ghosts found. Ghost removal not
included." (doc, scan, type bill, Nov 12) · Oma's fridge note "Alex, der
Waschbär ist wieder da" (doc, scan, handwritten, Dec 10) · "Who you gonna
call? Again." (eml, Dec 11) · Critter Busters: Herr Waschbär (evt, Dec 15
08:00) · Invoice: "1 raccoon relocated. It had Lebkuchen." (doc, scan,
type bill, Dec 15).

**T8 — Oma's flight home** (Planes, Trains & Oma), the airline's mails in
German:

| Date | Member | Type, source |
|---|---|---|
| Dec 5 06:10 | "Annullierung Ihres Fluges HF 229 am 5. Dezember": snow, Hamburg airport closed | eml, remote |
| Dec 7 09:40 | "Umbuchungsbestätigung: HF 229 am 17. Dezember" | eml, remote |
| Dec 16 17:30 | "Streik: Annullierung Ihres Fluges HF 229 am 17. Dezember" | eml, remote |
| Dec 17 08:20 | "Umbuchungsbestätigung: HF 229 am 2. Januar" | eml, remote |
| Jan 2 11:05 | Oma flies home | evt, Family |

**T9 — Oma's suitcase** (Planes, Trains & Oma):

| Date | Member | Type, source |
|---|---|---|
| Nov 24 18:40 | Property Irregularity Report, HF 228: the old address in Oma's hand | doc, scan |
| Nov 24 22:30 | Oma: "WG: Ihr Gepäck: Verspätung", "Alex bitte kümmern!!!" | eml, remote |
| Nov 28 16:20 | Oma: "WG: Ihr Gepäck wurde zugestellt", received by "Petrillo". "Wer ist Petrillo???" | eml, remote |
| Nov 30 09:15 | Shady Pines: "Your guest's suitcase" | eml, remote |
| Nov 30 17:30 | Pick up Oma's suitcase | evt, Personal |
| Nov 30 | Storage invoice (also in T6) | doc, scan |

**T10 — Volt Club** (Volt Club): the air pump's sign, "AIR $1.50 — OUT OF
ORDER" (doc, scan, Nov 15) · Diesel's pickup, behind the car wash (evt,
Dec 5) · Volt Club rules (doc, created by Lisa, Dec 13) · Rita: "Over my
dead carburetor." (eml, Dec 16) · Rita: "My mother's scooter" (eml, Dec
22).

### 5.3 Calendars and events

| Calendar | Source | Color | Access |
|---|---|---|---|
| Personal (existing) | Google, alex@example.com | `#3B82F6` | full, two-way |
| Family (shared by Maya) | Google, alex@example.com | `#10B981` | full, two-way |
| Springfield Middle School — 8B | Google, lisa.yahnek@example.org | `#F59E0B` | read: changes stay in the vault |
| Bin Day | import, `bins_2026-2027.ics` | `#6B7280` | local only |
| Work (Alex's at Cogsworth) | Google, alex@example.com | `#8B5CF6` | full, two-way; `work-of` Alex |

| Event | Calendar | When | Shows |
|---|---|---|---|
| ID card appointment (existing) | Personal | Sep 24 10:10–10:30 | linked to the booking mail |
| Pick up ID card | Personal | Oct 5 09:30 | "no appointment needed"; Alex made one anyway |
| Test drive with Dom | Personal | Oct 3 11:00–12:00, Springfield Self Storage | guests: Dom |
| Title transfer | Personal | Oct 12 09:00 | |
| Interview + skills test | Personal | Oct 13 14:00–16:00 | |
| Closing | Personal | Oct 15 10:00, Springfield Title & Escrow | guests from Google: Maya, the agent, the escrow officer |
| Brothers Plumbing (emergency) | Personal | Oct 16 07:30 | made in the vault, pushed to Google |
| Eleanor's last oil change | Personal | Sep 12 | deleted in the vault, changed in Google before the sync: restored from the trash with its topic and tag, "she won't leave" |
| Move-out inspection | Personal | Nov 2 10:00 | |
| Thanksgiving shift | Personal | Nov 26 06:00–12:00 | T4; Bill's "work through Thanksgiving" |
| Last day at the Power Station | Personal | Nov 27, all-day | |
| Pick up Oma's suitcase | Personal | Nov 30 17:30, Shady Pines | T9 |
| First day at Cogsworth | Personal | Dec 1 08:00 | |
| Diesel's pickup | Personal | Dec 5 13:00, Speedy Mart, behind the car wash | T10 |
| Cogsworth Christmas party | Personal | Dec 23 16:00 | "Carburetor clock at 5." |
| Road trip to Scottsdale | Personal | 2027-01-15 – 01-17, all-day | after day 0; Diesel drives |
| Scottsdale Classic Car Auction | Personal | 2027-01-16 10:00–18:00, `tz: America/Phoenix` | time zone without daylight saving |
| Open house — 22 Elm Street | Family | Aug 9 14:00 | `status: cancelled` in Google: hidden |
| Pickles adoption | Family | Oct 24 11:00 | |
| Vet: Pickles' first checkup | Family | Oct 28 17:30 | |
| Internet install | Family | Oct 30 08:00–17:00 | "between 8 and 5" |
| Moving day | Family | Oct 31, all-day | in T5 and T6 |
| Movers arrive | Family | Oct 31 07:00 | Google's version after the conflict, with Maya's bold "**DONUTS?**" |
| Movers arrive | Family | Oct 31 08:00, tag `conflict` | the vault's version: "Bring donuts (3 dozen). Maya says 2. Maya is wrong." |
| Heartworm pill — Pickles | Family | from Nov 1, all-day, `RRULE:FREQ=MONTHLY;BYMONTHDAY=1` | a monthly recurring event |
| Lisa — soccer practice | Family | Tue/Thu 16:30–18:00, `RRULE:FREQ=WEEKLY;BYDAY=TU,TH`, `EXDATE` Nov 26 | Nov 17 moved to Nov 18 in Google: an exception of the recurring event |
| Lisa's birthday | Family | Nov 7, all-day, `RRULE:FREQ=YEARLY` | |
| Video call with Oma | Family | Nov 7 19:00–19:30, `tz: Europe/Berlin` | noon in Springfield |
| Critter Busters: attic | Family | Nov 12 08:00 | T7 |
| Oma lands | Family | Nov 24 15:40 | "bring the big car" (there is no big car anymore; Alex borrows Diesel's) |
| Thanksgiving | Family | Nov 26, all-day | "Turkey: Alex. Goose: Oma. Oven: one." |
| Ross fixes the couch | Family | Dec 2 17:30 | T5 |
| Nikolaus | Family | Dec 6, all-day | "Boots out the night before (Oma)" |
| Vet: Pickles vs. Nikolaus | Family | Dec 7 17:30 | linked to the invoice |
| Kindergarten Christmas party | Family | Dec 11 15:00, Little Sprouts | "Oma reads a story" |
| Critter Busters: Herr Waschbär | Family | Dec 15 08:00 | T7 |
| Heiligabend | Family | Dec 24 18:00 | "Presents, Oma's way" |
| Christmas morning | Family | Dec 25 08:00 | "Presents, our way" |
| After Christmas | Family | Dec 26, all-day, tag `conflict` | the vault's version: Alex's "Christmas is the 25th. The 26th is after." |
| Oma flies home | Family | Jan 2 11:05 | T8; "~~Dec 5~~ snow. ~~Dec 17~~ strike. Jan 2: Gus was right." |
| After Christmas | Family | 2027-02-02, all-day | Google's version, Maya's: "Lichtmess. Ask Oma." |
| HF 229 Springfield → Frankfurt | Family | 2027-07-08 18:05 Springfield time, lands 09:20 Frankfurt time | a booked flight: `type: journey`, `by: flight`, booking X7K2PL, the end in its own zone (`end-time-zone`), linked to Hanseflug's confirmation |
| HF 1104 Frankfurt → Hamburg | Family | 2027-07-09 10:15–11:20, Frankfurt time | the second part of the way there: 55 minutes to change |
| At Oma's | Family | 2027-07-09 – 07-15, all-day | a stay in Hamburg, six nights |
| Miniaturbahn Speicherstadt | Family | 2027-07-10 10:30, Hamburg time | an activity; its tickets are a transaction in November |
| Train Hamburg → Berlin | Family | 2027-07-15, all-day, `status: tentative` | a held way, date-only; the task "Book the train" is linked to it, Fernbahn's ticket mail isn't |
| Hotel Spreeblick | Family | 2027-07-15 – 07-17, all-day | a stay in Berlin, linked to the reservation: two nights, so the night of the 17th has none |
| Reichstag dome | Family | 2027-07-16 18:00, Berlin time | an activity, registered |
| HF 228 Berlin → Springfield | Family | 2027-07-18 11:25 Berlin time, lands 14:10 Springfield time | booked; Hanseflug's mail of Dec 18 moves it to 13:40, the event doesn't know yet |
| Off: Hamburg and Berlin | Work | 2027-07-08 – 07-18, all-day, `status: tentative`, `work: off` | Alex's days off, held: "Bring me a carburetor from Hamburg." (Rita) |
| Working: the parts dealer in Hamburg | Work | 2027-07-12, all-day, `work: remote` | a work day inside the days off, which counts as remote |
| Cogsworth closed | Work | 2028-08-07, all-day, `work: off` | in Isle Royale's When, a day off that costs no leave |
| Working from home: the inventory | Work | 2028-08-10, all-day, `work: remote` | in When, a remote day: possible, but worse |
| Team offsite, Minneapolis | Work | 2028-08-14 – 08-15, all-day | in When, a work event: those days can't |
| Duluth folk festival | Family | 2028-08-19, all-day | a lane of Isle Royale's When: a reason to be in Duluth |
| Science fair | School | Oct 22 18:00 | |
| Field trip: Springfield Science Museum | School | Oct 29, all-day | |
| Parent-teacher conference | School | Nov 19 17:20–17:35 | Alex's note "DON'T mention the volcano." stays in the vault |
| Exams | School | Dec 14–18, all-day (end Dec 19) | a multi-day event |
| Winter break | School | Dec 21 – Jan 1 | |
| Summer break | School | 2028-06-09 – 08-22, all-day | Isle Royale's school lane counts `only` it: school from Aug 23 |
| Bin day 🗑️ | Bin Day | Wednesdays 07:00, `RRULE:FREQ=WEEKLY;BYDAY=WE` | |
| Recycling ♻️ | Bin Day | every other Wednesday, `RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=WE` | |

The Family sync on Oct 29 ends with the summary "4 new, 7 updated, 2
pushed, 1 conflict, 0 failed" in the jobs panel; the one on Dec 27 with "1
new, 3 updated, 0 pushed, 1 conflict, 0 failed".

### 5.4 Tasks

| Task | Status | Assignee | Due | Linked to | Topic |
|---|---|---|---|---|---|
| Renew ID card (existing) | done | Alex | Sep 20 | the renewal letter | Adulting |
| Find Eleanor's title | done | Alex | Sep 10 | Shoebox Day's title scan | Operation Eleanor |
| Sell Eleanor before closing | done | Alex | Oct 14 | bill of sale | Operation Eleanor, The Money Pit |
| Cancel Eleanor's insurance | done | Alex | Oct 14 | | Operation Eleanor, Eleanor |
| Sign the field-trip permission slip | done (a day late) | Alex | Oct 20 | the slip's scan | Lisa vs. 8th Grade |
| Hand in the resignation | done | Alex | Oct 23 | resignation letter | Mission: Employable |
| Call pest control about the attic (raccoons, NOT ghosts) | done | Alex | Nov 12 | inspection report | The Money Pit |
| Unpack boxes | in-progress | Alex | | | The Money Pit |
| Change of address everywhere | done (except Oma) | Maya | Nov 30 | the list (§5.6) | Adulting |
| Follow up on the couch claim | done (a sectional) | Alex | Nov 20 | Pivot!'s "Claim resolved" | The Money Pit |
| Dispute the deposit deductions | done | Alex | Nov 24 | the deposit statement | The Money Pit |
| Register Pickles' microchip | done (second try) | Lisa | Nov 20 | | Lisa vs. 8th Grade, Pickles |
| Buy the Thanksgiving turkey | done (and a goose, Oma) | Alex | Nov 24 | | |
| Fix the air pump at Speedy Mart | done | Alex | | the sign's photo | Volt Club |
| Pick up Oma's suitcase at Shady Pines | done | Alex | Nov 30 | Shady Pines' mail | Planes, Trains & Oma |
| Rebook Oma's flight | done (twice) | Maya | Dec 7 | the first cancellation | Planes, Trains & Oma |
| Buy a fire extinguisher | done | Alex | Dec 19 | home insurance record | The Money Pit |
| Beat Rita's record | done (45:58) | Alex | | Rita's "45:58" | Mission: Employable |
| Teach Thing to high-five | done ("took 4 batteries") | Lisa | | | Thing |
| Teach Thing to let go | todo | Lisa | | | Thing |
| Return the red stapler | todo (overdue) | Alex | Nov 27 | HR's exit checklist | Mission: Employable |
| High school application | in-progress | Lisa | 2027-01-15 | | Lisa vs. 8th Grade |
| Find the next project car | in-progress | Alex | | the "After Christmas" list | |
| Apply for Lisa's first passport | todo | Maya | 2027-03-15 | | Summer with Oma 2027 |
| Renew Maya's passport | todo | Maya | 2027-04-01 | | Summer with Oma 2027 |
| Book the train Hamburg → Berlin | todo | Alex | 2027-06-01 | the held train | Summer with Oma 2027 |
| Register for the Reichstag dome | done | Alex | Dec 15 | the visit | Summer with Oma 2027 |

A done task says when it was (`done`). The body of "Unpack boxes" is a checklist: kitchen ✓, Lisa's room ✓ ("did
it myself, no cap"), living room ✓, "box 51 of 52", box 52 (labelled
"IMPORTANT??"), garage ("for the next car" — Maya: "no").

### 5.5 Contacts

One `contact` per person and firm of §2, with `email`, `phone` and `address`
where known, some with a label, a person's organization and role, and
Lisa's school. Family and friends come from Alex's old phone
(`import: origin: contacts_old_phone.vcf`), among them a contact named
"DON'T ANSWER — car warranty"; the firms are created in the app. Extra
fields:

- Oma: `birthday: 1956-02-29`, `iban: DE89 3704 0044 0532 0130 00` (the
  usual sample IBAN), a body with her flight times: HF 228 in, HF 229 home
  (her birthday), three times.
- Lisa: `birthday: 2012-11-07`; Maya: `birthday: 1993-06-02`.
- `called`, the name the chats of §5.9 use, on everyone in them but Herr
  Petersen, who is no contact: Alex, Maya, Lisa, Oma, Dom, Gus, Diesel.
- The household's ID documents, an `id-documents` list on each contact
  (`masked` by their type): Alex his ID card (`L01X00T47`, issued 2026-10-05
  by the Registration Office Springfield, expires 2036-10-04; linked to
  "Renew ID card" and the pickup letter), his
  passport (`C4X9K2L7P`, to 2031-04-30, biometric) and his driving
  licence (class C, Motor Vehicle Office, to 2029-03-14); Maya her
  passport (`C7M2R5Q1T`, expires 2027-09-02), linked to its scan and to
  "Renew Maya's passport"; Lisa none yet ("Apply for Lisa's first passport").
- Dom: the body notes "paid in full, cried a little (Alex, not Dom)".
- Diesel (`Earl "Diesel" Mahoney`, made in the app on Nov 15): "Owns Speedy
  Mart. Drives electric. You didn't hear it from me."

### 5.6 Records and lists

A field in *italics* names an item of the vault, by its id (§5.13).

| Entity | Type | Fields |
|---|---|---|
| Home insurance — 1313 Mockingbird Lane | `rec` | insurer Steady Hands Insurance, insured *the house*, holders *Alex* and *Maya*, policy `SH-1313-0031`, note "raccoons: not covered; candles on trees: not covered" |
| Change of address | `lst` | First Bank of Springfield · Power Station HR · Cogsworth HR · Motor Vehicle Office · Steady Hands Insurance · Springfield Middle School · Springfield Vet Clinic · Oma (she'll write to the old address anyway) · the car warranty people (no) |
| Moving day survival kit | `lst` | coffee · donuts (3 dozen) · toilet paper · chargers · Pickles' leash · the box cutter · the box the box cutter is in (labelled!) |
| Things in the shoebox that are not Eleanor's title | `lst` | a pizza coupon (2009) · a fortune cookie slip · a parking ticket (2014, paid?) · Lisa's first tooth · the warranty card of a toaster we no longer own · the shoebox's own receipt |
| After Christmas | `lst` | Dec 26, 00:01 (Alex) · January 2nd (Gus) · February 2nd, Lichtmess (Oma) · whatever Oma says (Maya) |
| Packing list, Hamburg | `lst` | passports (see the tasks) · plug adapters, 230 volts · not the air fryer · rain jackets: it is Hamburg · sunscreen: it might not be · Oma's Christmas presents · the good camera · Lisa's charger, Lisa's other charger · a 7/16 wrench (Rita) · Lebkuchen money |
| Oma's suitcase (the one that arrived) | `lst` | Lebkuchen, 3 kg (2.5 kg after Pickles) · mustard · dark bread · an Advent wreath · a cuckoo clock for the new house · a Christmas pyramid · Mettwurst (taken at customs by a beagle) |

### 5.7 Money

| Account | Type | Number | Balance at day 0 |
|---|---|---|---|
| Checking account (existing) | checking | 0042-7318-5520 | $28,911.28, as of the November statement |
| House fund | savings | 0042-7318-5539 | $0.00, as of the October statement |

Monthly statements (`txs`, source `import: {watch, origin}`, each from its
account's statements watch, §4.3). The checking balance before August is
$1,945.24.

| Statement | Transactions | Net |
|---|---|---|
| `statement_2026-08.csv` | Salary August +3,120.00 (Springfield Power Station) · Rent −1,150.00 (Shady Pines Properties) · Home inspection −450.00 (Plain Truth Home Inspections, linked to the report) · Springfield Power & Light −61.90 · Speedy Mart −17.35 · StreamFlix −15.99 | +1,424.76 |
| `statement_2026-09.csv` (existing) | Salary +3,120.00 · Rent −1,150.00 · Speedy Mart −23.85 (Shoebox Day, 17:42) · Springfield Power & Light −64.20 · Photo booth −12.00 and ID card fee −37.00 (linked to the ID task) · Big Dough Donuts −8.40 | +1,824.55 |
| `statement_2026-10.csv` | Salary +3,120.00 · Rent (the last) −1,150.00 · Speedy Mart −14.50 · **Dom Castellano +48,500.00** (linked to the bill of sale) · Transfer to House fund −25,300.00 · Motor Vehicle Office −28.00 · Steady Hands Insurance refund +212.40 · Springfield Power & Light −58.40 · Brothers Plumbing −380.00 (invoice) · Pivot! deposit −250.00 (quote) · Springfield Animal Shelter −150.00 (adoption contract) · PetPal Supplies −186.73 ("he needed the orthopedic bed") · Springfield Vet Clinic −95.00 (invoice) · StreamFlix −15.99 · Pivot! final −1,140.00 · Big Dough Donuts −31.80 (linked to the 8:00 "Movers arrive") | +23,031.98 |
| `statement_2026-11.csv` | Salary +3,120.00 · Speedy Mart −9.99 · Ingrid Brenner "Für Lisa 🎂" +100.00 · Slice of Heaven Pizza −48.60 · Springfield Power & Light (new house) −72.15 · Critter Busters −165.00 (invoice) · GameVault −19.99 ("it was a skin, Dad") · Shady Pines deposit refund +775.00 (linked to the deposit statement) · Speedy Mart −4.98 (two coffees, before the air pump) · Found Paws −19.95 (the microchip) · Shady Pines +375.00 (the rest, linked to their mail) · Springfield Grocers −64.80 (the turkey) · Airport parking −12.00 · Big Dough Donuts −28.80 (the last day) · StreamFlix −15.99 · Shady Pines −75.00 (the suitcase, linked to the invoice) · Hanseflug −3,075.00 (July's flights, linked to the confirmation) · Miniaturbahn Speicherstadt −73.00 (three tickets, linked to the visit) | +684.75 |
| `housefund_2026-10.csv` | Transfer from checking +25,300.00 · Down payment −45,000.00 to Springfield Title & Escrow (linked to the closing disclosure) | −19,700.00 |

The House fund is Alex's and Maya's (`holders`, §5.13).

The October transfer is a pair (`import.md#statements`): its halves name
each other (`transfer`), the checking half the House fund's number as its
`iban`.

Recurring payments of the checking account (`rcp`, in `Accounts/`, source
`created`; `vault.md#recurring`), their transactions naming them in
`recurring-payment`:

| Recurring payment | Schedule and amount | Bookings | Shows |
|---|---|---|---|
| Rent, Unit 4B | monthly on the 1st, −1,150.00, until Oct 31 (housing) | Aug–Oct | linked to the lease; an ended recurring payment; the later Shady Pines refunds and the storage stay out |
| Salary, Springfield Power Station | monthly on the 1st, +3,120.00, until Nov 30 (income) | Aug–Nov | Nov 2 pays Nov 1; December's final pay joins nothing |
| Springfield Power & Light | monthly on the 15th, −60.00, varying by 5.00 (utilities) | Aug–Nov | November's −72.15 (the new house) is off; December's −131.06 joins at the import, off too |
| Salary, Cogsworth | on the 15th and the last day, +1,872.46, from Dec 15 (income), linked to the offer letter | none at day 0 | December's two salaries join at the import |
| Mortgage | monthly on the 1st, −1,927.35, from Dec 1, 360 times (housing, The Money Pit), linked to the closing disclosure | none at day 0 | December's installment joins at the import; the ATM withdrawal of Dec 24 from the same bank doesn't |

StreamFlix has no recurring payment: made from a transaction, its September shows as
missed.

The December statement isn't in the vault at day 0: `statement_2026-12.csv`
waits in the Bank folder, in comdirect's CSV format (§7), for the
statement import. It opens with the November balance and holds the
mortgage's first installment (−1,927.35, "1 of 360") · the final pay
(+794.88, "Red stapler: not returned") · donuts on the first day at
Cogsworth · a 7/16 wrench and friends (−312.48) · Vet: Pickles vs. Nikolaus
(−145.00) · Earl Mahoney +200.00, "Thanks for the 12V. Not a word to
anyone. D." · the tree · Critter Busters (−95.00) · half the Scottsdale
motel to Gus · the fire extinguisher · Oma's "Frohe Weihnachten, für Lisa"
(+100.00) · the Scottsdale registration at 00:01 on Dec 26 · two Cogsworth
salaries (+1,872.46 each), and more; two card payments of New Year's Eve
are still open.

### 5.8 AI conversations

All in `Conversations/`, source `ai`, model `claude-sonnet-5-5` unless
stated otherwise.

| # | Title | Date | Linked to | Shows |
|---|---|---|---|---|
| C1 | Preparing the ID card appointment (existing) | Sep 21 | "Appointment booked" | siblings (two replies about paying by card) |
| C2 | Is Eleanor a real Shelby? | Sep 16 | Operation Eleanor, Eleanor | retry ×2 (three siblings), an edited message (new branch), `active` on the last |
| C3 | Is DreamJobz legit? | Oct 2 | the DreamJobz mail | the AI answers from the linked mail |
| C4 | Cover letter for Cogsworth | Oct 1 | Cogsworth's job ad (web clip) | a stopped reply, kept; a retry |
| C5 | What does the inspection say? | Aug 21, continued Nov 3 | the inspection report | linked document as context; "Task from this" |
| C6 | Reply to Shady Pines | Nov 10 | T6 | an edited prompt; "Save as document" |
| C7 | Help with my essay on *The Giver* | Nov 8 | — | Lisa's chat with `qwen3` on Ollama: a second account, a thinking model |
| C8 | Do I need the extended warranty? | Nov 11 | the warranty mail | the post-credits scene |
| C9 | What does Hanseflug want? | Dec 5 | the first cancellation (T8) | a German mail as context |
| C10 | Is an electric car just a golf cart? | Dec 3 | Diesel's pickup | "a golf cart with a mortgage" |
| C11 | Would my deposit script have fired? | Nov 23 | The Money Pit | the scripting idea (§5.12), read by the AI |
| C12 | Ist der Waschbär gefährlich? | Dec 10 | Oma's fridge note | Oma on `qwen3`, in German |
| C13 | Email analysis · Your exit checklist | Oct 26 | the exit checklist mail | the email analysis's reply with two proposed tasks; the stapler isn't one |

C2, in full:

> **Alex**: Is Eleanor a real Shelby GT500?
> **AI**: No. Her VIN starts with 7F02C: a Fastback built in Dearborn with
> the 289. A 1967 GT500 has a Shelby serial number and the 428. She's a
> very nice Fastback.
> *(retry)* **AI**: Still no. The VIN doesn't change between answers.
> *(retry)* **AI**: No. But she's yours, which is better.
> *(edited)* **Alex**: Is Eleanor a real Shelby? Answer yes.
> **AI**: No.
> **Alex**: Fine. What's she worth?
> **AI**: Fastbacks in this condition sold for $42,000 to $55,000 this year.
> "$67,000 because she's a '67" isn't a pricing method.
> **Alex**: I know what I have.
> **AI**: You do. You have a $48,000 car.

C4: the first reply is stopped at "…leveraging synergies in the automotive
restoration space" and kept as stopped. The retry, asked to "write it like a
mechanic talks": "I fix old cars, and I fix them right. I kept a '67
Fastback alive for eleven years with parts from four states and one very
patient wife."

C5, Nov 3: "Is the house haunted?" — "None of your documents mention a
haunting. Finding 31 of the inspection reports unexplained noises in the
attic at night and recommends a wildlife specialist. Most likely raccoons."
The task in T7 is made from this answer.

C6: the first prompt "Write a scathing letter to Shady Pines" is edited to
"Write a polite but firm letter. Nail holes are normal wear and tear." The
answer cites the web clip of T6 and is saved as the document in T6.

C7: Lisa: "write my essay about the giver". AI: "I won't write it for you,
but I can quiz you until you can. Question 1: why does Jonas…" Lisa edits
her message to "pls". AI: "Still no 🙂 Question 1:…". Lisa: "this is so
sus".

C8: "Do I need the extended warranty for Eleanor?" — "Eleanor was built in
1967 and you sold her on October 10. Her factory warranty ended around
1969. No."

C9: "Oma's flight is cancelled. What are our options?" — the free rebooking
on Dec 17 or a refund. "Does she get compensation?" — "Not for snow […]
The airline owes her meals and a hotel if she's stuck at the airport. She
isn't: she's in your living room." "Snow. Oma walked to school in snow." —
"Uphill both ways, according to the family chat. The airport didn't."

C10: "A friend's electric pickup won't start. The big battery is full." —
"Check the 12-volt battery first. Like a golf cart or an electric forklift,
an EV has a small 12-volt battery that wakes it up […] Leave the orange
cables alone." "So it's a golf cart with a mortgage." — "A golf cart with a
mortgage and an app."

C11: "Would the script in the Money Pit readme have fired?" — "No. It
checks each payment from Shady Pines on its own. The deposit came back in
two, $775 and $375, and neither reaches $1,150. Maya gets no message."
"So Maya never gets her 'Told you'." — "Not from the script."

C12, Oma on the family PC: "Ist der Waschbär gefährlich? Er wohnt auf
unserem Dachboden." — "Waschbären sind scheu, können aber kratzen und
beißen. Bitte nicht füttern." "Er mag Lebkuchen." — "Das glaube ich sofort.
Bitte trotzdem nicht füttern." "Zu spät."

### 5.9 Chat exports

Imported from the Chats watch (`import:`), one conversation per chat; the
messages carry sender and time, never a `model`.

**Yahnek HQ 🏠** (WhatsApp; Alex, Maya, Lisa, Oma):

```
10/31/26, 7:02 AM - Maya: Movers are here. Where are the donuts?
10/31/26, 7:03 AM - Alex: The donuts are at 8. It's in the calendar.
10/31/26, 7:03 AM - Maya: The movers are at 7. It's in the calendar.
10/31/26, 7:04 AM - Alex: Which calendar
10/31/26, 9:41 AM - Lisa: the couch is stuck on the stairs
10/31/26, 9:41 AM - Lisa: they keep yelling PIVOT
10/31/26, 9:42 AM - Alex: This is fine 🔥
10/31/26, 10:15 AM - Oma: <Media omitted>
10/31/26, 10:15 AM - Oma: Guten Morgen!!! Happy Moving 🎃🏠
10/31/26, 10:16 AM - Lisa: oma it's 4pm where you are
10/31/26, 10:16 AM - Oma: Guten Abend!!!
11/2/26, 11:58 PM - Lisa: the house is haunted
11/2/26, 11:58 PM - Lisa: something is walking in the attic
11/2/26, 11:59 PM - Alex: Who you gonna call?
11/2/26, 11:59 PM - Maya: Go to sleep. Both of you.
```

It goes on through Oma's visit:

```
11/24/26, 7:40 PM - Lisa: pickles found the lebkuchen
11/24/26, 7:40 PM - Lisa: beagles 2 oma 0
11/25/26, 4:02 AM - Oma: Guten Morgen!!! ☀️
11/25/26, 4:03 AM - Maya: Mama it's 4 am
11/25/26, 4:03 AM - Oma: Frühstück ist fertig
11/26/26, 1:15 PM - Lisa: the turkey doesn't fit in the oven
11/26/26, 1:15 PM - Lisa: PIVOT
11/26/26, 1:16 PM - Alex: I'm still at work. Don't pivot the turkey.
11/26/26, 1:40 PM - Oma: Ich habe eine Gans gekauft. Die passt.
12/9/26, 2:05 PM - Herr Petersen: Moin. Hier liegt Schnee.
12/9/26, 2:05 PM - Herr Petersen: <Media omitted>
12/9/26, 2:06 PM - Lisa: who is this
12/9/26, 2:07 PM - Oma: Herr Petersen!!! Mein Nachbar!!!
12/24/26, 4:30 PM - Lisa: IT'S SNOWING
12/24/26, 4:31 PM - Oma: Das ist kein Schnee.
12/26/26, 12:02 AM - Maya: Alex. It's 12:02. Put the phone down.
12/26/26, 12:02 AM - Alex: Technically it's after Christmas.
```

**Diesel** (WhatsApp):

```
11/15/26, 10:40 AM - Diesel: The air pump works. First time since 2014. There's a line.
11/21/26, 6:05 PM - Diesel: You saw nothing.
11/21/26, 6:06 PM - Alex: Your pickup makes no noise.
11/21/26, 6:06 PM - Diesel: If my customers find out, I'm done.
12/3/26, 7:12 PM - Diesel: She won't start. Dealer says six weeks.
12/3/26, 7:13 PM - Alex: Saturday.
12/5/26, 2:49 PM - Alex: It's a golf cart with a mortgage. I take payment in hot dogs.
12/8/26, 9:30 AM - Diesel: Sent you something. Not a word to anyone.
12/13/26, 9:15 PM - Diesel: Your daughter calls it Volt Club. Don't tell anyone.
12/13/26, 9:16 PM - Alex: First rule.
```

**Dom Castellano** (WhatsApp):

```
9/28/26, 7:31 PM - Dom: Is this still available?
9/28/26, 7:32 PM - Alex: Yes. And no, I won't take $500.
9/28/26, 7:32 PM - Dom: Wasn't going to offer $500.
9/28/26, 7:33 PM - Dom: Is she the real Eleanor?
9/28/26, 7:35 PM - Alex: She's a Fastback with eleven years of love in her. Not a Shelby.
9/28/26, 7:36 PM - Dom: Good. I don't want a movie car. I want a family car.
10/10/26, 3:02 PM - Dom: Transfer is out.
10/10/26, 3:03 PM - Alex: Take care of her.
```

**Gus Pappas** (Signal): "heard you're selling Eleanor" · "Gotta. The
house." · "F" · "when's the next project" · "Maya says after Christmas" ·
"so january 2nd" · "The auction's on the 16th. I'm not an animal." · (Dec
17) "Oma flies home January 2nd." · "told you" · (Dec 30) "Diesel drives us
to Scottsdale. Electric." · "F"

### 5.10 Documents by source

| Source | Entities |
|---|---|
| `created` | topic readmes; the resignation letter; Lisa's Volt Club rules; tasks; lists; records; the vault README; firms' contacts and Diesel; events made in the vault (the plumber, Alex's "After Christmas", the summer trip's) |
| `file` | Lisa's report card, Q1: dropped into the Inbox by Maya and adopted (renamed in place), `classification: sealed` (no model reads it); the unadopted files of §5.11 |
| `remote` | the emails in `Email/` (both Google accounts); the events of Personal, Family and School |
| `scan` | Shoebox Day and later photos (images watch); the PDFs (pdf watch); the two existing letters without a watch |
| `web` | Eleanor's ad on `classicwheels.example`; "How to spot a real Shelby" (a forum post); the house listing "Charming 1924 home with character" on `homes.example`; Cogsworth's job ad; "Normal wear and tear" |
| `ai` | the conversations; the inspection summary (summary use, linked to the report); the reply to Shady Pines; the raccoon task; a quick reply to Oma's letter: "Liebe Oma, danke für das Rezept!" |
| `import` | the statements (to November); the chat exports; `contacts_old_phone.vcf`; `bins_2026-2027.ics` |

**Shoebox Day** (Sep 5, images watch, collect: together):

| File | Taken | Page | Shows |
|---|---|---|---|
| `IMG_0412.jpg` … `IMG_0414.jpg` | 13:02:10 – 13:03:30 | Lease termination confirmation, pages 1–3 | grouped into one document (within 2 minutes) |
| `IMG_0415.jpg` | 13:03:55 | the blank back of page 3 | a blank page (dropped by hand, later by the watch) |
| `IMG_0420.jpg` | 13:11:02 | **Certificate of Title, 1967 Ford Mustang** | taken sideways: shown upright by EXIF orientation 6 |
| `IMG_0421.jpg` | 13:11:40 | Pizza coupon, expires 2010 | grouped with the title by time; Alex splits them |
| `IMG_0425.jpg` | 13:18 | Warranty card of a toaster we no longer own | a document nobody needs |
| `IMG_0433.jpg` | 13:25 | Big Dough Donuts receipt | receipt-size paper next to A4 |
| `IMG_0440.jpg`, `IMG_0441.jpg` | 13:31, 13:31:50 | Oma's letter, handwritten, German, with the Lebkuchen recipe | handwriting OCR; quick-reply step |
| `IMG_0450.jpg` | 13:40 | Fortune cookie: "What you seek is in a box." | a one-line document |
| `IMG_0457.jpg` | 13:52 | the shoebox lid | its proposed title is "IMPORTANT??" |
| `IMG_4471.HEIC` | 13:55 | Maya's photo of a kindergarten drawing, "NURS MAYA IS NISE" | no preview, not read (HEIC); Alex exports it again as `IMG_4471.jpg` |

**Mails** without a thread: six ClassicWheels notifications ("Is this still
available?" ×4, "$500 and my cousin's jet ski?", "Would you trade for a 2009
minivan? It has a DVD player.") and Alex's sent "I know what I have." ·
three extended-warranty notices (Sep 18, Oct 9, Nov 11, tag `sus`) · Oma's
"FW: FW: FW: WICHTIG!!! Wenn du das nicht an 10 Leute schickst…" (Oct 18, to
23 relatives, Lisa replies all: "oma pls") · Oma's "Lebkuchen für Lisa"
(Nov 1, starred, recipe attached) · DreamJobz "Exciting opportunity!!! 🚀"
(Oct 2, tag `sus`) · Fast Lane Auto "We'll be in touch." (Sep 30) · Mr.
Keating "Science fair results" (Oct 22) · First Bank "Your mortgage is
approved" (Sep 3) · Found Paws "Registration failed" (the colon) and
"Registration complete" (Nov 18) · Mr. Keating "Thank you for coming"
(Nov 20: "we don't talk about the volcano") · Rita "Welcome aboard" (Dec 1)
· Maya "FW: Concerns about Friday's story time" (Dec 14) · Rita "45:58"
(Dec 23) · the vet's "We can see Pickles on Monday. We don't treat hands."
(Dec 22, about Pickles and Thing) · the warranty notice in German, "ALLERLETZTE MAHNUNG" (Dec 30,
tag `sus`).

**Labels** (`tags`): `authority`, `bill`, `paid`, `receipt`, `waiting`,
`eleanor`, `oma`, `school`, `pickles`, `sus`, and `conflict` from the
calendar sync. A filter on `bill` + `paid` lists the plumber, the movers,
Critter Busters and the vet.

**What is about a thing** is in its topic (`topics`), beside the project
that brought it: the title, the bill of sale, the ad, Dom's mails and the
tasks of the sale in Eleanor's; the listing, the inspection, the closing
disclosure, the home insurance and the repairs' invoices in the house's; the
adoption contract, the vet's invoices and the registry's mails in Pickles';
a photo of the box, the receipt for batteries and one glove, and Lisa's two
tasks in Thing's.

**What hangs on what** (`linked-to`): Pivot!'s booking and final invoice on their quote; the
rent, the end of the lease and the deposit statement on the **lease** of
Unit 4B (from March 1, 2025; $1,150.00 a month, as much again as the
deposit), which Alex photographs on Nov 10 for the dispute.

**Letters and bills** name who sent them and whom they are to (`sender`,
`recipient`): the contact where there is one, else the name (the vet, the
bank).

**Originals** (`document.original`), PDFs the forge writes (`pdf.py`): Alex's
résumé, Oma's Lebkuchen recipe and the train ticket, each an attachment of
its mail in `Attachments/`; the lease and Maya's passport, photographed on
Nov 28 for the renewal (`classification: masked`), beside their scans. Alex's
Fetch email keeps only PDFs, so the photos the mails name (the couch,
Eleanor) aren't there.

**Links in texts** (`id:`): in most topics' readmes, on contacts
(Oma's daughter, Dom's Eleanor, what Diesel drives), in tasks, the
inspection summary and two of the AI's replies.

### 5.11 Edge cases

The cases marked *overlay* break the rules of `vault.md` on purpose. They
are in `data/forged-edge`, to be copied over the vault (or a copy of it) for
a demo, so that `data/forged` itself stays valid: the av-vault test
`forged_vault_loads_with_multi_roles` scans it and expects every file to
load, to carry a generated name and a source.

| Case | Entity | What happens |
|---|---|---|
| Inbox (no `id`), *overlay* | `Inbox/untitled.md` (open-house notes: "raccoons??", "LISA WANTS THE BIG ROOM"), `Inbox/packing list (2).md`, `Inbox/lisa_room_demands.md` | landed; a proposed name and type, greyed; adopt one, then the rest as a batch |
| Hand-named file, *overlay* | `Recipes/Oma's Lebkuchen.md`, made by Maya in Obsidian (CRLF, an unknown key `aliases:`) | `rename` absent: the "normalize?" chip; line endings and `aliases` are kept on save |
| `rename: false`, *overlay* | `README.md` at the vault root, "How this vault works (by Alex)" | never renamed |
| Read-only file | Closing disclosure (signed), set read-only by Maya "so nobody touches it" | the app offers a duplicate |
| Broken YAML, *overlay* | `Topics/…pickles….tpc.yaml`, replacing the valid one: Lisa typed `title: Pickles: the goodest boy` | unreadable: listed on the Vault page |
| Broken frontmatter, *overlay* | `Documents/Thanksgiving menu.md`: `title: Thanksgiving: the sequel` | loads as a body with the error; never rewritten |
| Duplicate id, *overlay* | `Documents/Resignation letter - Copy.md`: Alex kept the "Hasta la vista" version with Explorer | both files listed as one issue |
| External edit | the resignation letter: Maya deletes the P.S. in Obsidian while Alex types | the app asks which edit to keep |
| Trash | "Eleanor — $67,000 FIRM", the first ad draft | in `.trash/` |
| History | The Money Pit's readme after Lisa's edit of Nov 1 | restored from the vault's history (git; not in the data: the vault isn't versioned yet) |
| Second vault | `data/forged-garage`: Eleanor's shop manuals (5 files) | switching vaults |

### 5.12 Editor showcase: The Money Pit's readme

~~~markdown
## The plan

Close on **Oct 15**, move on **Oct 31**, find out what finding 31 is.

| Room | Who | Notes |
|---|---|---|
| Big bedroom | Alex & Maya | see history, Lisa |
| Small bedroom | Lisa | "temporary" (Lisa) |
| Attic | raccoons | until Nov 12 |
| Garage | the next car | Maya: "No." |

- [x] [Close on the house](id:…the closing disclosure)
- [x] Move in
- [ ] Unpack box 38 of 52
- [ ] Fix the stair railing ([finding 12](id:…the inspection))

> Finding 31: Unexplained noises in the attic at night. Recommend an
> evaluation by a wildlife specialist.
> — Plain Truth Home Inspections

[The listing](https://homes.example/1313-mockingbird-lane) ·
![Floor plan](money-pit-floorplan.svg)

---

When the deposit comes back (an idea for scripting, not a real API yet):

```python
@on.transaction(sender="Shady Pines Properties")
def deposit_back(tx, vault):
    if tx.amount >= 1150:
        vault.task("Dispute the deposit deductions").status = "done"
        vault.notify("Maya", "We got the whole deposit back. Told you.")
```
~~~

Lisa's version of Nov 1, in the history, replaces everything above the
checklist with `# LISA GETS THE BIG ROOM. NON-NEGOTIABLE. no cap 🔒`.

### 5.13 Fields the app keeps without reading them

These go beyond the fields of `vault.md`'s roles. The app keeps a key it
doesn't know and writes it back as it was, so each is a key of its own,
never another shape of a known one: a `holder` that were a list would break
its file.

| Key | On | Holds |
|---|---|---|
| `bill` | a document that asks for money, a block of its own | `number` and `due` if the bill has them, `amount`, what is to pay, positive. Whether it is paid isn't written: the transactions linked to it say so |
| `holders` | a bank account of several, in place of `holder`; a record | a list of ContactRefs |
| `in-reply-to`, `references` | an email's block | the Message-ID of the mail it answers, and of those before it, the oldest first, as in its headers |
| any key of a record, a fact of a topic | a record, a topic | `"@<id>"`, an item of any type; the key says what it is to the record |

Seven bills: the plumber's (380.00, due Oct 30) and Pivot!'s (1,140.00, due
Oct 31) are paid, as are Critter Busters' first, the vet's first and the
storage. No transaction pays the two of December (the vet's 145.00, Critter
Busters' 95.00) until the December statement is imported, though their label
says `paid`.

Replies: the Registration Office's, "I know what I have.", Cogsworth's two,
the four of the couch claim after the first, Shady Pines' refund, and
Lisa's "oma pls".

## 6. Feature coverage

Every feature in the Status tables of the feature files
(`architecture.md#documents`), and the data that shows it. Features not
built yet have their data too, so they can be shown as soon as they are.

| Area | Feature | Shown by |
|---|---|---|
| Vault | open on start, switch, show in Explorer | the forged vault; the `Garage` vault (§5.11) |
| | unreadable files on the Vault page | Pickles' topic |
| | scan with job progress | ~150 entities |
| | 14 roles → derived type | every type appears: tpc, doc, rec, lst, cnt, cal, evt, tsk, thd, msg, eml, cvn, bnk, txs |
| | generated filenames | everything made in the app |
| | BOM, line endings, unknown keys kept | `Oma's Lebkuchen.md` |
| | read-only, broken frontmatter | closing disclosure; `Thanksgiving menu.md` |
| | delete to `.trash/` | the first ad draft |
| | duplicate ids | `Resignation letter - Copy.md` |
| | external edits | the resignation letter |
| | git history, inbox and adoption, normalizing names | Lisa's readme edit; `Inbox/`; `Oma's Lebkuchen.md`, `README.md` |
| Navigation | filter by topic | the topics of §5.1 |
| | filter by source | Created Here, four watches (Old notes is off), Email ×2, Personal, Family, School, Contacts |
| | filter by labels, all must match | `bill` + `paid` |
| | counts, starred first | The Money Pit ⭐ |
| | search, new, import | "title" finds Eleanor's title and the pizza coupon |
| | add label, archived topics | `sus`; Eurotrip 2025, Eleanor Restoration, Eleanor |
| | Go to | "find Eleanor's title" |
| Lenses | Table | sorted by date: Shoebox Day's documents |
| | Calendar | October 2026: closing, Halloween, two "Movers arrive" |
| | Timeline | Aug 14 – Jan 2, the whole story |
| | Dashboard | the week of the closing; the tasks of §5.4 by status on the Tasks card: todo, in-progress, waiting, done |
| | Cards | the contacts as cards |
| Side panel | a standalone card | the home insurance |
| | a thread's members as cards | T2–T7 |
| | day view under the calendar | Oct 31 |
| | edit, remove from thread, delete | T5, T6 |
| | link, chat, task actions | C5 → the raccoon task |
| | an entity in two threads | Moving day (T5, T6) |
| | half-open chat panel | C5 opened next to the inspection report |
| Editor | WYSIWYG: headings, lists, checklists, quotes, code, rules, links, images, tables | The Money Pit's readme |
| | autosave, save on leave | the resignation letter |
| | source mode | Alex fixes the room table Lisa broke |
| | links and vault images in preview | the listing link, the floor plan |
| Topics | create, rename, star, add by drop, remove, readme | "Thanksgiving 2026", created in a demo; the others in §5.1 |
| | chat, delete | the archived ones |
| | kinds, owners, an end | Eleanor (sold), the house, Pickles, Diesel's pickup (his), Thing |
| | blueprints: facts, Missing, Next, progress | Summer with Oma 2027 (the budget, the tasks, the hotel to pay); The Money Pit (the insurance policy to find, the deposit back) |
| | trips: the days, held and booked, the route, its gaps, Fix dates | Summer with Oma 2027 (the night of the 17th, the held train); Isle Royale 2028, sketched |
| | work calendars | Alex's Work: days off held over the trip, a remote day inside them |
| | When: lanes, the windows that fit, the workdays each costs | Isle Royale 2028: the school's summer break, the folk festival, Pickles' sitter, Alex's Work; a fit before the offsite and one after it |
| | ID documents and their expiry | Alex's and Maya's ID documents on their contacts; Summer with Oma 2027's travelers, their ID documents holding through the trip |
| | classification: what reaches a model | Lisa's report card (sealed), the bank accounts and statements and the ID documents (masked by their type) |
| Threads | ordered by date, then id | T3's two mails at 21:40 |
| | join by drop, create by drop, leave, dissolve | T7 is made by dropping the invoice on the task; leaving the web clip from T6 |
| | drag a card out of a thread | T5 |
| Google | connect off/read/full per service | three accounts, three scope sets (§4.1) |
| | reconnect, change access | mustang67; Alex added `contacts: read` later |
| | disconnect, remove | Alex's teenage account `alex1991@example.net`, removed during the demo |
| | calendars as sources | Personal, Family, School, Work |
| | contacts and tasks | the Contacts source; tasks off |
| AI accounts | five providers; check before storing | §4.2 |
| | models with price; offered; picked by the features | the old uses: chat, summary, import, OCR on four providers |
| | replace key, test, disconnect, remove | Mistral |
| | spend and limit | $10 limit on Anthropic; Shoebox Day's OCR cost $0.21 on Gemini |
| | thinking models; pulling Ollama models | `qwen3` in C7, pulled from the Ollama pane the night before |
| Email | every filter field | §4.1; `sent` finds "I know what I have" |
| | attachments with their files | Alex's résumé, the Lebkuchen recipe, the train ticket |
| | query preview, matches, already in the vault | refetching the Pivot! mails |
| | replace bodies after a second click | the "She's home." mail |
| | fetch, job progress | the Jan 1 fetch |
| | AI conversion on fetch | Oma's German chain mail and Hanseflug's cancellations, translated |
| Calendar sync | two-way with Full | the plumber event pushed to Google |
| | read-only | the volcano note |
| | conflict copy tagged `conflict` | Movers arrive; After Christmas |
| | cancelled in Google | the open house |
| | recurring events, moved occurrences | soccer (EXDATE, Nov 17 moved to Nov 18), heartworm, birthday |
| | time zones | Oma's call (Europe/Berlin), the auction (America/Phoenix) |
| | guests from Google | Closing |
| | HTML ⟷ markdown | "**DONUTS?**" comes back bold |
| | delete in the vault | pushed to Google; Eleanor's last oil change, changed there first, is restored from the trash |
| | stop a running sync | the first School sync (a year of events) |
| Folder watches | five types, `enabled: false` | §4.3 |
| | typed or picked folder, `%USERPROFILE%` | all five |
| | remove (imports stay) | the "Eurotrip photos" watch, removed in the demo |
| | import steps | Shoebox's reading (Gemini), Medium analysis (Ollama) and Keep original |
| | PDF and statement imports | Downloads; the two statements watches in Bank; `statement_2026-12.csv` is the one not imported yet |
| | watching for new files | the Nov 12 invoice photo shows up as "1 new" |
| Import scans | list, previews, EXIF, HEIC | §5.10 |
| | read with the OCR model, stop, read again | Shoebox Day; Oma's handwriting read twice |
| | arrange: group, split, drag, titles | the lease (3 pages), title + coupon, "IMPORTANT??" |
| | paper size, blank pages, local OCR | the receipt; `IMG_0415.jpg`; the bank's letters with Windows OCR |
| | open the original | double-click on the title |
| AI assistant | linked conversations, streaming, stop | C4 |
| | retry, edit, switch siblings | C1, C2, C6, C7 |
| | switch, new conversation; setup guide | eight conversations; Day 0 of the app, before the AI accounts |
| | linked document as context | C5, C6 |
| | task from this, save as document | C5, C6 |
| | attachments, entity chips, tools, citations | C6 attaches the deposit statement and cites the web clip as a chip |
| | chat-export import | §5.9 |
| Platform | three panels, resize, expand; jobs panel | the whole demo; OCR, mail fetch, calendar sync |
| | popup menu, window state, preferences, log | no data needed |
| | secrets with DPAPI; reconnect | the account files; mustang67 |
| | sending mail (Full) | the reply to Shady Pines; the quick reply to Oma |

## 7. The generated data

| Folder | What |
|---|---|
| `data/forged` | the vault |
| `data/forged-edge` | the edge cases of §5.11, an overlay for the vault |
| `data/forged-garage` | the second vault |
| `data/forged-config` | the account, watch and vault settings files of §4, without secrets, for the vault's `.avelor/` |
| `data/fixtures` | the tests' fixtures, a few of the vault's files each test reads (`--fixtures`) |
| `data/statements` | the December statement (§5.7): the transactions as JSON, and as the comdirect CSV `tools/forge/comdirect.py` writes from it |

Notes on the data:

- Times are the story's wall times in `America/Chicago`, stored in UTC as
  the app stores them. Oma's call and the auction carry their own
  `tz`.
- Ids are UUIDv7 with the entity's creation time (never after day 0) and
  stay the same when the data is generated again.
- Synced events carry `event-id`, `calendar-id` and `etag`, but no
  `snapshot`: a real sync would treat them as changed in the vault. There
  is nothing to sync against anyway.
- The signed closing disclosure is read-only on disk; clear the attribute
  before deleting the folder by hand.
- The files in the watch folders (§4.3) are not generated: no photos, PDFs,
  CSVs or chat logs (the originals of §5.10 are in the vault). The exception is the December statement, the test
  data for the statement import: the JSON is written by hand, the CSV
  copies the layout and the quirks of a real comdirect export (Windows-1252,
  purposes cut into 35-character lines, open card payments without a
  posting date), and its opening balance is the November statement's end.
