//! Bounded per-machine CPU/RAM telemetry history, drift age, and unambiguous slot labels.

/// Per-host ring buffers of 0–100 percentages, oldest first.
type SeriesMap = std::collections::BTreeMap<String, std::collections::VecDeque<f32>>;

/// Samples kept per series (~60s at the 2s poll cadence).
pub const MAX_SPARK_SAMPLES: usize = 30;
const MAX_TRACKED_HOSTS: usize = 1_024;
const MS_PER_MINUTE: u64 = 60_000;
const MINUTES_PER_HOUR: u64 = 60;
const HOURS_PER_DAY: u64 = 24;

/// Rolling telemetry ring buffers plus first-observed drift timestamps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TelemetryHistory {
    cpu: SeriesMap,
    mem: SeriesMap,
    pub drift_since_ms: std::collections::BTreeMap<String, u64>,
    last_observed_ms: Option<u64>,
}

fn push_sample(series: &mut SeriesMap, host: &str, pct: Option<u64>) {
    let Some(pct) = pct else {
        return;
    };
    let ring = series
        .entry(host.to_owned())
        .or_insert_with(|| std::collections::VecDeque::with_capacity(MAX_SPARK_SAMPLES));
    if ring.len() >= MAX_SPARK_SAMPLES {
        let _evicted = ring.pop_front();
    }
    let clamped = u16::try_from(pct.min(100)).unwrap_or(100);
    ring.push_back(f32::from(clamped));
}

fn is_drifting(machine: &crate::core::MachineRow) -> bool {
    machine.drift_state.as_deref().is_some_and(|state| {
        !matches!(
            state.trim().to_ascii_lowercase().as_str(),
            "" | "in_sync" | "insync" | "synced" | "converged" | "unknown"
        )
    })
}

impl TelemetryHistory {
    /// Record one snapshot. Samples are appended only when `observed_ms` advances, so
    /// re-recording the same snapshot never duplicates points; departed hosts are pruned.
    pub fn record_snapshot(&mut self, machines: &[crate::core::MachineRow], observed_ms: u64) {
        let is_advanced = self.last_observed_ms.is_none_or(|last| observed_ms > last);
        let present: std::collections::BTreeSet<&str> = machines
            .iter()
            .take(MAX_TRACKED_HOSTS)
            .map(|m| m.name.as_str())
            .collect();
        self.cpu.retain(|host, _| present.contains(host.as_str()));
        self.mem.retain(|host, _| present.contains(host.as_str()));
        self.drift_since_ms
            .retain(|host, _| present.contains(host.as_str()));
        for machine in machines.iter().take(MAX_TRACKED_HOSTS) {
            if is_advanced {
                push_sample(&mut self.cpu, &machine.name, machine.cpu_pct);
                push_sample(&mut self.mem, &machine.name, machine.mem_pct);
            }
            if is_drifting(machine) {
                let _since = self
                    .drift_since_ms
                    .entry(machine.name.clone())
                    .or_insert(observed_ms);
            } else {
                let _cleared = self.drift_since_ms.remove(&machine.name);
            }
        }
        if is_advanced {
            self.last_observed_ms = Some(observed_ms);
        }
    }

    /// Oldest-to-newest CPU percentages for `host`.
    #[must_use]
    pub fn cpu_series(&self, host: &str) -> Vec<f32> {
        self.cpu
            .get(host)
            .map(|r| r.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Oldest-to-newest RAM percentages for `host`.
    #[must_use]
    pub fn mem_series(&self, host: &str) -> Vec<f32> {
        self.mem
            .get(host)
            .map(|r| r.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Compact age of the current drift episode (`"<1m"`, `"4m"`, `"2h"`, `"3d"`).
    #[must_use]
    pub fn drift_age_label(&self, host: &str, now_ms: u64) -> Option<String> {
        let since = *self.drift_since_ms.get(host)?;
        let minutes = now_ms.saturating_sub(since) / MS_PER_MINUTE;
        let hours = minutes / MINUTES_PER_HOUR;
        Some(if minutes == 0 {
            "<1m".to_owned()
        } else if hours == 0 {
            format!("{minutes}m")
        } else if hours < HOURS_PER_DAY {
            format!("{hours}h")
        } else {
            format!("{}d", hours / HOURS_PER_DAY)
        })
    }
}

/// Unambiguous slot label: `"2/2 FREE"`, `"1/2 FREE"`, or `"0/0 NO SLOTS"`.
#[must_use]
pub fn format_slots_label(machine: &crate::core::MachineRow) -> String {
    if machine.cap_slots == 0 {
        return "0/0 NO SLOTS".to_owned();
    }
    let free = machine.free_slots.min(machine.cap_slots);
    format!("{free}/{} FREE", machine.cap_slots)
}
