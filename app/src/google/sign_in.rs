//! Signing in to Google (`accounts.md#design`): connect an account through the
//! browser, or cancel that. `SignIn` holds the OAuth client it is done with
//! and the connect that waits for the browser, one at a time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use av_google::auth::{self, OAuth, PendingConsent};
use av_google::client::Client;
use av_google::identity::{self, UserInfo};
use av_utils::cancel::Cancel;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use serde::Serialize;

use crate::app::App;
use crate::google::accounts::{self, Level};
use crate::google::oauth::{self, GoogleClient};
use crate::google::post_with_calendars;
use crate::protocol::Req;
use crate::sys;
use crate::texts::{self, Text};

// ----------------------------------------------------------------------------
/// Signing in to Google (`App::sign_in`).
pub struct SignIn {
    /// Where the OAuth client comes from.
    pub client: GoogleClient,
    /// The OAuth client Google's accounts sign in and refresh with: the
    /// build's, or the user's own once given.
    pub oauth: OAuth,
    /// The account connect waiting for the browser sign-in. Starting
    /// another replaces (and so cancels) it; so does opening a vault.
    pending: Option<PendingConnect>,
}

// ----------------------------------------------------------------------------
/// An account connect between opening the browser and saving the account.
struct PendingConnect {
    /// Names the connect in its continuations (`connect_google`).
    id: Id,
    /// Ends the wait for the browser redirect early, and the requests that
    /// redeem the code.
    cancel: Cancel,
}

impl SignIn {
    // ------------------------------------------------------------------------
    /// None waiting, with the client a run starts with (`oauth::start`).
    pub fn start(config_dir: &Path) -> Self {
        let (client, oauth) = oauth::start(config_dir);
        Self {
            client,
            oauth,
            pending: None,
        }
    }

