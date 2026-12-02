//! Application state, message dispatch, layout shell, and CLI entry point for
//! the Kiln Steering Cockpit desktop GUI.

mod actions;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod checks;
mod entry;
mod events;
mod guards;
mod init;
mod layout;
mod model;
mod route;

#[cfg(target_arch = "wasm32")]
pub use entry::{browser_origin_url, load_persisted_modules};
#[cfg(not(target_arch = "wasm32"))]
pub use entry::run_cli;
pub use entry::live_scale_observation;
pub use events::Message;
pub use model::CockpitApp;
