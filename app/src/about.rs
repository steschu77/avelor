//! About (`ui.md#about`): Avelor's version and license, and the log's
//! folder, for a report.

use serde_json::json;

use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;

const LICENSE: &str = include_str!("../../LICENSE");

// ----------------------------------------------------------------------------
/// `about {}`: `{version, license, log}`, Cargo's version, the LICENSE's
/// text and the log's folder.
pub fn about(app: &mut App, req: Req) {
    req.ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "license": LICENSE,
        "log": app.folders.log,
    }));
}

// ----------------------------------------------------------------------------
/// `reveal_log {}`: the log's folder in the file manager.
pub fn reveal_log(app: &mut App, req: Req) {
    let folder = app.folders.log.clone();
    crate::open::reveal(app, req, folder, Text::new("about.log_failed"));
}

// ============================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn about_answers_the_version_the_license_and_the_log() {
        let mut h = Harness::new("about");
        let sent = h.call("about", json!({}));
        let ok = &sent[0]["ok"];
        assert_eq!(ok["version"], env!("CARGO_PKG_VERSION"));
        assert!(ok["license"].as_str().unwrap().starts_with("MIT License"));
        assert_eq!(ok["log"], json!(h.app.folders.log));
    }
}
