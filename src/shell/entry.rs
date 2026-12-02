//! CLI entry point, module persistence, bounded background task bridge,
//! and live autoscale observation helper for `CockpitApp`.

pub(crate) const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);
pub(crate) const PANE_CAPTURE_POLL_INTERVAL: std::time::Duration =
    std::time::Duration::from_secs(3);
pub(crate) const SLURM_LIVE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);
pub(crate) const RIO_PTY_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(33);
pub(crate) const RIO_DEFAULT_COLS: u16 = 110;
pub(crate) const RIO_DEFAULT_ROWS: u16 = 25;
/// Run a full snapshot refresh every N poll ticks (~10s) so live telemetry gauges,
/// panes, attempts, dispatch state, tokens, and approvals stay fresh alongside
/// 2-second incremental `/v1/watch` control-plane deltas.
pub(crate) const FULL_SYNC_EVERY_TICKS: u64 = 5;
pub(crate) const UNBOUNDED_PANE_LEASE_EXPIRY_MS: u64 = 9_999_999_999_999;

const MAX_SCALE_IDLE_WORKERS: u32 = 1_000_000;
const MAX_CPU_PCT: u64 = 100;
const MAX_PRESSURE_PERMILLE: u16 = 1_000;

pub(crate) fn filter_input_id() -> iced::widget::text_input::Id {
    iced::widget::text_input::Id::new("cockpit-filter-input")
}

pub(crate) fn module_config_path() -> Option<std::path::PathBuf> {
    let env = crate::boot::current_env()?;
    crate::core::resolve_module_config_path(env.xdg_config_home.as_deref(), env.home.as_deref())
}

pub(crate) fn load_persisted_modules() -> Option<crate::core::CockpitModuleConfig> {
    let path = module_config_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    crate::core::CockpitModuleConfig::from_json(&raw).ok()
}

pub(crate) fn save_persisted_modules(config: &crate::core::CockpitModuleConfig) {
    #[cfg(test)]
    {
        let _cfg_ref = config;
    }
    #[cfg(not(test))]
    {
        let Some(path) = module_config_path() else {
            return;
        };
        let Ok(payload) = config.to_json_pretty() else {
            return;
        };
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {}
        if std::fs::write(path, payload).is_err() {}
    }
}

/// Run a blocking operation on an OS thread without stalling the 60 FPS UI
/// loop or Tokio worker threads.
pub(crate) fn off_thread_task<T, F, M>(work: F, map: M) -> iced::Task<crate::shell::Message>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    M: Fn(T) -> crate::shell::Message + Send + 'static,
{
    #[cfg(test)]
    {
        drop((work, map));
        iced::Task::none()
    }
    #[cfg(not(test))]
    {
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        crate::boot::spawn_background_job(move || if tx.send(work()).is_err() {});
        iced::Task::perform(async move { rx.await.ok() }, move |opt| match opt {
            Some(value) => map(value),
            None => crate::shell::Message::Noop,
        })
    }
}

pub fn run_cli(args: Vec<String>) -> iced::Result {
    let cli = match crate::core::parse_cli_args(args.into_iter()) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };
    if cli.show_help {
        print_cli_help();
        return Ok(());
    }
    let initial_url = cli
        .url_override
        .clone()
        .unwrap_or_else(crate::client::resolve_default_url);
    if cli.once {
        let snap = crate::client::fetch_snapshot(&initial_url);
        print!(
            "{}",
            crate::core::format_plain_snapshot(&initial_url, &snap)
        );
        if snap.error.is_some() {
            std::process::exit(1);
        }
        return Ok(());
    }
    let persisted = load_persisted_modules();
    let env_modules = crate::boot::current_env().and_then(|e| e.kiln_cockpit_modules.clone());
    let (modules, initial_tab) =
        match crate::core::resolve_launch_modules(persisted, env_modules.as_deref(), &cli) {
            Ok(resolved) => resolved,
            Err(err) => {
                eprintln!("error: {err}");
                std::process::exit(2);
            }
        };
    iced::application(
        crate::shell::CockpitApp::title,
        crate::shell::CockpitApp::update,
        crate::shell::CockpitApp::view,
    )
    .default_font(crate::views::FONT_SANS)
    .subscription(crate::shell::CockpitApp::subscription)
    .theme(crate::shell::CockpitApp::theme)
    .window_size((1220.0, 760.0))
    .run_with(move || crate::shell::CockpitApp::new(initial_url, modules, initial_tab))
}

fn print_cli_help() {
    println!(
        "usage: kiln-cockpit-gui [--url URL] [--once] [--view MODULE] [--modules CSV] [--enable-module MODULE] [--disable-module MODULE]\n\n\
         Minimal 60 FPS native iced desktop Steering Cockpit for Kiln Factory.\n\
         Modules (default: machines,claims,work,merge_queue,panes,cairn,editor; optional: egglog).\n\
         Env: KILN_COCKPIT_MODULES=<csv> | Config: $XDG_CONFIG_HOME/kiln-cockpit/modules.json\n\
         Shortcuts: Ctrl+1..N tabs, Ctrl+Tab cycle, Ctrl+M modules, Ctrl+F filter, Ctrl+R refresh, Ctrl+D theme, Esc cancel."
    );
}

pub fn live_scale_observation(snap: &crate::core::CockpitSnapshot) -> (u32, u32, u32, u16) {
    let queue_depth = snap
        .work
        .iter()
        .filter(|w| !w.blocked)
        .fold(0u32, |acc, _| acc.saturating_add(1));
    let active_workers = (0..crate::core::active_attempt_count(&snap.attempts))
        .fold(0u32, |acc, _| acc.saturating_add(1));
    let idle_total = snap
        .machines
        .iter()
        .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
        .fold(0u64, |acc, m| acc.saturating_add(m.free_slots));
    let bounded_idle = idle_total.min(u64::from(MAX_SCALE_IDLE_WORKERS));
    let idle_workers = u32::try_from(bounded_idle).unwrap_or(MAX_SCALE_IDLE_WORKERS);
    let max_cpu_pct = snap
        .machines
        .iter()
        .filter(|m| m.health.eq_ignore_ascii_case("available"))
        .filter_map(|m| m.cpu_pct)
        .max();
    let pressure_permille =
        max_cpu_pct.map_or(crate::core::DEFAULT_AUTOSCALE_PRESSURE_PERMILLE, |pct| {
            let scaled = pct.min(MAX_CPU_PCT).saturating_mul(10);
            u16::try_from(scaled).unwrap_or(MAX_PRESSURE_PERMILLE)
        });
    (queue_depth, active_workers, idle_workers, pressure_permille)
}
