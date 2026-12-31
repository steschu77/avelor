//! The model's tools (assistant.md#tools): each declared once, with its name,
//! description and arguments; and what their results share: rows of text,
//! handles for ids, a budget, the gate.

use std::borrow::Cow;

use av_llm::{Tool, ToolCall};
use av_utils::datetime::{Date, DateTime};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::md_writer::plain_to_markdown;
use av_vault::vault::Index;
use serde_json::{Value, json};

use super::handles::Handles;
use super::run::Outcome;
use super::{money, vault};
use crate::ai::context::{self, Gate};
use crate::ai::policy::{self, Placeholders, Reach};
use crate::ai::related::Own;
use crate::texts::Text;

/// The characters one result holds at most, about 1,500 tokens.
pub const BUDGET: usize = 6_000;

// ----------------------------------------------------------------------------
/// A tool as the registry declares it.
pub struct Spec {
    pub name: &'static str,
    /// For the model: what it does, what a result means, when to use
    /// another.
    pub description: &'static str,
    /// Its arguments: a flat JSON schema.
    pub schema: fn() -> Value,
    /// What the reply's step line says while it runs.
    pub doing: fn() -> Text,
}

const DATE: &str = "A day, YYYY-MM-DD.";

/// Every tool a model may be offered.
pub const TOOLS: [Spec; 6] = [
    Spec {
        name: "vault_search",
        description: "Find items in the user's vault (documents, emails, notes, events, \
            tasks, contacts, records, projects, statements) by words. Every word must occur \
            in an item, so give one to three distinctive words, such as a name or a subject \
            (\"plumbing\", \"lease renewal\"), not a question. Filter by kinds, a project, \
            labels or a date range (an item's own date: an email's day, an event's start). \
            Returns a row per item: its handle, kind, date, title, and where the words are. \
            For payments use money_transactions; for what is due on which day, \
            vault_agenda.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "words": {"type": "string", "description": "The words to look for."},
                    "kinds": {"type": "array", "items": {"type": "string"},
                        "description": "Only these kinds: document, email, note, event, task, \
                            contact, record, project, statement, list."},
                    "project": {"type": "string", "description": "Only items of this project: its handle."},
                    "labels": {"type": "array", "items": {"type": "string"},
                        "description": "Only items with all of these labels."},
                    "from": {"type": "string", "description": DATE},
                    "to": {"type": "string", "description": DATE},
                    "page": {"type": "integer", "description": "The page of rows, from 1."},
                },
                "required": ["words"],
            })
        },
        doing: || Text::new("chat.doing_search"),
    },
    Spec {
        name: "vault_get",
        description: "Read one item by its handle: its fields (YAML) and its text, then its \
            links, each with a handle: what it is linked to, its projects, its thread, its \
            attachments, and what links to it. A thread gives its messages as rows. A long \
            text comes in sections: ask for one by its heading with `section`.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "item": {"type": "string", "description": "The item's handle, such as e7."},
                    "section": {"type": "string", "description": "A heading of its text, for that section only."},
                },
                "required": ["item"],
            })
        },
        doing: || Text::new("chat.doing_get"),
    },
    Spec {
        name: "vault_related",
        description: "The items related to one by its handle: what it links to and what \
            links to it, its thread's other messages, its projects' other items, and items \
            from the same sender, nearest in date first. Returns a row per item: its handle, \
            kind, date, title, why it is related, and the start of its text. The item the \
            user is asking about comes with its related items already.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "item": {"type": "string", "description": "The item's handle, such as e7."},
                },
                "required": ["item"],
            })
        },
        doing: || Text::new("chat.doing_related"),
    },
    Spec {
        name: "vault_agenda",
        description: "The events and tasks between two days: an event on each day of its \
            series, a task on its due day. For what is planned, due or happened on certain \
            days. At most 92 days at a time.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "from": {"type": "string", "description": DATE},
                    "to": {"type": "string", "description": "The last day, YYYY-MM-DD; a week after `from` if left out."},
                },
                "required": ["from"],
            })
        },
        doing: || Text::new("chat.doing_agenda"),
    },
    Spec {
        name: "money_transactions",
        description: "The bank transactions of the user's statements, newest first, each \
            with its party, filtered by account, by party or what for, and by a date range. \
            Amounts are negative for money out. For totals give the transactions' handles to \
            calculate: never add up amounts yourself.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "account": {"type": "string", "description": "Only this bank account: its handle."},
                    "party": {"type": "string", "description": "Only transactions with these words \
                        in their party's name, title or memo: a name (\"Shady Pines\") or what \
                        for (\"deposit\"); or a contact's handle."},
                    "from": {"type": "string", "description": DATE},
                    "to": {"type": "string", "description": DATE},
                    "page": {"type": "integer", "description": "The page of rows, from 1."},
                },
            })
        },
        doing: || Text::new("chat.doing_transactions"),
    },
    Spec {
        name: "calculate",
        description: "Work out an expression with + - * / and parentheses. Its operands are \
            numbers and transactions' handles, each standing for its amount (negative for \
            money out), such as \"e3 + e7 + e9\" or \"(e3 + e7) / 2\". Use it for every \
            total, average or difference.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "expression": {"type": "string", "description": "The expression, such as e3 + e7."},
                },
                "required": ["expression"],
            })
        },
        doing: || Text::new("chat.doing_calculate"),
    },
];

