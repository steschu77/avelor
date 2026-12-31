//! The vault domain: envelopes (YAML frontmatter with lossless unknown-key
//! round-trips), the `remote:` sync-bookkeeping block, the in-memory index
//! an indexing builds, and the typed models built on top (calendar events,
//! conversation trees); a raw mail as an entity (`email`, its HTML through
//! `html` and `md_writer`), and markdown as the editor's HTML (`markdown`).
//!
//! The vault's files and their data, with no UI and no network.

pub mod adopt;
pub mod change;
pub mod conversation;
pub mod document;
pub mod email;
pub mod envelope;
pub mod filename;
pub mod html;
pub mod markdown;
pub mod md_writer;
pub mod schedule;
pub mod schema;
pub mod shared;
pub mod vault;
