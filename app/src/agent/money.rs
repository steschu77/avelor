//! The tools over the bank transactions (vault.md#statement):
//! `money_transactions` lists them, `money_sums` adds them up, so a sum
//! comes from the host, never from a model's arithmetic.

use std::collections::BTreeMap;

use av_utils::datetime::Date;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::Transaction;
use av_vault::shared::ContactRef;
use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::run::Outcome;
use super::tools::{self, Ctx, iso};
use crate::ai::context;
use crate::ai::policy::{self, Reach};

/// The rows of a page.
const PAGE: usize = 25;

// ----------------------------------------------------------------------------
/// Which transactions a call wants.
struct Filter {
    account: Option<Id>,
    /// A contact's id, or the words of a name.
    party: Option<Party>,
    words: Vec<String>,
    from: Option<Date>,
    to: Option<Date>,
    query: String,
}

enum Party {
    Contact(Id),
    Words(Vec<String>),
}

// ----------------------------------------------------------------------------
/// A transaction the filter keeps, with its statement.
struct Found<'a> {
    tx: &'a Transaction,
    statement: &'a Document,
    account: Option<Id>,
}

// ----------------------------------------------------------------------------
fn filter(ctx: &Ctx, args: &Value) -> Result<Filter, Outcome> {
    let account = match tools::text(args, "account") {
        Some(_) => {
            let id = tools::item(ctx, args, "account")?;
            let is_account = ctx
                .index
                .get(&id)
                .is_some_and(|d| d.roles().bank_account.is_some());
            if !is_account {
                let handle = tools::text(args, "account").unwrap_or_default();
                return Err(Outcome::failed(format!("{handle} is no bank account.")));
            }
            Some(id)
        }
        None => None,
    };
    let party = tools::text(args, "party").map(|party| match ctx.handles.id(&party) {
        Some(id) => Party::Contact(id),
        None => Party::Words(words(&party)),
    });
    let words = tools::text(args, "words").map_or_else(Vec::new, |w| words(&w));
    let (from, to) = tools::range(args)?;
    let mut query = Vec::new();
    query.extend(tools::text(args, "party"));
    query.extend(tools::text(args, "words"));
    query.extend(from.map(|from| format!("from {}", iso(from))));
    query.extend(to.map(|to| format!("to {}", iso(to))));
    Ok(Filter {
        account,
        party,
        words,
        from,
        to,
        query: query.join(" · "),
    })
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

// ----------------------------------------------------------------------------
/// The transactions `filter` keeps, each once (a pending one a later
/// statement booked, as booked), newest first.
fn found<'a>(ctx: &Ctx<'a>, filter: &Filter) -> Vec<Found<'a>> {
    let mut by_id: BTreeMap<Id, Found<'a>> = BTreeMap::new();
    let mut without_id = Vec::new();
    for entry in ctx.index.all() {
        let Some(statement) = &entry.doc.roles().statement else {
            continue;
        };
        if filter.account.is_some_and(|a| statement.account != Some(a)) {
            continue;
        }
        for tx in &statement.transactions {
            if !keeps(ctx, filter, tx) {
                continue;
            }
            let found = Found {
                tx,
                statement: &entry.doc,
                account: statement.account,
            };
            match tx.id {
                Some(id) => {
                    let booked = by_id.get(&id).is_some_and(|f| !f.tx.is_pending());
                    if !booked {
                        by_id.insert(id, found);
                    }
                }
                None => without_id.push(found),
            }
        }
    }
    let mut all: Vec<Found> = by_id.into_values().chain(without_id).collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.tx.day()));
    all
}