// ----------------------------------------------------------------------------
/// The tool named `name`.
pub fn spec(name: &str) -> Option<&'static Spec> {
    TOOLS.iter().find(|spec| spec.name == name)
}

// ----------------------------------------------------------------------------
/// The tools named `names`, as a request offers them.
pub fn offered(names: &[&str]) -> Vec<Tool> {
    names
        .iter()
        .filter_map(|name| spec(name))
        .map(|spec| Tool {
            name: spec.name.to_string(),
            description: spec.description.to_string(),
            schema: (spec.schema)(),
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// What a tool reads: the vault as the index has it now, through `gate`.
pub struct Ctx<'a> {
    pub index: &'a Index,
    pub gate: &'a Gate<'a>,
    pub handles: &'a mut Handles,
    /// The conversation's placeholders, and those the run gave.
    pub given: &'a mut Placeholders,
    /// The user as a sender (`ai::related`).
    pub own: &'a Own,
}

// ----------------------------------------------------------------------------
/// What running a call takes.
pub enum Work {
    Now(Outcome),
    /// The search's words, read on the catalog's thread, then `vault::found`.
    Search(vault::Search),
}

// ----------------------------------------------------------------------------
/// Start the tool `call`.
pub fn start(ctx: &mut Ctx, call: &ToolCall) -> Work {
    let args = &call.arguments;
    let outcome = match call.name.as_str() {
        "vault_search" => match vault::search(ctx, args) {
            Ok(search) => return Work::Search(search),
            Err(refused) => refused,
        },
        "vault_get" => vault::get(ctx, args),
        "vault_related" => vault::related(ctx, args),
        "vault_agenda" => vault::agenda(ctx, args),
        "money_transactions" => money::transactions(ctx, args),
        "calculate" => money::calculate(ctx, args),
        name => Outcome::failed(format!("No tool {name}.")),
    };
    Work::Now(outcome)
}

// ----------------------------------------------------------------------------
/// The text argument `key`, if given and not blank.
pub fn text(args: &Value, key: &str) -> Option<String> {
    let text = match args.get(key)? {
        Value::String(text) => text.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

// ----------------------------------------------------------------------------
/// The list argument `key`: a list, or one text.
pub fn list(args: &Value, key: &str) -> Vec<String> {
    match args.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => text(args, key).into_iter().collect(),
    }
}

// ----------------------------------------------------------------------------
/// The day argument `key`, or what to tell the model.
pub fn day(args: &Value, key: &str) -> Result<Option<Date>, Outcome> {
    let Some(text) = text(args, key) else {
        return Ok(None);
    };
    match DateTime::from_iso8601(&text) {
        Ok(date) => Ok(Some(date.date)),
        Err(_) => Err(Outcome::failed(format!(
            "`{key}` is no day: write it as 2026-03-01."
        ))),
    }
}

// ----------------------------------------------------------------------------
/// The range of `from` and `to`, or what to tell the model.
pub fn range(args: &Value) -> Result<(Option<Date>, Option<Date>), Outcome> {
    let (from, to) = (day(args, "from")?, day(args, "to")?);
    if let (Some(from), Some(to)) = (from, to)
        && from > to
    {
        return Err(Outcome::failed("`from` is after `to`."));
    }
    Ok((from, to))
}

// ----------------------------------------------------------------------------
/// The page argument, from 1.
pub fn page(args: &Value) -> usize {
    let page = match args.get("page") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    };
    page.unwrap_or(1).max(1) as usize
}

// ----------------------------------------------------------------------------
/// The item the handle argument `key` names, or what to tell the model.
pub fn item(ctx: &Ctx, args: &Value, key: &str) -> Result<Id, Outcome> {
    let Some(handle) = text(args, key) else {
        return Err(Outcome::failed(format!("Give `{key}`: an item's handle.")));
    };
    ctx.handles.id(&handle).ok_or_else(|| {
        Outcome::failed(format!(
            "No {handle} in this conversation: handles come from results."
        ))
    })
}

// ----------------------------------------------------------------------------
/// The label of a link to `id` the model gave none, in markdown: an item's
/// title, a transaction as `money::name_of`; `None` if it has none or is
/// kept from the model, which reads the reply again with the next question.
pub fn name_of(ctx: &Ctx, id: Id) -> Option<String> {
    match ctx.index.get(&id) {
        Some(doc) if reach(ctx, doc) == Reach::Nothing => None,
        Some(doc) => label(&title_for(ctx, doc)),
        None => money::name_of(ctx, id),
    }
}

// ----------------------------------------------------------------------------
/// `name` as a link's label, if it has any text.
pub fn label(name: &str) -> Option<String> {
    let label = plain_to_markdown(name).trim().to_string();
    (!label.is_empty()).then_some(label)
}

// ----------------------------------------------------------------------------
/// The title the model is told `doc` by: the one shown, which may be its
/// text's first line, only where the text reaches the model too.
fn title_for<'a>(ctx: &Ctx, doc: &'a Document) -> Cow<'a, str> {
    match reach(ctx, doc) {
        Reach::Whole => doc.shown_title(),
        Reach::Placeholders | Reach::Nothing => Cow::Borrowed(doc.stored_name()),
    }
}

