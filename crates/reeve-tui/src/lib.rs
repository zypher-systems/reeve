//! Reeve's TUI: a board of tiles, the chat, and each tile opened.

#![forbid(unsafe_code)]

pub mod appearance;
pub mod board;
pub mod cards;
pub mod draw;
pub mod edit;
pub mod ledger;
pub mod mouse;
pub mod orderform;
pub mod pager;
pub mod panels;
pub mod run;
pub mod screens;
pub mod settings;
#[cfg(test)]
mod shots;
pub mod theme;

pub use run::run;

// The shared state, under the names the drawing code has always used.
pub use reeve_app::{overlay, view};
