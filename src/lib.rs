//! Unified native desktop & WebAssembly `iced` Steering Cockpit for Kiln Factory.
//!
//! - Exact same Rust UI codebase, views, NASA-1975 theme, state machine, and
//!   sealed `Verified*` action witnesses across native desktop and browser WASM.
//! - Zero blocking I/O on the UI or async runtime threads (native uses off-thread
//!   keep-alive `ureq::Agent` pools + oneshot channels; WASM uses browser `fetch`
//!   with same-origin credentials and ETag conditional caching).
//! - Demand-driven 60 FPS gauge interpolation (`window::frames()` runs ONLY
//!   while telemetry gauges are actively easing, dropping to 0% idle CPU at rest).

pub mod blueprint;
pub mod boot;
pub mod client;
pub mod core;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod probe;
pub mod shell;
pub mod theme;
pub mod tty;
pub mod views;

/// Launch the native desktop Steering Cockpit using process state captured once
/// at the binary composition root (`src/main.rs::main`).
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native(
    process_env: boot::ProcessEnv,
    cli_args: Vec<String>,
    system_clock: boot::SystemClockFn,
) -> iced::Result {
    boot::install(process_env, system_clock);
    shell::run_cli(cli_args)
}

/// WebAssembly browser entry point launching the unified `iced` Steering Cockpit.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
#[allow(
    unknown_lints,
    ambient_env,
    ambient_clock,
    reason = "the wasm composition root installs browser clock handles and starts the iced app once"
)]
pub fn wasm_main() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!(
            "kiln-cockpit-gui wasm panic: {info}"
        )));
    }));
    let system_clock: boot::SystemClockFn = web_time::SystemTime::now;
    boot::install(boot::ProcessEnv::default(), system_clock);
    let initial_url = shell::browser_origin_url();
    let mut modules = shell::load_persisted_modules().unwrap_or_default();
    if !modules.is_enabled(core::CockpitTab::Factory) {
        let _ = modules.toggle(core::CockpitTab::Factory);
    }
    let routed_tab = shell::webnav::read_initial_browser_route()
        .map_or(core::CockpitTab::Factory, |route| route.tab);
    let initial_tab = modules.ensure_active_tab(routed_tab);
    if let Err(err) = iced::application(
        shell::CockpitApp::title,
        shell::CockpitApp::update,
        shell::CockpitApp::view,
    )
    .font(include_bytes!("fonts/LiberationSans-Regular.ttf").as_slice())
    .font(include_bytes!("fonts/LiberationSans-Bold.ttf").as_slice())
    .font(include_bytes!("fonts/LiberationMono-Regular.ttf").as_slice())
    .font(include_bytes!("fonts/LiberationMono-Bold.ttf").as_slice())
    .default_font(views::FONT_SANS)
    .subscription(shell::CockpitApp::subscription)
    .theme(shell::CockpitApp::theme)
    .window_size(iced::Size::new(1280.0, 800.0))
    .run_with(move || shell::CockpitApp::new(initial_url, modules, initial_tab))
    {
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!(
            "kiln-cockpit-gui wasm init error: {err}"
        )));
    }
}
