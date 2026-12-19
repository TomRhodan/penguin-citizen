//! Remote Deck: serves a context-aware telemetry/action deck to tablets in the LAN.

// used from Task 6
#[allow(dead_code)]
pub mod actions;
pub mod context;
pub mod fields;
pub mod layout;

// used from Task 7 commands
#[allow(dead_code)]
pub mod settings;

#[cfg(feature = "deck-demo")]
pub mod demo;

// used from Task 6
#[allow(dead_code)]
pub mod access;
// used from Task 6
#[allow(dead_code)]
pub mod pairing;

// used by session/server, wired in Task 7
#[allow(dead_code)]
pub mod protocol;
// wired into lib.rs in Task 7
#[allow(dead_code)]
pub mod server;
// wired into lib.rs in Task 7
#[allow(dead_code)]
pub mod session;

#[cfg(test)]
mod server_tests;
