//! The tools on a vault: what a model on this PC and one in the cloud get.

use av_llm::ToolCall;
use av_utils::id::Id;
use serde_json::{Value, json};

use super::handles::Handles;
use super::run::Outcome;
use super::tools::{self, Ctx, Work};
use crate::ai::context::Gate;
use crate::ai::policy::Placeholders;
use crate::ai::related::Own;
use crate::app::catalog_key;
use crate::testing::Harness;

const ACCOUNT: &str = "01955b3b-ca80-7fef-afbe-46d15556d9a1";
const RENT: &str = "01a05bdf-f8c0-72e2-9833-76b178de839f";
const FEE: &str = "01a0d314-5440-7f08-9d18-a0c75bd9e696";
const LEASE: &str = "01a0e1cc-a24c-7490-82fe-e75669985b60";
const DIARY: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
const TRAVEL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b62";
const TAXI: &str = "01a0e1cc-a24c-7490-82fe-e75669985b63";

// ----------------------------------------------------------------------------
/// A vault with a checking account and two statements of it, a travel
/// account in another currency, a weekly event with a day cancelled, a
/// task, a lease with sections, and a sealed note linked to it.
fn vault(name: &str) -> Harness {
    let statement = |month: &str, transactions: &str| {
        format!(
            "title: {month}\nstatement:\n  account: {ACCOUNT}\n  transactions:\n{transactions}\navelor:\n  id: {}",
            Id::generate()
        )
    };
    let september = statement(
        "September",
        &format!(
            "  - id: {RENT}\n    date: 2026-09-01\n    amount: -1150.0\n    receiver: Shady Pines\n    title: Rent September\n  - id: {FEE}\n    date: 2026-09-02\n    amount: -4.9\n    title: Account fee\n"
        ),
    );
    let october = statement(
        "October",
        &format!(
            "  - id: {}\n    date: 2026-10-01\n    amount: -1150.0\n    receiver: Shady Pines\n    title: Rent October\n  - id: {}\n    date: 2026-10-02\n    amount: -30.0\n    status: pending\n    receiver: Bakery\n",
            Id::generate(),
            Id::generate()
        ),
    );
    let files = [
        (
            "Accounts/checking.bnk.yaml",
            format!(
                "title: Checking\nbank-account:\n  type: checking\n  currency: EUR\navelor:\n  id: {ACCOUNT}\n"
            ),
        ),
        (
            "Accounts/travel.bnk.yaml",
            format!(
                "title: Travel\nbank-account:\n  type: checking\n  currency: USD\navelor:\n  id: {TRAVEL}\n"
            ),
        ),
        (
            "Accounts/travel-oct.txs.yaml",
            format!(
                "title: Travel October\nstatement:\n  account: {TRAVEL}\n  transactions:\n  - id: {TAXI}\n    date: 2026-10-03\n    amount: -42.5\n    receiver: Cab Co\n    title: Ride\n    memo: Airport\navelor:\n  id: {}\n",
                Id::generate()
            ),
        ),
        ("Accounts/sep.txs.yaml", september),
        ("Accounts/oct.txs.yaml", october),
        (
            "Calendar/standup.md",
            format!(
                "---\ntitle: Standup\nevent:\n  start: 2026-10-05T08:00:00Z\n  tz: Europe/Berlin\n  schedule:\n  - RRULE:FREQ=WEEKLY;BYDAY=MO\n  exceptions:\n  - original: 2026-10-12T08:00:00Z\n    status: cancelled\navelor:\n  id: {}\n---\n",
                Id::generate()
            ),
        ),
        (
            "Tasks/rent.md",
            format!(
                "---\ntitle: Pay the rent\ntask:\n  status: todo\n  due: 2026-10-07\navelor:\n  id: {}\n---\n",
                Id::generate()
            ),
        ),
        (
            "Documents/lease.md",
            format!(
                "---\ntitle: Lease\ndocument: {{}}\navelor:\n  id: {LEASE}\n---\n# Rent\n\n1150 EUR a month.\n\n# Notice\n\nThree months.\n"
            ),
        ),
        (
            "Notes/diary.md",
            format!(
                "---\ntitle: Diary\nlinked-to: {LEASE}\navelor:\n  id: {DIARY}\n  classification: sealed\n---\nDear diary.\n"
            ),
        ),
    ];
    Harness::with_vault(name, &files)
}