// ----------------------------------------------------------------------------
fn keeps(ctx: &Ctx, filter: &Filter, tx: &Transaction) -> bool {
    let day = tx.day();
    let in_range = filter
        .from
        .is_none_or(|from| day.is_some_and(|d| d >= from))
        && filter.to.is_none_or(|to| day.is_some_and(|d| d <= to));
    let text = format!(
        "{} {}",
        tx.title.as_deref().unwrap_or_default(),
        tx.memo.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    let has_words = filter.words.iter().all(|w| text.contains(w));
    let party = match &filter.party {
        None => true,
        Some(Party::Contact(id)) => tx.party() == Some(&ContactRef::Id(*id)),
        Some(Party::Words(words)) => {
            let name = format!(
                "{} {}",
                party_name(ctx, tx),
                tx.title.as_deref().unwrap_or_default()
            );
            let name = name.to_lowercase();
            words.iter().all(|w| name.contains(w))
        }
    };
    in_range && has_words && party
}

// ----------------------------------------------------------------------------
/// The other side's name: its contact's title, or the name the bank gave.
fn party_name(ctx: &Ctx, tx: &Transaction) -> String {
    match tx.party() {
        Some(ContactRef::Id(id)) => ctx
            .index
            .get(id)
            .map(|d| d.title().to_string())
            .unwrap_or_default(),
        Some(ContactRef::Name(name)) => name.clone(),
        None => String::new(),
    }
}

// ----------------------------------------------------------------------------
/// The other side as a row names it: a contact with its handle.
fn party_of(ctx: &mut Ctx, tx: &Transaction) -> String {
    match tx.party() {
        Some(ContactRef::Id(id)) => match ctx.index.get(id) {
            Some(contact) if tools::reach(ctx, contact) != Reach::Nothing => {
                format!("{} ({})", contact.title(), ctx.handles.of(*id))
            }
            _ => "a contact kept from you".to_string(),
        },
        Some(ContactRef::Name(name)) => name.clone(),
        None => String::new(),
    }
}

// ----------------------------------------------------------------------------
/// The currency of the bank account `account`.
fn currency(ctx: &Ctx, account: Option<Id>) -> String {
    let account = account.and_then(|id| ctx.index.get(&id));
    let block = account.and_then(|d| d.roles().bank_account.as_ref());
    block.and_then(|b| b.currency.clone()).unwrap_or_default()
}

// ----------------------------------------------------------------------------
/// `cents` with two decimals, and `currency`.
fn money(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02} {currency}", abs / 100, abs % 100)
        .trim_end()
        .to_string()
}

// ----------------------------------------------------------------------------
/// `money_transactions`: the transactions a filter keeps, a row each.
pub fn transactions(ctx: &mut Ctx, args: &Value) -> Outcome {
    let filter = match filter(ctx, args) {
        Ok(filter) => filter,
        Err(refused) => return refused,
    };
    let found = found(ctx, &filter);
    let page = tools::page(args);
    let mut outcome = Outcome {
        searched: Some(
            format!("transactions · {}", filter.query)
                .trim_end_matches(" · ")
                .to_string(),
        ),
        ..Default::default()
    };
    let mut rows = Vec::new();
    let mut left_out = 0;
    for f in &found {
        let on_page = rows.len() / PAGE + 1 == page;
        let row = match tools::reach(ctx, f.statement) {
            Reach::Nothing => {
                left_out += 1;
                outcome
                    .left_out
                    .push(context::left_out(f.statement, ctx.gate));
                continue;
            }
            Reach::Placeholders if on_page => masked_row(ctx, f, &mut outcome),
            Reach::Whole if on_page => whole_row(ctx, f, filter.account.is_none()),
            _ => String::new(), // on another page: only counted
        };
        if on_page && let Some(id) = f.tx.id {
            outcome.read.push(id);
        }
        rows.push(row);
    }
    let mut text = if rows.is_empty() {
        "No transactions match: try another party, fewer words, or a wider range.\n".to_string()
    } else {
        tools::paged(&rows, page, PAGE)
    };
    text.extend(tools::kept_line(left_out));
    outcome.text = text;
    outcome
}

// ----------------------------------------------------------------------------
fn whole_row(ctx: &mut Ctx, f: &Found, with_account: bool) -> String {
    let tx = f.tx;
    let handle = tx.id.map(|id| ctx.handles.of(id)).unwrap_or_default();
    let day = tx.day().map(iso).unwrap_or_default();
    let amount = money(tx.cents().unwrap_or_default(), &currency(ctx, f.account));
    let mut row = format!("{day} · {handle} · {amount} · {}", party_of(ctx, tx));
    if let Some(title) = &tx.title {
        row.push_str(&format!(" · {title}"));
    }
    if let Some(memo) = tx.memo.as_ref().filter(|m| Some(*m) != tx.title.as_ref()) {
        row.push_str(&format!(" · \u{201C}{memo}\u{201D}"));
    }
    if tx.is_pending() {
        row.push_str(" (pending)");
    }
    if tx.transfer.is_some() {
        row.push_str(" (between the user's accounts)");
    }
    if with_account && let Some(account) = f.account.and_then(|id| ctx.index.get(&id)) {
        row.push_str(&format!(" · on {}", ctx.handles.of(account.id())));
    }
    row
}

