//! Multi-user pane floor-control request builders, lease countdown, and UI state derivation.

/// Build validated subpath for `GET {prefix}/machines/{machine}/windows/{pane}/control`.
pub fn build_pane_control_subpath(machine: &str, pane_id: &str) -> Result<String, String> {
    let m = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    let p = kiln_fleet_core::wire_types::PaneHandle::parse(pane_id.trim())?;
    Ok(format!("/machines/{m}/windows/{p}/control"))
}

/// Build `(subpath, PaneControlAcquireRequest)` for
/// `POST {prefix}/machines/{machine}/windows/{pane}/control/acquire`.
pub fn build_pane_control_acquire_request(
    machine: &str,
    pane_id: &str,
    ttl_ms: Option<u64>,
    force: bool,
) -> Result<
    (
        String,
        kiln_fleet_core::wire_types::PaneControlAcquireRequest,
    ),
    String,
> {
    let base = build_pane_control_subpath(machine, pane_id)?;
    Ok((
        format!("{base}/acquire"),
        kiln_fleet_core::wire_types::PaneControlAcquireRequest { ttl_ms, force },
    ))
}

/// Build `(subpath, PaneControlReleaseRequest)` for
/// `POST {prefix}/machines/{machine}/windows/{pane}/control/release`.
pub fn build_pane_control_release_request(
    machine: &str,
    pane_id: &str,
    force: bool,
) -> Result<
    (
        String,
        kiln_fleet_core::wire_types::PaneControlReleaseRequest,
    ),
    String,
> {
    let base = build_pane_control_subpath(machine, pane_id)?;
    Ok((
        format!("{base}/release"),
        kiln_fleet_core::wire_types::PaneControlReleaseRequest { force },
    ))
}

/// Parse `PaneControlStateDto` from JSON returned by pane control GET/acquire/release endpoints.
#[must_use]
pub fn parse_pane_control_state_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::PaneControlStateDto> {
    serde_json::from_value::<kiln_fleet_core::wire_types::PaneControlStateDto>(value.clone()).ok()
}

/// Format a principal/email string into a compact `@handle` for collaboration indicators.
#[must_use]
pub fn format_user_handle(raw: &str) -> String {
    let cleaned = crate::core::schema::clean_inline_text(raw);
    let stripped = cleaned.strip_prefix('@').unwrap_or(&cleaned);
    let short = stripped.split('@').next().unwrap_or(stripped).trim();
    if short.is_empty() {
        "@user".to_owned()
    } else {
        format!("@{short}")
    }
}

pub(crate) fn principal_matches_whoami(
    principal: &str,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> bool {
    let Some(w) = whoami else {
        return false;
    };
    let candidate = principal.trim();
    if candidate.is_empty() {
        return false;
    }
    if candidate.eq_ignore_ascii_case(w.principal.trim()) {
        return true;
    }
    if let Some(login) = w.user_login.as_deref().map(str::trim)
        && !login.is_empty()
        && candidate.eq_ignore_ascii_case(login)
    {
        return true;
    }
    false
}

/// Pure derived UI state for the Rio terminal multi-user floor-control collaboration pill.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaneControlUiState {
    pub pill_label: String,
    pub tone: crate::core::SignalTone,
    pub show_acquire: bool,
    pub show_release: bool,
    pub show_takeover: bool,
    pub is_controller: bool,
}

/// Format remaining pane-control lease duration for the Rio collaboration pill
/// (e.g. `4m12s`, `45s`, `0s`, or `1h02m`).
#[must_use]
pub fn format_pane_lease_remaining(expires_ms: u64, now_ms: u64) -> String {
    let remaining_ms = expires_ms.saturating_sub(now_ms);
    if remaining_ms == 0 {
        return "0s".to_owned();
    }
    let total_secs = remaining_ms.div_ceil(1_000);
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins >= 60 {
        let hours = mins / 60;
        let rem_mins = mins % 60;
        format!("{hours}h{rem_mins:02}m")
    } else if mins > 0 {
        format!("{mins}m{secs:02}s")
    } else {
        format!("{secs}s")
    }
}

