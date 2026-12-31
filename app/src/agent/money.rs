//! The tools over the bank transactions (vault.md#statement):
//! `money_transactions` lists them, `calculate` works out an expression
//! over their handles, so a total comes from the host, never from a
//! model's arithmetic or an amount it copied.

use std::collections::{BTreeMap, BTreeSet};

use av_utils::datetime::Date;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::Transaction;
use av_vault::shared::ContactRef;
use serde_json::Value;
use serde_yaml_ng::Value as Yaml;

use super::calc;
use super::run::Outcome;
use super::tools::{self, Ctx};
use crate::ai::context;
use crate::ai::policy::{self, Reach};
use crate::bank_accounts::{currency_of, money_text};

/// The rows of a page: few enough that rows with a bank's long memos fit
/// `tools::BUDGET`.
const PAGE: usize = 25;

// ----------------------------------------------------------------------------
/// Which transactions a call wants; all by default.
#[derive(Default)]
struct Filter {
    account: Option<Id>,
    /// A contact's id, or words of the party's name, the title or the memo.
    party: Option<Party>,
    from: Option<Date>,
    to: Option<Date>,
    query: String,
}

// ----------------------------------------------------------------------------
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
    let (from, to) = tools::range(args)?;
    let mut query = Vec::new();
    query.extend(tools::text(args, "party"));
    query.extend(from.map(|from| format!("from {}", from.as_iso8601())));
    query.extend(to.map(|to| format!("to {}", to.as_iso8601())));
    Ok(Filter {
        account,
        party,
        from,
        to,
        query: query.join(" · "),
    })
}

// ----------------------------------------------------------------------------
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
        let Some(statement) = &entry.doc().roles().statement else {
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
                statement: entry.doc(),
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
    let party = match &filter.party {
        None => true,
        Some(Party::Contact(id)) => match tx.party() {
            // Either may name a contact merged into another (`contact.merged`).
            Some(ContactRef::Id(party)) => {
                let kept = |id| ctx.index.get(id).map(Document::id);
                party == id || kept(party).is_some_and(|p| Some(p) == kept(id))
            }
            _ => false,
        },
        Some(Party::Words(words)) => {
            let text = format!(
                "{} {} {}",
                party_name(ctx, tx),
                tx.title.as_deref().unwrap_or_default(),
                tx.memo.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            words.iter().all(|w| text.contains(w))
        }
    };
    in_range && party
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
/// The label of a link to the transaction `id` (`tools::name_of`): its other
/// side, else its title; of a statement whose values stay on this PC, the
/// placeholder the conversation has for it.
pub fn name_of(ctx: &Ctx, id: Id) -> Option<String> {
    let all = found(ctx, &Filter::default());
    let f = all.iter().find(|f| f.tx.id == Some(id))?;
    match tools::reach(ctx, f.statement) {
        Reach::Whole => {
            let party = match f.tx.party() {
                Some(ContactRef::Id(contact)) => tools::name_of(ctx, *contact),
                Some(ContactRef::Name(name)) => tools::label(name),
                None => None,
            };
            party.or_else(|| tools::label(f.tx.title.as_deref()?))
        }
        Reach::Placeholders => [party_key(f.tx), "title"].iter().find_map(|key| {
            let path = format!("statement.transactions.{id}.{key}");
            let mut given = ctx.given.iter();
            let (name, _) = given.find(|(_, p)| p.entity == f.statement.id() && p.path == path)?;
            Some(format!("{{{name}}}"))
        }),
        Reach::Nothing => None,
    }
}

// ----------------------------------------------------------------------------
/// The key of the side `Transaction::party` is.
fn party_key(tx: &Transaction) -> &'static str {
    if tx.amount.is_some_and(|amount| amount < 0.0) {
        "receiver"
    } else {
        "sender"
    }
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
        "No transactions match: try fewer or other words for the party, or a wider range.\n"
            .to_string()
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
    let day = tx.day().map(Date::as_iso8601).unwrap_or_default();
    let currency = currency_of(ctx.index, f.account);
    let amount = money_text(tx.cents().unwrap_or_default(), &currency);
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
    if policy::with_placeholders(&mut value, doc.id(), doc.stored_name(), ctx.given).is_none() {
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
    format!(
        "{} · {handle} · {} · {} · {}",
        field("date"),
        field("amount"),
        field(party_key(f.tx)),
        field("title")
    )
}

// ----------------------------------------------------------------------------
/// `calculate`: an expression over numbers and transactions' handles, each
/// handle its transaction's amount as the vault has it; a booked one's, if
/// the model saw it pending.
pub fn calculate(ctx: &mut Ctx, args: &Value) -> Outcome {
    let Some(expr) = tools::text(args, "expression") else {
        return Outcome::failed("Give `expression`, such as e3 + e7.");
    };
    let all = found(ctx, &Filter::default());
    let by_id: BTreeMap<Id, &Found> = all
        .iter()
        .filter_map(|f| f.tx.id.map(|id| (id, f)))
        .collect();
    let mut currencies = BTreeSet::new();
    let mut used = BTreeSet::new();
    let ctx = &*ctx;
    let value = calc::evaluate(&expr, &mut |handle| {
        let no = || format!("{handle} is no transaction: use numbers and transactions' handles.");
        let id = ctx.handles.id(handle).ok_or_else(no)?;
        let f = by_id.get(&id).ok_or_else(no)?;
        match tools::reach(ctx, f.statement) {
            Reach::Whole => {}
            Reach::Placeholders => {
                return Err(format!("{handle}'s amount stays on the user's PC."));
            }
            Reach::Nothing => return Err(format!("{handle} is kept from you.")),
        }
        let cents =
            f.tx.cents()
                .ok_or_else(|| format!("{handle} has no amount."))?;
        currencies.insert(currency_of(ctx.index, f.account));
        used.insert(id);
        Ok(cents as f64 / 100.0)
    });
    let value = match value {
        Ok(value) => value,
        Err(wrong) => return Outcome::failed(wrong),
    };
    if currencies.len() > 1 {
        return Outcome::failed(
            "These transactions are in different currencies: work them out apart.",
        );
    }
    let currency = currencies.pop_first().unwrap_or_default();
    let mut text = format!(
        "= {}",
        money_text((value * 100.0).round() as i64, &currency)
    );
    if !used.is_empty() {
        text.push_str(&format!(" ({})", count(used.len())));
    }
    text.push('\n');
    Outcome {
        text,
        ..Default::default()
    }
}

// ----------------------------------------------------------------------------
fn count(n: usize) -> String {
    if n == 1 {
        "1 transaction".to_string()
    } else {
        format!("{n} transactions")
    }
}
