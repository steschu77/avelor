//! The vault's bank accounts for every feature that asks about one: whether an
//! entity is one, a new one, its currency, and transactions by the statement
//! they are in.

use std::path::Path;

use av_utils::error::Error;
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{BankAccount, Bare, Roles, Source};
use av_vault::schema::layout;
use av_vault::vault::Index;
use serde::Deserialize;

use crate::app::App;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// A bank account's types (`bank-account.type`).
pub(crate) const ACCOUNT_TYPES: [&str; 3] = ["checking", "savings", "credit-card"];

// ----------------------------------------------------------------------------
/// Whether `id` is a bank account in the vault.
pub(crate) fn is_account(app: &App, id: Id) -> bool {
    app.vault
        .index()
        .get(&id)
        .is_some_and(|doc| doc.roles().bank_account.is_some())
}

// ----------------------------------------------------------------------------
/// A new bank account's fields (`create_watch`'s `new_account`): its name,
/// number and type, which it needs, and its bank.
#[derive(Deserialize)]
pub(crate) struct NewAccount {
    #[serde(default)]
    title: String,
    #[serde(default)]
    number: String,
    #[serde(rename = "type", default)]
    account_type: String,
    #[serde(default)]
    bank: String,
}

// ----------------------------------------------------------------------------
/// A new bank account in `Accounts/` with the fields of `new`; its id, or
/// why there is none, with what to tell the page. Nothing is written
/// without its name, number and type.
pub(crate) fn new_account(app: &mut App, new: NewAccount) -> Result<Id, (Error, Text)> {
    let invalid = |arg: &str, text: Text| {
        let arg = arg.to_string();
        (Error::InvalidArgument { arg }, text)
    };
    let Some(title) = some(&new.title) else {
        return Err(invalid("title", Text::new("bank.enter_name")));
    };
    let Some(number) = some(&new.number) else {
        return Err(invalid("number", Text::new("bank.enter_number")));
    };
    if !ACCOUNT_TYPES.contains(&new.account_type.as_str()) {
        return Err(invalid("type", Text::new("bank.choose_type")));
    }
    let account = BankAccount {
        account_type: Some(new.account_type),
        number: Some(number),
        bank: some(&new.bank),
        ..BankAccount::default()
    };
    let roles = Roles {
        bank_account: Some(account),
        ..Roles::default()
    };
    let source = Source::Created(Bare::default());
    let doc = Document::create(
        roles,
        source,
        title,
        Vec::new(),
        FileFormat::YAML,
        app.now(),
    );
    let created =
        app.edit(|index, changes| index.create(doc, Path::new(layout::BANK_ACCOUNTS), changes));
    created.map_err(|e| {
        log::warn!("Could not write the new bank account: {e}");
        (e, Text::new("bank.create_failed"))
    })
}

// ----------------------------------------------------------------------------
/// `text` trimmed, if anything is left.
pub(crate) fn some(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

// ----------------------------------------------------------------------------
/// The currency of the bank account `account`, empty if it names none.
pub(crate) fn currency_of(index: &Index, account: Option<Id>) -> String {
    let account = account.and_then(|id| index.get(&id));
    let block = account.and_then(|d| d.roles().bank_account.as_ref());
    block.and_then(|b| b.currency.clone()).unwrap_or_default()
}

// ----------------------------------------------------------------------------
/// `cents` with two decimals and `currency`, as a model reads money: the
/// agent's rows, a placeholder filled in (`ai::policy::fill`).
pub(crate) fn money_text(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02} {currency}", abs / 100, abs % 100)
        .trim_end()
        .to_string()
}

// ----------------------------------------------------------------------------
/// `items` grouped by their statement's id, the statements in the order
/// they first come.
pub(crate) fn by_statement<T>(items: impl IntoIterator<Item = (Id, T)>) -> Vec<(Id, Vec<T>)> {
    let mut statements: Vec<(Id, Vec<T>)> = Vec::new();
    for (id, item) in items {
        match statements.iter_mut().find(|(s, _)| *s == id) {
            Some((_, items)) => items.push(item),
            None => statements.push((id, vec![item])),
        }
    }
    statements
}
