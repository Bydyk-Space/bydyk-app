//! Bydyk's core: storage, rules and (later) sync.
//!
//! This crate has no UI and does not depend on Tauri, so the same code can sit
//! behind the desktop shell today and a mobile shell later. A shell provides a
//! [`keystore::KeyStore`] and a data directory, and drives a [`vault::Vault`].

pub mod agenda;
pub mod audit;
pub mod backups;
pub mod changes;
pub mod dates;
pub mod db;
pub mod error;
pub mod events;
pub mod feeds;
pub mod hlc;
mod ics;
pub mod ids;
pub mod keyfile;
pub mod keys;
pub mod keystore;
pub mod migrations;
mod order;
pub mod recovery;
pub mod reminders;
pub mod settings;
pub mod spaces;
pub mod tags;
pub mod tasks;
#[cfg(test)]
mod testing;
mod text;
pub mod trash;
pub mod vault;

pub use error::{Error, Result};
pub use vault::{Status, Unlock, Vault};
