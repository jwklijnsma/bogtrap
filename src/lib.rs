//! The web GUI of bogtrap, built with Laravel for Rust.

mod app;
pub mod config;
mod console;
pub mod http;
pub mod models;
pub mod routes;
pub mod services;
pub mod testing;

pub use app::{configure, create};