// ----------------------------------------------------------------------------
/// The tool `name` called with `args` for a model on this PC (`local`) or
/// in the cloud, the model shown `handles`; the placeholders it gave.
fn call(
    h: &Harness,
    local: bool,
    handles: &mut Handles,
    name: &str,
    args: Value,
) -> (Outcome, Placeholders) {
    let default = h.app.settings.classification();
    let gate = Gate {
        local,
        default: &default,
    };
    let mut given = Placeholders::new();
    let mut ctx = Ctx {
        index: h.app.vault.index(),
        gate: &gate,
        handles,
        given: &mut given,
        own: &Own::default(),
    };
    let call = ToolCall {
        id: "c1".to_string(),
        name: name.to_string(),
        arguments: args,
    };
    let Work::Now(outcome) = tools::start(&mut ctx, &call) else {
        panic!("{name} runs at once");
    };
    (outcome, given)
}

// ----------------------------------------------------------------------------
#[test]
fn money_comes_whole_on_this_pc_and_as_placeholders_to_the_cloud() {
    let h = vault("agent-money");
    let mut handles = Handles::default();
    let args = json!({ "party": "shady" });
    let (rows, _) = call(&h, true, &mut handles, "money_transactions", args.clone());
    let lines: Vec<&str> = rows.text.lines().collect();
    assert_eq!(lines.len(), 2, "{}", rows.text);
    assert_eq!(
        lines,
        [
            "2026-10-01 · e1 · -1150.00 EUR · Shady Pines · Rent October · on e2",
            "2026-09-01 · e3 · -1150.00 EUR · Shady Pines · Rent September · on e2",
        ],
        "newest first, each on its account"
    );
    assert_eq!(rows.read[1], Id::parse(RENT).unwrap());
    assert_eq!(rows.searched.as_deref(), Some("transactions · shady"));

    let expression = json!({ "expression": "(e1 + e3) / 2" });
    let (average, _) = call(&h, true, &mut handles, "calculate", expression);
    assert_eq!(average.text, "= -1150.00 EUR (2 transactions)\n");

    // A statement is masked by its kind: its values stay on this PC.
    let mut handles = Handles::default();
    let (rows, given) = call(&h, false, &mut handles, "money_transactions", args);
    assert!(
        !rows.text.contains("1150") && !rows.text.contains("Shady"),
        "{}",
        rows.text
    );
    assert!(rows.text.contains(" · e1 · {"), "{}", rows.text);
    assert!(!given.is_empty());
    assert_eq!(
        rows.left_out,
        [
            "\u{201C}October\u{201D}: its personal values as placeholders",
            "\u{201C}September\u{201D}: its personal values as placeholders"
        ]
    );
    let expression = json!({ "expression": "e1 + e3" });
    let (total, _) = call(&h, false, &mut handles, "calculate", expression);
    assert!(total.failed);
    assert_eq!(total.text, "e1's amount stays on the user's PC.");
}

// ----------------------------------------------------------------------------
/// What a link to `id` is called to a model, `local` or not, that has the
/// placeholders `given`.
fn name_of(h: &Harness, local: bool, given: &mut Placeholders, id: &str) -> Option<String> {
    let default = h.app.settings.classification();
    let gate = Gate {
        local,
        default: &default,
    };
    let ctx = Ctx {
        index: h.app.vault.index(),
        gate: &gate,
        handles: &mut Handles::default(),
        given,
        own: &Own::default(),
    };
    tools::name_of(&ctx, Id::parse(id).unwrap())
}

// ----------------------------------------------------------------------------
#[test]
fn a_links_name_tells_a_model_nothing_new() {
    let h = vault("agent-names");
    let mut given = Placeholders::new();
    let mut named = |local: bool, id: &str| name_of(&h, local, &mut given, id);
    assert_eq!(named(false, LEASE).as_deref(), Some("Lease"));
    assert_eq!(named(false, DIARY), None, "sealed");
    assert_eq!(named(true, RENT).as_deref(), Some("Shady Pines"));
    assert_eq!(named(true, FEE).as_deref(), Some("Account fee"));
    assert_eq!(named(false, RENT), None, "masked, its row never shown");

    let mut handles = Handles::default();
    let (_, mut given) = call(&h, false, &mut handles, "money_transactions", json!({}));
    let mut named = |id: &str| name_of(&h, false, &mut given, id);
    assert_eq!(named(RENT).as_deref(), Some("{september-receiver}"));
    assert_eq!(named(FEE).as_deref(), Some("{september-title}"));
    assert_eq!(
        tools::label("Lease [draft]").as_deref(),
        Some("Lease \\[draft\\]")
    );
    assert_eq!(tools::label(" "), None);
}

