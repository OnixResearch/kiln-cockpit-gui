//! Application state, message dispatch, layout shell, and CLI entry point for
//! the Kiln Steering Cockpit desktop GUI.

mod actions;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod checks;
pub(crate) mod entry;
mod events;
mod guards;
mod init;
mod layout;
mod model;
mod route;
pub mod webnav;

pub use entry::live_scale_observation;
#[cfg(not(target_arch = "wasm32"))]
pub use entry::run_cli;
#[cfg(target_arch = "wasm32")]
pub use entry::{browser_origin_url, load_persisted_modules};
pub use events::Message;
pub use model::CockpitApp;
pub use actions::tactical::UiMsg;
pub use actions::tactical::keys::palette_input_id;
pub use actions::tactical::logs::LogDocument;
pub use actions::tactical::panel::LOG_WINDOW_LINES;