// ----------------------------------------------------------------------------
/// The row of a transaction of a statement whose values stay on this PC:
/// placeholders the reply shows filled (`ai::policy`).
fn masked_row(ctx: &mut Ctx, f: &Found, outcome: &mut Outcome) -> String {
    let handle = f.tx.id.map(|id| ctx.handles.of(id)).unwrap_or_default();
    let Ok(tx) = serde_yaml_ng::to_value(f.tx) else {
        return format!("{handle} · its values are kept from you");
    };
    let mut value = Yaml::Mapping(Default::default());
    value["statement"] = Yaml::Mapping(Default::default());
    value["statement"]["transactions"] = Yaml::Sequence(vec![tx]);
    let doc = f.statement;
    if policy::with_placeholders(&mut value, doc.id(), doc.title(), ctx.given).is_none() {
        return format!("{handle} · its values are kept from you");
    }
    let note = context::left_out_values(doc);
    if !outcome.left_out.contains(&note) {
        outcome.left_out.push(note);
    }
    let tx = &value["statement"]["transactions"][0];
    let field = |key: &str| {
        tx.get(key)
            .and_then(Yaml::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let party = if f.tx.amount.is_some_and(|a| a < 0.0) {
        "receiver"
    } else {
        "sender"
    };
    format!(
        "{} · {handle} · {} · {} · {}",
        field("date"),
        field("amount"),
        field(party),
        field("title")
    )
}

// ----------------------------------------------------------------------------
/// `money_sums`: the transactions a filter keeps, summed by month, party or
/// account.
pub fn sums(ctx: &mut Ctx, args: &Value) -> Outcome {
    let filter = match filter(ctx, args) {
        Ok(filter) => filter,
        Err(refused) => return refused,
    };
    let by = tools::text(args, "by").unwrap_or_else(|| "month".to_string());
    if !["month", "party", "account"].contains(&by.as_str()) {
        return Outcome::failed("`by` is month, party or account.");
    }
    let mut outcome = Outcome {
        searched: Some(
            format!("sums by {by} · {}", filter.query)
                .trim_end_matches(" · ")
                .to_string(),
        ),
        ..Default::default()
    };
    // (group, currency) → (cents, count)
    let mut groups: BTreeMap<(String, String), (i64, usize)> = BTreeMap::new();
    let mut totals: BTreeMap<String, (i64, usize)> = BTreeMap::new();
    let (mut pending, mut masked, mut sealed) = (0, 0, 0);
    for f in found(ctx, &filter) {
        let reach = tools::reach(ctx, f.statement);
        if reach != Reach::Whole {
            if reach == Reach::Placeholders {
                masked += 1;
            } else {
                sealed += 1;
            }
            let note = context::left_out(f.statement, ctx.gate);
            if !outcome.left_out.contains(&note) {
                outcome.left_out.push(note);
            }
            continue;
        }
        if f.tx.is_pending() {
            pending += 1;
            continue;
        }
        let Some(cents) = f.tx.cents() else { continue };
        let group = match by.as_str() {
            "month" => {
                f.tx.day()
                    .map(|d| iso(d)[..7].to_string())
                    .unwrap_or_default()
            }
            "party" => {
                let name = party_of(ctx, f.tx);
                if name.is_empty() {
                    f.tx.title.clone().unwrap_or_default()
                } else {
                    name
                }
            }
            _ => match f.account.and_then(|id| ctx.index.get(&id)) {
                Some(account) => format!("{} ({})", account.title(), ctx.handles.of(account.id())),
                None => String::new(),
            },
        };
        let currency = currency(ctx, f.account);
        let sum = groups.entry((group, currency.clone())).or_default();
        *sum = (sum.0 + cents, sum.1 + 1);
        let total = totals.entry(currency).or_default();
        *total = (total.0 + cents, total.1 + 1);
    }
    let mut lines: Vec<String> = groups
        .iter()
        .map(|((group, currency), (cents, n))| {
            format!("{group} · {} · {}", money(*cents, currency), count(*n))
        })
        .collect();
    if lines.is_empty() {
        lines.push(
            "No transactions to sum: try another party, fewer words, or a wider range.".to_string(),
        );
    }
    for (currency, (cents, n)) in &totals {
        lines.push(format!(
            "Total · {} · {}",
            money(*cents, currency),
            count(*n)
        ));
    }
    if pending > 0 {
        lines.push(format!("{} pending, not counted", count(pending)));
    }
    if masked > 0 {
        lines.push(format!(
            "{} left out: personal, their values stay on the user's PC; \
             money_transactions lists them",
            count(masked)
        ));
    }
    if sealed > 0 {
        lines.push(format!(
            "{} left out: their classification keeps them from you",
            count(sealed)
        ));
    }
    let text = lines.join("\n");
    outcome.text = tools::paged(
        &text.lines().map(str::to_string).collect::<Vec<_>>(),
        1,
        usize::MAX,
    );
    outcome
}

fn count(n: usize) -> String {
    if n == 1 {
        "1 transaction".to_string()
    } else {
        format!("{n} transactions")
    }
}