// ----------------------------------------------------------------------------
/// How far `doc` reaches the model.
pub fn reach(ctx: &Ctx, doc: &Document) -> Reach {
    policy::reach(&policy::class_of(doc, ctx.gate.default), ctx.gate.local)
}

// ----------------------------------------------------------------------------
/// A row naming `doc`: its handle, kind, date if `dated`, and title;
/// `None` if it is left out, which `outcome` then names.
pub fn row(ctx: &mut Ctx, doc: &Document, outcome: &mut Outcome, dated: bool) -> Option<String> {
    if reach(ctx, doc) == Reach::Nothing {
        outcome.left_out.push(context::left_out(doc, ctx.gate));
        return None;
    }
    let mut row = format!(
        "{} · {}",
        ctx.handles.of(doc.id()),
        context::kind_word(doc.kind())
    );
    if let Some(date) = doc.date().filter(|_| dated) {
        row.push_str(&format!(" · {}", date.date.as_iso8601()));
    }
    row.push_str(&format!(" · {}", title_for(ctx, doc)));
    Some(row)
}

// ----------------------------------------------------------------------------
/// What a result says of the items the gate kept from the model.
pub fn kept_line(left_out: usize) -> Option<String> {
    match left_out {
        0 => None,
        1 => Some("1 item left out: its classification keeps it from you.".to_string()),
        n => Some(format!(
            "{n} items left out: their classification keeps them from you."
        )),
    }
}

// ----------------------------------------------------------------------------
/// `rows`, as many as fit the budget from the start of `page` (`per` a
/// page), then what is left.
pub fn paged(rows: &[String], page: usize, per: usize) -> String {
    let start = (page - 1) * per;
    if start >= rows.len() && !rows.is_empty() {
        let pages = rows.len().div_ceil(per);
        return format!("There are only {pages} pages.");
    }
    let mut out = String::new();
    let mut shown = 0;
    for row in rows.iter().skip(start).take(per) {
        if out.len() + row.len() > BUDGET {
            break;
        }
        out.push_str(row);
        out.push('\n');
        shown += 1;
    }
    let more = rows.len() - start - shown;
    if more > 0 && shown == per {
        out.push_str(&format!("{more} more: page {}\n", page + 1));
    } else if more > 0 {
        out.push_str(&format!("{more} more, cut to fit: narrow the search\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn every_tool_is_declared_once_with_a_flat_schema() {
        let names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
        let tools = offered(&names);
        assert_eq!(tools.len(), TOOLS.len());
        for tool in tools {
            assert_eq!(names.iter().filter(|n| **n == tool.name).count(), 1);
            assert_eq!(tool.schema["type"], "object", "{}", tool.name);
            for (key, property) in tool.schema["properties"].as_object().unwrap() {
                assert!(property.get("type").is_some(), "{}.{key}", tool.name);
                assert!(property.get("oneOf").is_none(), "{}.{key}", tool.name);
            }
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn arguments_are_read_leniently_and_refused_in_words() {
        let args = json!({"kinds": "email", "page": "2", "from": "2026-03-01", "to": "2026-02-01"});
        assert_eq!(list(&args, "kinds"), ["email"]);
        assert_eq!(page(&args), 2);
        assert_eq!(page(&json!({"page": 0})), 1);
        assert_eq!(range(&args).unwrap_err().text, "`from` is after `to`.");
        let wrong = day(&json!({"to": "March"}), "to").unwrap_err();
        assert_eq!(wrong.text, "`to` is no day: write it as 2026-03-01.");
        assert!(wrong.failed);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rows_come_by_the_page_and_say_what_is_left() {
        let rows: Vec<String> = (1..=5).map(|n| format!("row {n}")).collect();
        assert_eq!(paged(&rows, 1, 2), "row 1\nrow 2\n3 more: page 2\n");
        assert_eq!(paged(&rows, 3, 2), "row 5\n");
        assert_eq!(paged(&rows, 4, 2), "There are only 3 pages.");
    }
}
