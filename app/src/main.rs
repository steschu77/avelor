//! Avelor — Markdown/YAML Document Manager.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod accounts;
mod agent;
mod ai;
mod analysis;
mod api;
mod app;
mod args;
mod attachments;
mod auto_sync;
mod bank;
mod bank_accounts;
mod blueprints;
mod calendar;
mod catalog;
mod chat;
mod clock;
mod close;
mod commands;
mod config;
mod contacts;
mod documents;
mod edits;
mod email;
mod embedded;
mod feature_settings;
mod google;
mod indexing;
mod jobs;
mod journal;
mod kept;
mod me;
mod new_entries;
mod notes;
mod open;
mod outside;
mod page;
mod proposals;
mod protocol;
mod reader;
mod recurring_payments;
mod sample;
mod scans;
mod search;
mod settings;
mod shell;
mod structure;
mod sys;
mod tasks;
#[cfg(test)]
mod testing;
mod texts;
mod trash;
mod undo;
mod vault_settings;
mod vaults;
mod watches;
mod window;

use av_utils::error::Result;
use av_utils::logger;

use crate::sys::Folders;

// ----------------------------------------------------------------------------
/// The run: the app's folders and the log first. A failed start is named in
/// a box, with the log's folder if there is a log.
pub fn main() {
    let folders = sys::folders();
    let log_dir = folders.as_ref().ok().map(|folders| folders.log.clone());
    let log_dir = log_dir.filter(|dir| logger::init_logger(dir).is_ok());
    if let Err(e) = folders.and_then(|folders| run(&folders)) {
        log::error!("Avelor failed: {e}");
        log::logger().flush();

        // Unless the run chose its language before it failed.
        texts::init(None, sys::languages());
        let text = match &log_dir {
            Some(dir) => texts::filled("start.failed", &[("folder", &dir.display().to_string())]),
            None => texts::text("start.failed_no_log").to_string(),
        };
        sys::show_error("Avelor", &text);
    }
}

// ----------------------------------------------------------------------------
fn run(folders: &Folders) -> Result<()> {
    let mut config = config::load_config(&folders.config)?;
    texts::init(config.language(), sys::languages());
    let args = args::read(std::env::args_os().skip(1));
    if let Some(vault) = args.vault {
        config.set_session_vault(Some(std::path::absolute(vault)?));
    }
    config.set_lessons(args.lessons);
    config.set_session_day(args.today);
    sample::tidy(folders);

    if window::run(folders, config)? {
        kept::remove(folders);
    }
    Ok(())
}
