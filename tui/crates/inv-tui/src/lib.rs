//! Keyboard-only terminal UI for Inventory Suite.
//!
//! Elm-style: `AppState::update(Msg) -> Vec<Cmd>` is pure and unit-tested;
//! `runtime` executes `Cmd`s against the backend API; `view` draws.
#![forbid(unsafe_code)]

pub mod app;
pub mod cache;
pub mod cmd;
pub mod keymap;
pub mod runtime;
pub mod screens;
pub mod theme;
pub mod view;
pub mod widgets;

#[cfg(test)]
mod tests;

pub use app::{AppState, Session};
pub use runtime::Runtime;
pub use theme::Theme;
