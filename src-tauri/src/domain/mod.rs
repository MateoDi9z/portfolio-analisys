//! Pure domain logic for portfolio management, exposure, migration, and simulation.
//! Independent of Tauri I/O and UI so unit tests call real functions without WebView.

pub mod catalog;
pub mod exposure;
pub mod greeks;
pub mod history;
pub mod migration;
pub mod portfolio;
pub mod simulation;
pub mod stats;
