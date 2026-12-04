//! Headless snapshot formatting and bounded OSC 7501 stream summary tracker.

const MAX_OSC7501_RECORDS: usize = kiln_ui_core::terminal_protocol::OSC_7501_MAX_RECORDS;
const MAX_OSC7501_DEPTH: usize = 16;

struct Osc7501Tracker {
    tick: u64,
    records: std::collections::BTreeMap<
        String,
        (u64, kiln_ui_core::terminal_protocol::ProgramStatusReport),
    >,
}

impl Osc7501Tracker {
    fn new() -> Self {
        Self {
            tick: 0,
            records: std::collections::BTreeMap::new(),
        }
    }

    fn apply(&mut self, report: kiln_ui_core::terminal_protocol::ProgramStatusReport) {
        self.tick = self.tick.saturating_add(1);
        if report.state == kiln_ui_core::terminal_protocol::ProgramState::Clear {
            match report.id.as_deref() {
                None => self.records.clear(),
                Some(target) => {
                    let prefix = format!("{target}/");
                    self.records
                        .retain(|key, _| key != target && !key.starts_with(&prefix));
                }
            }
            return;
        }
        let key = report.id.clone().unwrap_or_default();
        if !self.records.contains_key(&key)
            && self.records.len() >= MAX_OSC7501_RECORDS
            && let Some(oldest_key) = self
                .records
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
        {
            self.records.remove(&oldest_key);
        }
        self.records.insert(key, (self.tick, report));
    }

    fn active_records(&self) -> Vec<&kiln_ui_core::terminal_protocol::ProgramStatusReport> {
        self.records.values().map(|(_, rec)| rec).collect()
    }

    fn effective_app(&self, id: Option<&str>) -> Option<&str> {
        let mut cursor = id.unwrap_or("");
        for _ in 0..MAX_OSC7501_DEPTH {
            if let Some((_, rec)) = self.records.get(cursor)
                && let Some(app) = rec.app.as_deref()
            {
                return Some(app);
            }
            if cursor.is_empty() {
                return None;
            }
            cursor = cursor.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
        None
    }
}

/// Format a crisp headless summary for `--once` smoke mode.
#[must_use]
pub fn format_plain_snapshot(url: &str, snap: &crate::core::CockpitSnapshot) -> String {
    let mut out = String::new();
    let oidc_tag = match &snap.workload_identity {
        Some(wi) => format!(
            " · oidc: {} ({}k)",
            wi.active_kid.as_deref().unwrap_or("none"),
            wi.key_count
        ),
        None => String::new(),
    };
    out.push_str(&format!(
        "KILN COCKPIT GUI --once ({url}) · RV:{} · dispatch: {} · machines: {} · claims: {} · work: {} · panes: {} · finalizers: {} · tokens: {} · approvals: {}{oidc_tag}\n",
        snap.head_rv,
        snap.dispatch_state,
        snap.machines.len(),
        snap.claims.len(),
        snap.work.len(),
        snap.panes.len(),
        snap.finalizers.len(),
        snap.tokens.len(),
        snap.approvals.len(),
    ));
    if let Some(err) = &snap.error {
        out.push_str(&format!("ERROR: {err}\n"));
        return out;
    }
    for m in &snap.machines {
        let state = if m.draining {
            "draining"
        } else {
            m.health.as_str()
        };
        let drift = m.drift_state.as_deref().unwrap_or("unknown");
        let pause = if m.pause_reason.is_some() {
            " [PAUSED]"
        } else {
            ""
        };
        let pressure = match (m.cpu_pct, m.mem_pct, m.gpu_pct) {
            (Some(c), Some(mem), Some(g)) => format!("CPU {c}% · RAM {mem}% · GPU {g}%"),
            (Some(c), Some(mem), None) => format!("CPU {c}% · RAM {mem}%"),
            _ => "no pressure sample".to_owned(),
        };
        let cond_summary = crate::core::format_machine_conditions_summary(&m.conditions);
        let cond_suffix = if cond_summary.is_empty() {
            String::new()
        } else {
            format!(" · cond[{cond_summary}]")
        };
        out.push_str(&format!(
            "  - {:<18} {:<11} [{drift}]{pause} taints={} {pressure} (slots {}/{}){cond_suffix}\n",
            m.name, state, m.taint_count, m.free_slots, m.cap_slots
        ));
    }
    out
}

/// Summarize all valid OSC 7501 reports found inside a captured terminal stream
/// using `kiln_ui_core::terminal_protocol`.
#[must_use]
pub fn summarize_pane_osc7501(stream: &str) -> Option<String> {
    let events = kiln_ui_core::terminal_protocol::extract_osc7501_sequences(stream);
    let resume_events = kiln_ui_core::terminal_protocol::extract_osc7577_sequences(stream);
    if events.is_empty() && resume_events.is_empty() {
        return None;
    }
    let mut sections: Vec<String> = Vec::with_capacity(2);
    if !events.is_empty() {
        let mut store = Osc7501Tracker::new();
        for ev in events {
            store.apply(ev);
        }
        let active = store.active_records();
        if active.is_empty() {
            sections.push("OSC 7501: cleared".to_owned());
        } else {
            let summary = active
                .into_iter()
                .map(|rec| {
                    let app = store.effective_app(rec.id.as_deref()).unwrap_or("agent");
                    let mut tag = format!("{app}:{}", rec.state.as_str());
                    if let Some(kind) = rec.kind {
                        tag.push('/');
                        tag.push_str(kind.as_str());
                    }
                    if let Some(pct) = rec.progress {
                        tag.push_str(&format!(" {pct}%"));
                    }
                    match rec.msg.as_deref().filter(|m| !m.is_empty()) {
                        Some(msg) => format!("{tag} ({msg})"),
                        None => tag,
                    }
                })
                .collect::<Vec<_>>()
                .join(" | ");
            sections.push(format!("OSC 7501: {summary}"));
        }
    }
    if let Some(last_resume) = resume_events.last() {
        match last_resume.program_name() {
            Some(prog) => sections.push(format!("OSC 7577: resume {prog}")),
            None => sections.push("OSC 7577: cleared".to_owned()),
        }
    }
    Some(sections.join("  ·  "))
}
