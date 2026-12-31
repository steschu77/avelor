//! Analysing entities with an AI: the email analysis, its levels and what
//! each writes (email.md#analysis), and that of the documents Import scans
//! wrote (import.md#import-scans). The job as plan → run → apply:
//! email.md#design.

use std::collections::HashMap;

use av_utils::id::Id;

use self::job::Run;
use crate::texts::Text;

mod answer;
mod apply;
mod context;
mod job;
mod request;

#[cfg(test)]
pub(crate) use self::job::ANALYSIS;
pub(crate) use self::job::{Batch, analyse, go_on, left_out};

// ----------------------------------------------------------------------------
/// What the analysis is called in a refused pick's words
/// (`AiAccounts::choose`).
pub(crate) fn what() -> Text {
    Text::new("feature.analysis")
}

// ----------------------------------------------------------------------------
/// Whether two names are the same in any case, around spaces.
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

// ----------------------------------------------------------------------------
/// The analyses running (`App::analysis`), by job.
#[derive(Default)]
pub struct AnalysisState {
    runs: HashMap<Id, Run>,
}

#[cfg(test)]
impl AnalysisState {
    // ------------------------------------------------------------------------
    pub fn is_idle(&self) -> bool {
        self.runs.is_empty()
    }
}

#[cfg(test)]
mod tests;
