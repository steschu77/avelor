//! What Google's accounts share (api.md#google): the page told of one, the end
//! of every sync, and disconnecting one
//! (`accounts::disconnect_account`). The accounts themselves:
//! `google::accounts`; connecting one: `google::sign_in`; the OAuth client
//! they sign in with: `google::oauth`; their calendars: `calendar::sources`.

use av_google::auth;
use av_utils::cancel::Cancel;
use av_utils::error::Error;
use av_utils::id::Id;

use crate::app::App;
use crate::google::accounts::Account;
use crate::protocol::Req;
use crate::texts::Text;

pub(crate) mod accounts;
pub(crate) mod contacts;
pub(crate) mod oauth;
pub(crate) mod sign_in;

// ----------------------------------------------------------------------------
/// Send `account` to the page: the `account` event.
pub fn post_account(app: &App, account: &Account) {
    app.post_event("account", account.meta());
}

// ----------------------------------------------------------------------------
/// Send the account `id` to the page, if there is one.
pub fn post(app: &App, id: Id) {
    if let Ok(account) = app.google.get(id) {
        post_account(app, account);
    }
}

// ----------------------------------------------------------------------------
/// Send the account `id` to the page, and its calendar entities, whose
/// access follows its sign-in, its access and its checked calendars
/// (`calendar::access`).
pub fn post_with_calendars(app: &App, id: Id) {
    post(app, id);
    app.access_changed(id);
}

// ----------------------------------------------------------------------------
/// Answer a request whose account has no client (`GoogleAccounts::connected`
/// failed): `not_found`, `not_connected`, or `unsupported` while the user's
/// own OAuth client isn't given.
pub fn refuse_account(req: Req, error: Error) {
    match error {
        Error::NotConnected => req.fail(error, Text::new("google.not_connected")),
        Error::Unsupported { .. } => req.fail(error, Text::new("google.no_client")),
        error => req.err(error),
    }
}

// ----------------------------------------------------------------------------
/// A sync of the account `id` ended (an email fetch, a calendar sync): its
/// `last_sync` is now, `record` notes what else it did (an email fetch's
/// `last_fetch`), the account file is saved, and the page gets the account.
/// A failed save is logged; what the sync wrote stays in the vault.
pub fn finish_sync(app: &mut App, id: Id, record: impl FnOnce(&mut Account)) {
    let updated = app.google.update(id, |account| {
        account.synced();
        record(account);
        true
    });
    match updated {
        Ok(_) => post(app, id),
        Err(e) => log::warn!("Saving the last sync of {id} failed: {e}"),
    }
}

// ----------------------------------------------------------------------------
/// The Google half of `disconnect_account`: revoke the token at Google
/// (best effort), then forget it but keep the account, marked
/// `disconnected`, so connecting the same Google account again keeps its
/// id. Answered after the `account` event, which also follows when the
/// token file couldn't be removed after the mark was written.
pub fn disconnect(app: &mut App, req: Req, id: Id) {
    let account = match app.google.get(id) {
        Ok(account) => account,
        Err(e) => return req.err(e),
    };
    log::info!(
        "Disconnecting {id} ({})",
        account.email().unwrap_or("no email")
    );
    let token = account.client().map(|c| c.refresh_token().to_string());
    app.run(
        move |cancel| revoke(cancel, id, token),
        move |app, ()| {
            let disconnected = app.google.disconnect(id);
            post_with_calendars(app, id);
            req.answer(disconnected);
        },
    );
}

// ----------------------------------------------------------------------------
/// Revoke `token` at Google, if there is one; failures are only logged
/// (the token file is deleted either way).
fn revoke(cancel: &Cancel, id: Id, token: Option<String>) {
    let Some(token) = token else {
        return;
    };
    match auth::revoke(cancel, &token) {
        Ok(()) => log::info!("Revoked the token of account {id}"),
        Err(e) => log::warn!("Revoking the token of account {id} failed: {e}"),
    }
}