/// Decide whether the cockpit tick loop should trigger an automatic background pane-control
/// renewal (`acquire_pane_control(..., force = false)`) for the currently open Rio pane.
#[must_use]
pub fn should_auto_renew_pane_control(
    state: Option<&kiln_fleet_core::wire_types::PaneControlStateDto>,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
    now_ms: u64,
    renew_in_flight: bool,
) -> bool {
    if renew_in_flight {
        return false;
    }
    let Some(ctrl) = state else {
        return false;
    };
    let Some(holder) = ctrl
        .controller
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    if !principal_matches_whoami(&holder, whoami) {
        return false;
    }
    kiln_fleet_core::renewal::should_renew_pane_lease(
        ctrl.expires_ms,
        kiln_fleet_core::multi_user::DEFAULT_PANE_LEASE_MS,
        now_ms,
    )
}

/// Derive the collaboration pill label, badge tone, and visible action buttons
/// (`ACQUIRE CTRL` / `RELEASE CTRL` / `TAKE CTRL`) from `PaneControlStateDto` and `CallerWhoamiDto`.
#[cfg(test)]
#[must_use]
pub fn derive_pane_control_ui(
    state: Option<&kiln_fleet_core::wire_types::PaneControlStateDto>,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> PaneControlUiState {
    derive_pane_control_ui_at(state, whoami, None)
}

fn format_controller_pill(
    handle: &str,
    watchers: usize,
    expires_ms: Option<u64>,
    now_ms: Option<u64>,
) -> (String, crate::core::SignalTone) {
    match (expires_ms, now_ms) {
        (Some(exp_ms), Some(now)) => {
            let rem_ms = exp_ms.saturating_sub(now);
            let ttl = format_pane_lease_remaining(exp_ms, now);
            let tone = if rem_ms < crate::core::PANE_LEASE_WARNING_MS {
                crate::core::SignalTone::Warning
            } else {
                crate::core::SignalTone::Success
            };
            (
                format!("CTRL: {handle} ({ttl}) · {watchers} watching"),
                tone,
            )
        }
        _ => (
            format!("CTRL: {handle} · {watchers} watching"),
            crate::core::SignalTone::Success,
        ),
    }
}

/// Derive the collaboration pill label (including live remaining lease countdown when `now_ms`
/// and `expires_ms` are available, switching to amber when `< 1m` remains), badge tone, and
/// visible action buttons from `PaneControlStateDto` and `CallerWhoamiDto`.
#[must_use]
pub fn derive_pane_control_ui_at(
    state: Option<&kiln_fleet_core::wire_types::PaneControlStateDto>,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
    now_ms: Option<u64>,
) -> PaneControlUiState {
    let perms = crate::core::CallerPermissions::from_whoami(whoami);
    let Some(ctrl) = state else {
        return PaneControlUiState {
            pill_label: "UNLEASED · 0 watching".to_owned(),
            tone: crate::core::SignalTone::Queued,
            show_acquire: perms.can_control_panes,
            show_release: false,
            show_takeover: false,
            is_controller: false,
        };
    };
    let watchers = ctrl.observer_count.max(ctrl.observers.len());
    let Some(holder) = ctrl
        .controller
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
    else {
        return PaneControlUiState {
            pill_label: format!("UNLEASED · {watchers} watching"),
            tone: crate::core::SignalTone::Info,
            show_acquire: perms.can_control_panes,
            show_release: false,
            show_takeover: false,
            is_controller: false,
        };
    };
    let is_self = principal_matches_whoami(&holder, whoami);
    let handle = format_user_handle(&holder);
    let (pill_label, self_tone) =
        format_controller_pill(&handle, watchers, ctrl.expires_ms, now_ms);
    if is_self {
        PaneControlUiState {
            pill_label,
            tone: self_tone,
            show_acquire: false,
            show_release: true,
            show_takeover: false,
            is_controller: true,
        }
    } else {
        PaneControlUiState {
            pill_label,
            tone: crate::core::SignalTone::Warning,
            show_acquire: false,
            show_release: false,
            show_takeover: perms.is_admin,
            is_controller: false,
        }
    }
}
