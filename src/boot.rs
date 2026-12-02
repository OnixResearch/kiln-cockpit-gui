//! Process environment, clock injection, and bounded off-thread job handles.
//!
//! Captured once at the composition root (`src/main.rs::main` on native or
//! `src/lib.rs::wasm_main` on wasm32) so every other module remains free of
//! ambient environment and system clock reads.

/// Captured process environment values read once at startup.
#[derive(Clone, Debug, Default)]
pub struct ProcessEnv {
    pub xdg_config_home: Option<String>,
    pub xdg_state_home: Option<String>,
    pub home: Option<String>,
    pub path_var: Option<std::ffi::OsString>,
    pub hostname: Option<String>,
    pub kiln_fleet_token: Option<String>,
    pub kiln_cockpit_modules: Option<String>,
}

pub type SystemClockFn = fn() -> web_time::SystemTime;

static PROCESS_ENV: std::sync::OnceLock<ProcessEnv> = std::sync::OnceLock::new();
static SYSTEM_CLOCK: std::sync::OnceLock<SystemClockFn> = std::sync::OnceLock::new();

#[cfg(all(not(test), not(target_arch = "wasm32")))]
const MAX_TRACKED_JOB_HANDLES: usize = 64;

#[cfg(all(not(test), not(target_arch = "wasm32")))]
static JOB_HANDLES: std::sync::OnceLock<std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>> =
    std::sync::OnceLock::new();

/// Install captured process environment and system clock handle once at startup.
pub(crate) fn install(env: ProcessEnv, clock: SystemClockFn) {
    let _installed_env = PROCESS_ENV.get_or_init(|| env);
    let _installed_clock = SYSTEM_CLOCK.get_or_init(|| clock);
}

/// Return the captured startup environment if `install` has been called.
#[must_use]
pub(crate) fn current_env() -> Option<&'static ProcessEnv> {
    PROCESS_ENV.get()
}

/// Read the current system time through the injected startup clock handle.
#[must_use]
pub(crate) fn now_system_time() -> Option<web_time::SystemTime> {
    SYSTEM_CLOCK.get().map(|clock| clock())
}

/// Spawn a bounded background OS thread and track its join handle so completed
/// threads are reaped without discarding `JoinHandle`s.
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) fn spawn_background_job<F>(job: F)
where
    F: FnOnce() + Send + 'static,
{
    let registry = JOB_HANDLES
        .get_or_init(|| std::sync::Mutex::new(Vec::with_capacity(MAX_TRACKED_JOB_HANDLES)));
    let Ok(mut handles) = registry.lock() else {
        return;
    };
    let count = handles.len().min(MAX_TRACKED_JOB_HANDLES);
    let mut kept = Vec::with_capacity(count);
    for handle in handles.drain(..) {
        if handle.is_finished() {
            if handle.join().is_err() {}
        } else if kept.len() < MAX_TRACKED_JOB_HANDLES {
            kept.push(handle);
        }
    }
    *handles = kept;
    let handle = std::thread::spawn(job);
    if handles.len() < MAX_TRACKED_JOB_HANDLES {
        handles.push(handle);
    } else if handle.join().is_err() {
    }
}

/// Run a blocking native I/O closure off the UI/async executor thread without
/// stalling frame rendering or Tokio workers.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn run_blocking_io<T, F>(work: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    #[cfg(test)]
    {
        Some(work())
    }
    #[cfg(not(test))]
    {
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        spawn_background_job(move || if tx.send(work()).is_err() {});
        rx.await.ok()
    }
}
