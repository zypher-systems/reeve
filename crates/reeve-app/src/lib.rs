//! What every Reeve front end shares: the screen state, the controller that
//! changes it, and the worker thread that owns the agent. The TUI draws it
//! in a terminal; a GUI can draw the same state in a window.

#![forbid(unsafe_code)]

pub mod appearance;
pub mod approval;
pub mod board;
pub mod controller;
pub mod editsave;
pub mod frontlock;
pub mod help;
pub mod key;
pub mod ledger;
pub mod markdown;
pub mod orderform;
pub mod overlay;
pub mod pager;
pub mod remember;
pub mod safety;
pub mod settings;
pub mod ui;
pub mod view;
pub mod vitals;
pub mod worker;

pub use controller::App;
pub use worker::UiMsg;