// ----------------------------------------------------------------------------
#[test]
fn calculate_takes_each_handle_as_its_amount() {
    let h = vault("agent-calculate");
    let mut handles = Handles::default();
    let (by_memo, _) = call(
        &h,
        true,
        &mut handles,
        "money_transactions",
        json!({ "party": "airport" }),
    );
    assert_eq!(
        by_memo.text,
        "2026-10-03 · e1 · -42.50 USD · Cab Co · Ride · \u{201C}Airport\u{201D} · on e2\n",
        "the party's words match the memo too"
    );
    call(&h, true, &mut handles, "money_transactions", json!({}));
    let [rent, fee, taxi, account] =
        [RENT, FEE, TAXI, ACCOUNT].map(|id| handles.of(Id::parse(id).unwrap()));
    let mut calculate = |expression: String| {
        let args = json!({ "expression": expression });
        call(&h, true, &mut handles, "calculate", args).0
    };
    let total = calculate(format!("{rent} + {fee} + {rent}"));
    assert_eq!(total.text, "= -2304.90 EUR (2 transactions)\n");
    assert_eq!(calculate("12 / 5".to_string()).text, "= 2.40\n");
    for (expression, refused) in [
        (
            format!("{rent} + {taxi}"),
            "These transactions are in different currencies: work them out apart.".to_string(),
        ),
        (
            format!("{account} * 2"),
            format!("{account} is no transaction: use numbers and transactions' handles."),
        ),
        (
            "e99 - 1".to_string(),
            "e99 is no transaction: use numbers and transactions' handles.".to_string(),
        ),
        (format!("{fee} / 0"), "Division by zero.".to_string()),
    ] {
        let outcome = calculate(expression);
        assert!(outcome.failed);
        assert_eq!(outcome.text, refused);
    }
}

// ----------------------------------------------------------------------------
#[test]
fn the_agenda_gives_a_series_on_its_days_and_a_task_on_its_due_day() {
    let h = vault("agent-agenda");
    let mut handles = Handles::default();
    let args = json!({ "from": "2026-10-05", "to": "2026-10-18" });
    let (agenda, _) = call(&h, true, &mut handles, "vault_agenda", args);
    let text = &agenda.text;
    assert!(
        text.contains("2026-10-05 08:00Z Europe/Berlin · e1 · event · Standup"),
        "{text}"
    );
    assert!(
        text.contains("2026-10-07 · e2 · task · Pay the rent (todo)"),
        "{text}"
    );
    assert!(!text.contains("2026-10-12"), "cancelled: {text}");
    assert_eq!(agenda.read.len(), 2);

    let args = json!({ "from": "2026-10-05", "to": "2027-03-01" });
    let (refused, _) = call(&h, true, &mut handles, "vault_agenda", args);
    assert!(refused.failed, "{}", refused.text);
}

// ----------------------------------------------------------------------------
#[test]
fn the_agenda_gives_a_series_it_cannot_read_on_its_first_day() {
    let event = |title: &str, start: &str| {
        format!(
            "---\ntitle: {title}\nevent:\n  start: {start}\n  schedule:\n  - RRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1\navelor:\n  id: {}\n---\n",
            Id::generate()
        )
    };
    let files = [
        (
            "Calendar/payroll.md",
            event("Payroll", "2026-09-30T08:00:00Z"),
        ),
        ("Calendar/closing.md", event("Closing", "2026-09-30")),
    ];
    let h = Harness::with_vault("agent-agenda-unread", &files);
    let mut handles = Handles::default();
    let mut agenda = |from: &str, to: &str| {
        let args = json!({ "from": from, "to": to });
        call(&h, true, &mut handles, "vault_agenda", args).0.text
    };

    let text = agenda("2026-09-28", "2026-10-31");
    let note = "(repeats by a rule Avelor can't read: its other days are missing here) \u{b7}";
    assert!(
        text.contains(&format!("2026-09-30 08:00Z {note}")),
        "{text}"
    );
    assert!(text.contains(&format!("2026-09-30 {note}")), "{text}");
    assert_eq!(text.matches("2026-").count(), 4, "{text}");

    let text = agenda("2026-10-01", "2026-10-31");
    assert!(text.contains("Nothing on these days."), "{text}");
}

