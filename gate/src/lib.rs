//! bogtrap-gate: decoys for AI attack agents, and the check that keeps caught ones out.
//!
//! The program is in main.rs. The web GUI uses this library for the types of the admin API, so
//! both sides cannot drift apart.

pub mod admin;
pub mod alerts;
pub mod config;
pub mod decoys;
pub mod detect;
pub mod drip;
pub mod net;
pub mod policy;
pub mod sign;
pub mod state;
pub mod traps;
pub mod visitors;

/// The release, baked in by the Dockerfile.
pub const VERSION: &str = match option_env!("APP_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
