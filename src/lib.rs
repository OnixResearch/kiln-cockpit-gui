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
pub mod sse;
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

#[cfg(target_arch = "wasm32")]
fn report_wasm_fatal_to_shell(msg: &str) {
    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(msg));
    let Some(win) = web_sys::window() else {
        return;
    };
    let key = wasm_bindgen::JsValue::from_str("__kilnShowFatal");
    let Ok(handler) = js_sys::Reflect::get(&win, &key) else {
        return;
    };
    if let Ok(func) = wasm_bindgen::JsCast::dyn_into::<js_sys::Function>(handler) {
        let _ = func.call1(&win, &wasm_bindgen::JsValue::from_str(msg));
    }
}

#[cfg(target_arch = "wasm32")]
fn initial_browser_viewport_size() -> iced::Size {
    let Some(win) = web_sys::window() else {
        return iced::Size::new(1280.0, 800.0);
    };
    let w = win
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .filter(|&v| v.is_finite() && v >= 240.0)
        .unwrap_or(1280.0) as f32;
    let h = win
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .filter(|&v| v.is_finite() && v >= 320.0)
        .unwrap_or(800.0) as f32;
    iced::Size::new(w, h)
}

#[cfg(target_arch = "wasm32")]
fn initial_browser_prefers_dark() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Ok(match_media) = js_sys::Reflect::get(&win, &wasm_bindgen::JsValue::from_str("matchMedia"))
    else {
        return false;
    };
    let Ok(func) = wasm_bindgen::JsCast::dyn_into::<js_sys::Function>(match_media) else {
        return false;
    };
    let Ok(mql) = func.call1(
        &win,
        &wasm_bindgen::JsValue::from_str("(prefers-color-scheme: dark)"),
    ) else {
        return false;
    };
    js_sys::Reflect::get(&mql, &wasm_bindgen::JsValue::from_str("matches"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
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
        report_wasm_fatal_to_shell(&format!("kiln-cockpit-gui wasm panic: {info}"));
    }));
    let system_clock: boot::SystemClockFn = web_time::SystemTime::now;
    boot::install(boot::ProcessEnv::default(), system_clock);
    let initial_url = shell::browser_origin_url();
    let initial_viewport = initial_browser_viewport_size();
    let compact_mobile_rail = initial_viewport.width < 760.0;
    let prefers_dark = initial_browser_prefers_dark();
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
    .window_size(initial_viewport)
    .run_with(move || {
        let (mut app, task) = shell::CockpitApp::new(initial_url, modules, initial_tab);
        app.dark_mode = prefers_dark;
        if compact_mobile_rail {
            app.hud.rail_compact = true;
        }
        (app, task)
    }) {
        report_wasm_fatal_to_shell(&format!("kiln-cockpit-gui wasm init error: {err}"));
    }
}