    // ------------------------------------------------------------------------
    /// Make `id` the pending connect. The one it replaces is cancelled; its
    /// own continuation then answers `cancelled`.
    fn begin(&mut self, id: Id, cancel: Cancel) {
        let pending = PendingConnect { id, cancel };
        if let Some(old) = self.pending.replace(pending) {
            log::info!("Connect {}: replaced by {id}", old.id);
            old.cancel.cancel();
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `id` is still the pending connect (not cancelled or
    /// replaced). Every continuation of a connect checks this first.
    fn is_pending(&self, id: Id) -> bool {
        self.pending.as_ref().is_some_and(|c| c.id == id)
    }

    // ------------------------------------------------------------------------
    /// Cancel the pending connect, if there is one.
    pub fn cancel(&mut self) {
        if let Some(old) = self.pending.take() {
            log::info!("Connect {}: cancelling", old.id);
            old.cancel.cancel();
        }
    }

    // ------------------------------------------------------------------------
    /// The connect `id` is over (connected or failed).
    fn end(&mut self, id: Id) {
        if self.is_pending(id) {
            self.pending = None;
        }
    }
}

// ----------------------------------------------------------------------------
/// What the browser's tab shows at the end of a sign-in, in the run's
/// language.
fn sign_in_pages() -> auth::SignInPages {
    let page = |heading: &str, line: &str| (heading.to_string(), line.to_string());
    auth::SignInPages {
        connected: page(
            texts::text("google.page.connected"),
            texts::text("google.page.connected_line"),
        ),
        failed: page(
            texts::text("google.page.failed"),
            texts::text("google.page.failed_line"),
        ),
        outdated: page(
            texts::text("google.page.outdated"),
            texts::text("google.page.outdated_line"),
        ),
    }
}

// ----------------------------------------------------------------------------
/// `connect_google {account?, levels}`: connect a new Google account
/// (`account` absent) or reconnect one, asking for `levels` (`{"email":
/// "read", …}`). Opens the browser for the sign-in; `cancel_connect`,
/// another connect or a vault switch cancels it. Answers the account's id,
/// after the `account` event.
pub fn connect_google(
    app: &mut App,
    req: Req,
    target: Option<Id>,
    levels: BTreeMap<String, Level>,
) {
    let scope = accounts::scope_from_levels(&levels);
    if app.vault.root().is_none() {
        return req.err(Error::InvalidPath {
            path: PathBuf::new(),
        }); // no vault to keep the account in
    }
    // A reconnect preselects the account's email in the browser.
    let login_hint = match target.map(|id| app.google.get(id)) {
        None => None,
        Some(Ok(account)) => account.email().map(str::to_string),
        Some(Err(e)) => return req.err(e),
    };
    let pending = auth::begin_consent(
        &app.sign_in.oauth,
        &scope,
        login_hint.as_deref(),
        sign_in_pages(),
    );
    let pending = match pending {
        Ok(pending) => pending,
        Err(e @ Error::Unsupported { .. }) => return req.fail(e, Text::new("google.no_client")),
        Err(e) => return req.err(e),
    };

    let connect = Id::generate();
    match target {
        Some(id) => log::info!("Connect {connect}: reconnecting {id}"),
        None => log::info!("Connect {connect}: connecting a new account"),
    }
    app.sign_in.begin(connect, pending.cancel_handle());
    // The shell may run a modal loop: the browser opens after the handler.
    let url = pending.url.clone();
    app.on_ui(
        move |_| sys::open_url(&url),
        move |app, opened| {
            if let Err(e) = opened {
                log::warn!("Connect {connect}: could not open the browser: {e}");
                app.sign_in.end(connect);
                return req.err(e);
            }
            // The wait ends on the connect's own `Cancel` (`SignIn::begin`),
            // not the task's.
            app.run(
                move |_| {
                    let code = pending.wait_code();
                    (pending, code)
                },
                move |app, (pending, code)| {
                    on_consent_code(app, req, connect, target, pending, code)
                },
            );
        },
    );
}

// ----------------------------------------------------------------------------
/// The browser sign-in returned (or was cancelled): redeem the code and
/// ask who signed in.
fn on_consent_code(
    app: &mut App,
    req: Req,
    connect: Id,
    target: Option<Id>,
    pending: PendingConsent,
    code: Result<Option<String>>,
) {
    if !app.sign_in.is_pending(connect) {
        log::info!("Connect {connect}: sign-in ended, but it was cancelled or replaced");
        return req.err(Error::Cancelled);
    }
    let code = match code {
        Ok(Some(code)) => code,
        Ok(None) => {
            app.sign_in.end(connect);
            return req.err(Error::Cancelled);
        }
        Err(e) => {
            app.sign_in.end(connect);
            return req.err(e);
        }
    };
    log::info!("Connect {connect}: got an auth code, redeeming it");
    // Under the connect's `Cancel`, so cancelling the connect stops these
    // requests too.
    app.run(
        move |_| {
            let cancel = pending.cancel_handle();
            let client = pending.redeem(&cancel, &code)?;
            let user = identity::get_user_info(&client, &cancel)?;
            Ok((client, user))
        },
        move |app, result| on_consent_redeemed(app, req, connect, target, result),
    );
}

// ----------------------------------------------------------------------------
/// Store the connected account (`GoogleAccounts::connect`): a reconnect, or
/// a new connect of an email that is already configured, updates that
/// account (same id); otherwise a new account file is created.
fn on_consent_redeemed(
    app: &mut App,
    req: Req,
    connect: Id,
    target: Option<Id>,
    result: Result<(Client, UserInfo)>,
) {
    if !app.sign_in.is_pending(connect) {
        log::info!("Connect {connect}: redeemed, but it was cancelled or replaced");
        return req.err(Error::Cancelled);
    }
    app.sign_in.end(connect);
    let (client, user) = match result {
        Ok(connected) => connected,
        Err(e) => return req.err(e),
    };
    log::info!(
        "Connect {connect}: signed in as {}, granted {}",
        user.email,
        accounts::describe_scope(client.scope())
    );
    match app.google.connect(target, &user.email, client) {
        Ok(id) => {
            post_with_calendars(app, id);
            req.ok(Connected { id });
        }
        Err(e) => {
            log::warn!("Connect {connect}: could not store the account: {e}");
            req.err(e);
        }
    }
}

/// `connect_google`'s answer.
#[derive(Serialize)]
struct Connected {
    id: Id,
}

// ----------------------------------------------------------------------------
/// `cancel_connect`: abandon the pending sign-in, which then answers
/// `cancelled`.
pub fn cancel_connect(app: &mut App, req: Req) {
    app.sign_in.cancel();
    req.ok(());
}
