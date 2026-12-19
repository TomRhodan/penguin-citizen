//! Remote Deck: serves a context-aware telemetry/action deck to tablets in the LAN.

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
pub mod server;
pub mod session;

pub mod commands;
pub mod net;

#[cfg(test)]
mod server_tests;
