//! Remote Deck: serves a context-aware telemetry/action deck to tablets in the LAN.

// `press`/`allowlist` are used by tests only
#[allow(dead_code)]
pub mod actions;
pub mod context;
pub mod fields;
pub mod layout;

pub mod settings;

#[cfg(feature = "deck-demo")]
pub mod demo;

pub mod access;
pub mod pairing;

pub mod protocol;
// drain-guard field and `local_addr` (tests)
#[allow(dead_code)]
pub mod server;
// `Transport::Local` is wired by the Cockpit bridge (Task 8)
#[allow(dead_code)]
pub mod session;

pub mod commands;
pub mod net;

#[cfg(test)]
mod server_tests;
