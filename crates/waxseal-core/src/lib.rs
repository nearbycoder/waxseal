//! Waxseal's domain logic, free of UI and native audio code so it can be tested on its own.

pub mod crypto;
pub mod detect;
pub mod download;
pub mod engines;
pub mod export;
pub mod gbnf;
pub mod ipc;
pub mod license;
pub mod model;
pub mod notes;
pub mod prefs;
pub mod search;
pub mod store;
pub mod summarize;
pub mod templates;
pub mod transcript;
pub mod update;
pub mod vault;
pub mod worker;
