//! Minimal 60 FPS native Rust `iced` desktop Steering Cockpit for Kiln Factory.
//!
//! - Zero blocking I/O on the UI or async runtime threads (every HTTP/SSE call
//!   runs off-thread via keep-alive `ureq::Agent` pools + oneshot channels).
//! - Demand-driven 60 FPS gauge interpolation (`window::frames()` runs ONLY
//!   while telemetry gauges are actively easing, dropping to 0% idle CPU at rest).
//! - Minimal NASA-1975 visual design: hairline dividers, tight spacing, zero
//!   unnecessary nested chrome, runtime-modular views, full keyboard steering
//!   (`Ctrl+1..N`, `Ctrl+Tab`, `Ctrl+M`, `Ctrl+F`, `Ctrl+R`, `Ctrl+D`, `Esc`).

mod blueprint;
mod boot;
mod client;
mod core;
#[cfg(test)]
mod probe;
mod shell;
mod theme;
mod tty;
mod views;

#[allow(
    unknown_lints,
    ambient_env,
    ambient_clock,
    reason = "the binary composition root captures process env and injects system clock handles once"
)]
fn main() -> iced::Result {
    let process_env = boot::ProcessEnv {
        xdg_config_home: std::env::var("XDG_CONFIG_HOME").ok(),
        xdg_state_home: std::env::var("XDG_STATE_HOME").ok(),
        home: std::env::var("HOME").ok(),
        path_var: std::env::var_os("PATH"),
        hostname: std::env::var("HOSTNAME").ok(),
        kiln_fleet_token: std::env::var("KILN_FLEET_TOKEN").ok(),
        kiln_cockpit_modules: std::env::var("KILN_COCKPIT_MODULES").ok(),
    };
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let system_clock: boot::SystemClockFn = || std::time::SystemTime::now();
    boot::install(process_env, system_clock);
    shell::run_cli(cli_args)
}
