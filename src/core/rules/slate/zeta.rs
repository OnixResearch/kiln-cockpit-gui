//! Tenant DRF fair-share strip summary and `MINE ONLY` work scoping.

/// Parse `GET /v1/fairness` JSON into `FairnessStatusDto`.
#[must_use]
pub fn parse_fairness_status_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::FairnessStatusDto> {
    if value
        .get("tenants")
        .and_then(serde_json::Value::as_array)
        .is_none()
        && value.get("total_attempt_slots").is_none()
    {
        return None;
    }
    serde_json::from_value::<kiln_fleet_core::wire_types::FairnessStatusDto>(value.clone()).ok()
}

/// One compact tenant pill rendered in View 3's Tenant Fair-Share strip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TenantFairnessPill {
    pub tenant: String,
    pub slots_label: String,
    pub share_pct: u8,
    pub gpu_label: Option<String>,
    pub queued: usize,
    pub tone: crate::core::SignalTone,
}

/// Summary view model for View 3's Tenant Fair-Share strip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FairnessStripSummary {
    pub total_label: String,
    pub tenant_pills: Vec<TenantFairnessPill>,
}

/// Build View 3's compact Tenant Fair-Share strip summary from `FairnessStatusDto`.
#[must_use]
pub fn summarize_fairness_strip(
    status: &kiln_fleet_core::wire_types::FairnessStatusDto,
) -> FairnessStripSummary {
    let has_cluster_gpu = status.total_gpu_slots > 0 || status.active_gpu_slots > 0;
    let total_label = if has_cluster_gpu {
        format!(
            "SLOTS {}/{} · GPU {}/{}",
            status.active_attempts,
            status.total_attempt_slots,
            status.active_gpu_slots,
            status.total_gpu_slots
        )
    } else {
        format!(
            "SLOTS {}/{}",
            status.active_attempts, status.total_attempt_slots
        )
    };
    let mut tenant_pills: Vec<TenantFairnessPill> = status
        .tenants
        .iter()
        .map(|t| {
            let is_at_cap = t.max_active_attempts > 0 && t.active_attempts >= t.max_active_attempts;
            let tone = if t.dominant_share_pct >= 85 || is_at_cap {
                crate::core::SignalTone::Danger
            } else if t.dominant_share_pct >= 50 {
                crate::core::SignalTone::Warning
            } else if t.active_attempts > 0 {
                crate::core::SignalTone::Success
            } else {
                crate::core::SignalTone::Queued
            };
            let gpu_label = (has_cluster_gpu && (t.max_gpu_slots > 0 || t.active_gpu_slots > 0))
                .then(|| format!("GPU {}/{}", t.active_gpu_slots, t.max_gpu_slots));
            TenantFairnessPill {
                tenant: crate::core::schema::clean_inline_text(&t.tenant),
                slots_label: format!("{}/{}", t.active_attempts, t.max_active_attempts),
                share_pct: t.dominant_share_pct.min(100),
                gpu_label,
                queued: t.queued_work,
                tone,
            }
        })
        .collect();
    tenant_pills.sort_by(|a, b| {
        b.share_pct
            .cmp(&a.share_pct)
            .then_with(|| a.tenant.cmp(&b.tenant))
    });
    FairnessStripSummary {
        total_label,
        tenant_pills,
    }
}

fn extract_identity_needles(raw: &str) -> [Option<String>; 2] {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return [None, None];
    }
    let short = lower
        .split('@')
        .next()
        .filter(|s| !s.is_empty() && *s != lower.as_str())
        .map(ToOwned::to_owned);
    [Some(lower), short]
}

fn collect_whoami_needles(whoami: &kiln_fleet_core::wire_types::CallerWhoamiDto) -> Vec<String> {
    let sources = [
        whoami.user_login.as_deref().unwrap_or(""),
        whoami.principal.as_str(),
        whoami.machine.as_str(),
    ];
    let mut needles = Vec::with_capacity(6);
    for raw in sources {
        for candidate in extract_identity_needles(raw).into_iter().flatten() {
            if !needles.contains(&candidate) {
                needles.push(candidate);
            }
        }
    }
    needles
}

/// Client-side `MINE ONLY` predicate matching a queued work item against `CallerWhoamiDto`.
#[must_use]
pub fn work_matches_mine(
    row: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> bool {
    let Some(w) = whoami else {
        return true;
    };
    let needles = collect_whoami_needles(w);
    if needles.is_empty() {
        return true;
    }

    let matches_field = |field: &str| {
        let lower = field.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        let short = lower.split('@').next().unwrap_or(&lower);
        needles.iter().any(|n| lower == *n || short == *n)
    };

    if let Some(m) = meta {
        if m.owner.as_deref().is_some_and(matches_field)
            || m.tenant.as_deref().is_some_and(matches_field)
        {
            return true;
        }
        if m.sources.iter().any(|s| {
            let lower = s.to_ascii_lowercase();
            needles.iter().any(|n| lower.contains(n.as_str()))
        }) {
            return true;
        }
        if m.owner.is_some() || m.tenant.is_some() {
            return false;
        }
    }

    let repo_lower = row.repository.to_ascii_lowercase();
    if !w.allowed_repos.is_empty() && !w.allowed_repos.iter().any(|pat| pat == "*") {
        return w.allowed_repos.iter().any(|pat| {
            let pat_lower = pat.to_ascii_lowercase();
            if let Some(prefix) = pat_lower.strip_suffix('*') {
                repo_lower.starts_with(prefix)
            } else {
                repo_lower == pat_lower
            }
        });
    }
    false
}

/// Filter and sort queued work items with optional `MINE ONLY` caller scoping
/// (`query.mine_for = Some(whoami)` restricts results to the caller's work).
#[must_use]
pub fn filter_and_sort_work_scoped<'a>(
    work: &'a [crate::core::WorkRow],
    meta: &std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    query: &crate::core::WorkFilterQuery<'_>,
) -> Vec<&'a crate::core::WorkRow> {
    let base = crate::core::filter_and_sort_work(work, meta, query);
    let Some(whoami) = query.mine_for else {
        return base;
    };
    base.into_iter()
        .filter(|w| {
            let item_meta = meta.get(&crate::core::work_meta_key(&w.repository, &w.title));
            work_matches_mine(w, item_meta, Some(whoami))
        })
        .collect()
}
