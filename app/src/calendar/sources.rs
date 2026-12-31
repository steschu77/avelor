//! The calendars of a Google account and those checked as sources
//! (api.md#google): `list_calendars`, `set_calendar_source`.

use av_google::calendar::{self, CalendarListEntry};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use serde::Serialize;

use super::ensure_entities;
use crate::app::App;
use crate::google;
use crate::google::accounts::CalendarSource;
use crate::protocol::Req;

// ----------------------------------------------------------------------------
/// One calendar of `list_calendars`' answer.
#[derive(Serialize)]
struct CalendarInfo<'a> {
    id: &'a str,
    name: &'a str,
    color: Option<&'a str>,
    primary: bool,
    /// Google's access for the account (`CalendarSource::access`).
    access: Option<&'a str>,
}

// ----------------------------------------------------------------------------
/// `list_calendars`' answer.
#[derive(Serialize)]
struct Calendars<'a> {
    calendars: Vec<CalendarInfo<'a>>,
}

// ----------------------------------------------------------------------------
/// `list_calendars {account}`: the calendars of the connected account, the
/// primary calendar first, then by name. Checked calendars take their
/// current names, colors and access along the way (the `account` event), and
/// get the vault's entities they lack.
pub fn list_calendars(app: &mut App, req: Req, id: Id) {
    let client = match app.google.connected(id) {
        Ok(client) => client,
        Err(e) => return google::refuse_account(req, e),
    };
    log::info!("Listing the calendars of {id}");
    app.run(
        move |cancel| calendar::list_calendars(&client, cancel),
        move |app, result| {
            let mut list = match result {
                Ok(list) => list,
                Err(e) => return req.err(e),
            };
            if let Err(e) = take_calendars(app, id, &list) {
                return req.err(e);
            }

            list.sort_by_cached_key(|c| (!c.primary, c.summary.to_lowercase()));
            let calendars = list
                .iter()
                .map(|c| CalendarInfo {
                    id: &c.id,
                    name: &c.summary,
                    color: Some(c.background_color.as_str()).filter(|c| !c.is_empty()),
                    primary: c.primary,
                    access: Some(c.access_role.as_str()).filter(|a| !a.is_empty()),
                })
                .collect();
            log::info!("{} calendars of {id}", list.len());
            req.ok(Calendars { calendars });
        },
    );
}

// ----------------------------------------------------------------------------
/// Take the account's calendars as Google lists them: its checked ones their
/// names, colors and access, and the vault's entities they lack. `not_found`
/// for an account gone since.
pub(super) fn take_calendars(app: &mut App, id: Id, list: &[CalendarListEntry]) -> Result<()> {
    let refreshed = match app.google.update(id, |a| a.refresh_calendars(list)) {
        Ok(refreshed) => refreshed,
        Err(Error::NotFound) => return Err(Error::NotFound),
        // Only display names changed: a failed save isn't worth an error.
        Err(e) => {
            log::warn!("Saving the renamed calendars of {id} failed: {e}");
            false
        }
    };
    ensure_entities(app, id);
    if refreshed {
        google::post_with_calendars(app, id);
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// `set_calendar_source {account, calendar, selected}`: check or uncheck a
/// calendar (`{id, name, color, access}` of `list_calendars`) as a source,
/// one checked getting its entity in the vault (the `entity` event). The
/// account follows as the `account` event, also when nothing changed.
pub fn set_calendar_source(
    app: &mut App,
    req: Req,
    id: Id,
    calendar: CalendarSource,
    selected: bool,
) {
    log::info!(
        "{} calendar {} ({}) of {id}",
        if selected { "Checking" } else { "Unchecking" },
        calendar.id,
        calendar.name
    );
    let set = app
        .google
        .update(id, |a| a.set_calendar(calendar, selected));
    if set.is_ok() {
        if selected {
            ensure_entities(app, id);
        }
        google::post_with_calendars(app, id);
    }
    req.answer(set.map(|_| ()));
}