// ----------------------------------------------------------------------------
#[test]
fn an_item_comes_as_its_file_with_its_links_through_the_gate() {
    let h = vault("agent-get");
    let mut handles = Handles::default();
    let lease = handles.of(Id::parse(LEASE).unwrap());
    let (file, _) = call(
        &h,
        false,
        &mut handles,
        "vault_get",
        json!({ "item": lease }),
    );
    assert!(
        file.text
            .starts_with("e1, a document of the user's, as its file")
            && file.text.contains("Three months."),
        "{}",
        file.text
    );
    assert!(
        file.text
            .contains("Links:\n1 item left out: its classification keeps it from you."),
        "the sealed diary: {}",
        file.text
    );
    assert_eq!(file.left_out, ["\u{201C}Diary\u{201D} (sealed)"]);
    assert_eq!(file.read, [Id::parse(LEASE).unwrap()]);

    let args = json!({ "item": "e1", "section": "notice" });
    let (section, _) = call(&h, false, &mut handles, "vault_get", args);
    assert!(
        section.text.contains("# Notice") && !section.text.contains("1150 EUR"),
        "{}",
        section.text
    );
    let args = json!({ "item": "e1", "section": "Deposit" });
    let (refused, _) = call(&h, false, &mut handles, "vault_get", args);
    assert_eq!(
        refused.text,
        "No section Deposit: its headings are Rent; Notice."
    );

    let diary = handles.of(Id::parse(DIARY).unwrap());
    let (kept, _) = call(
        &h,
        true,
        &mut handles,
        "vault_get",
        json!({ "item": diary }),
    );
    assert_eq!(
        kept.text,
        "e2 is left out: its classification keeps it from you."
    );
    let (unknown, _) = call(&h, true, &mut handles, "vault_get", json!({ "item": "e9" }));
    assert!(unknown.failed);
    assert_eq!(
        unknown.text,
        "No e9 in this conversation: handles come from results."
    );
}

// ----------------------------------------------------------------------------
#[test]
fn an_attachment_and_its_email_name_each_other() {
    let files = [
        (
            "Email/a.md",
            format!("---\ntitle: Rent rise\nemail: {{}}\navelor:\n  id: {LEASE}\n---\nSee it.\n"),
        ),
        (
            "Attachments/b.md",
            format!(
                "---\ntitle: New lease\ndocument:\n  attached-to: {LEASE}\navelor:\n  id: {DIARY}\n---\nRent.\n"
            ),
        ),
    ];
    let h = Harness::with_vault("agent-attached", &files);
    let mut handles = Handles::default();
    let mut get = |id: &str| {
        let item = handles.of(Id::parse(id).unwrap());
        call(
            &h,
            false,
            &mut handles,
            "vault_get",
            json!({ "item": item }),
        )
        .0
        .text
    };
    let email = get(LEASE);
    assert!(email.contains("attached: "), "{email}");
    assert!(!email.contains("linked from"), "{email}");
    let bill = get(DIARY);
    assert!(bill.contains("attached to: "), "{bill}");
    assert!(!bill.contains("attached-to"), "the id isn't given: {bill}");
}

