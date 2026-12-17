//! What Avelor keeps beside a vault: its catalog (`catalog.rs`,
//! `vault.md#catalog`). In SQLite, the system's own
//! (`winsqlite3.dll` on Windows, libsqlite3 on Linux), through a binding of
//! the few functions it uses (`sqlite.rs`). Its types are plain; it knows
//! no vault.

pub mod catalog;
mod sqlite;
