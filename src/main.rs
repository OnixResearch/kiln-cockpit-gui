//! Native desktop binary composition root for `kiln-cockpit-gui`.

#[allow(
    unknown_lints,
    ambient_env,
    ambient_clock,
    reason = "the binary composition root captures process env and injects system clock handles once"
)]
fn main() -> iced::Result {
    let process_env = kiln_cockpit_gui::boot::ProcessEnv {
        xdg_config_home: std::env::var("XDG_CONFIG_HOME").ok(),
        xdg_state_home: std::env::var("XDG_STATE_HOME").ok(),
        home: std::env::var("HOME").ok(),
        path_var: std::env::var_os("PATH"),
        hostname: std::env::var("HOSTNAME").ok(),
        kiln_fleet_token: std::env::var("KILN_FLEET_TOKEN").ok(),
        kiln_cockpit_modules: std::env::var("KILN_COCKPIT_MODULES").ok(),
    };
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let system_clock: kiln_cockpit_gui::boot::SystemClockFn = web_time::SystemTime::now;
    kiln_cockpit_gui::run_native(process_env, cli_args, system_clock)
}
