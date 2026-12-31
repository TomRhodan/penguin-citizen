//! Remote Deck: serves a context-aware telemetry/action deck to tablets in the LAN.

pub mod actions;
pub mod context;
pub mod contract;
pub mod fields;
pub mod layout;

pub mod profile_switch;
pub mod settings;

#[cfg(feature = "deck-demo")]
pub mod demo;
#[cfg(feature = "deck-demo")]
pub mod demo_frames;

pub mod access;
pub mod pairing;

pub mod protocol;
pub mod server;
pub mod session;

pub mod cockpit;
pub mod commands;
pub mod reset;
pub mod wizard;
pub mod net;

#[cfg(test)]
mod server_tests;
