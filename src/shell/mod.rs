//! Application state, message dispatch, layout shell, and CLI entry point for
//! the Kiln Steering Cockpit desktop GUI.

mod actions;
#[cfg(test)]
mod checks;
mod entry;
mod events;
mod guards;
mod init;
mod layout;
mod model;
mod route;

pub use entry::{live_scale_observation, run_cli};
pub use events::Message;
pub use model::CockpitApp;