// ----------------------------------------------------------------------------
#[test]
fn related_items_come_as_rows_with_why_through_the_gate() {
    let files = [
        (
            "Documents/lease.md",
            format!("---\ntitle: Lease\ndocument: {{}}\navelor:\n  id: {LEASE}\n---\nRent.\n"),
        ),
        (
            "Notes/keys.md",
            format!(
                "---\ntitle: Keys\nlinked-to: {LEASE}\navelor:\n  id: {}\n---\nThe spare key is with   the\nneighbour.\n",
                Id::generate()
            ),
        ),
        (
            "Records/deposit.rec.yaml",
            format!(
                "title: Deposit\nlinked-to: {LEASE}\nrecord: {{}}\niban: DE89 3704\navelor:\n  id: {}\n  classification: masked\n",
                Id::generate()
            ),
        ),
        (
            "Notes/diary.md",
            format!(
                "---\ntitle: Diary\nlinked-to: {LEASE}\navelor:\n  id: {DIARY}\n  classification: sealed\n---\nDear diary.\n"
            ),
        ),
    ];
    let h = Harness::with_vault("agent-related", &files);
    let mut handles = Handles::default();
    handles.of(Id::parse(LEASE).unwrap());
    let args = json!({ "item": "e1" });
    let (outcome, _) = call(&h, false, &mut handles, "vault_related", args);
    let text = &outcome.text;
    assert!(
        text.starts_with("What relates to e1, each with why:\n"),
        "{text}"
    );
    assert!(
        text.contains("Keys (linked)\n  \u{201C}The spare key is with the neighbour.\u{201D}\n"),
        "{text}"
    );
    assert!(
        text.contains("Deposit (linked) (personal: its values stay on the user's PC)\n"),
        "{text}"
    );
    assert!(
        !text.contains("DE89") && !text.contains("Dear diary"),
        "{text}"
    );
    assert!(
        text.ends_with("1 item left out: its classification keeps it from you."),
        "{text}"
    );
    assert_eq!(outcome.left_out, ["\u{201C}Diary\u{201D} (sealed)"]);
    assert!(outcome.read.is_empty(), "rows aren't read");

    // What relates to an item kept out would tell of it.
    let diary = handles.of(Id::parse(DIARY).unwrap());
    let (outcome, _) = call(
        &h,
        false,
        &mut handles,
        "vault_related",
        json!({ "item": diary }),
    );
    assert_eq!(
        outcome.text,
        format!("{diary} is left out: its classification keeps it from you.")
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_masked_documents_first_line_names_it_to_no_model_elsewhere() {
    let id = Id::generate();
    let text = |class: &str| {
        format!(
            "---\ndocument: {{}}\navelor:\n  id: {id}\n  classification: {class}\n---\nDiagnosis: flu\n"
        )
    };
    for (class, local, told) in [
        ("masked", false, false),
        ("masked", true, true),
        ("open", false, true),
    ] {
        let name = format!("agent-first-line-{class}-{local}");
        let h = Harness::with_vault(&name, &[("Documents/a.md", text(class))]);
        let named = name_of(&h, local, &mut Placeholders::new(), &id.to_string());
        let expected = told.then(|| "Diagnosis: flu".to_string());
        assert_eq!(named, expected, "{class}, on this PC: {local}");
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_topic_is_found_and_named_as_the_project_the_tools_say() {
    const FLAT: &str = "01a0e1cc-a24c-7490-82fe-e75669985b64";
    let topic = format!("---\ntitle: Flat\ntopic: {{}}\navelor:\n  id: {FLAT}\n---\n");
    let note = format!(
        "---\ntitle: Flat lease\ntopics: {FLAT}\ndocument:\n  type: contract\navelor:\n  id: {LEASE}\n---\n"
    );
    let files = [("Topics/flat.md", topic), ("Documents/lease.md", note)];
    let h = Harness::with_vault("agent-topic", &files);
    let index = h.app.vault.index();
    let default = h.app.settings.classification();
    let gate = Gate {
        local: true,
        default: &default,
    };
    let (mut handles, mut given) = (Handles::default(), Placeholders::new());
    let mut ctx = Ctx {
        index,
        gate: &gate,
        handles: &mut handles,
        given: &mut given,
        own: &Own::default(),
    };
    let rows = index
        .all()
        .iter()
        .filter_map(|entry| Some((catalog_key(entry.local())?, None)))
        .collect();
    let args = json!({ "words": "flat", "kinds": ["project"] });
    let Ok(search) = super::vault::search(&ctx, &args) else {
        panic!("project is a kind");
    };
    let found = super::vault::found(&mut ctx, search, Ok(rows));
    assert!(
        found.text.contains("e1 \u{b7} project \u{b7} Flat"),
        "{}",
        found.text
    );
    assert!(!found.text.contains("Flat lease"), "{}", found.text);
}
