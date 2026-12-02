//! Merge-train bisect phase JSON parser.

pub(crate) type ParsedBisect = (
    Option<String>,
    Option<String>,
    Option<crate::core::MergeTrainBisectView>,
);

fn parse_pair_probe_phase(
    phase_name: &str,
    phase_val: &serde_json::Value,
    default_repo: Option<&str>,
    default_branch: &str,
    is_second: bool,
) -> crate::core::MergeTrainBisectPhaseView {
    let second_status = if is_second { "bisecting" } else { "deferred" };
    let first = phase_val.get("first").and_then(|v| {
        crate::core::codec::beryl::beta::parse_merge_train_entry_value(
            v,
            default_repo,
            default_branch,
            "bisecting",
            0,
        )
    });
    let second = phase_val.get("second").and_then(|v| {
        crate::core::codec::beryl::beta::parse_merge_train_entry_value(
            v,
            default_repo,
            default_branch,
            second_status,
            0,
        )
    });
    let (Some(first), Some(second)) = (first, second) else {
        return crate::core::MergeTrainBisectPhaseView::Unknown {
            label: phase_name.to_owned(),
        };
    };
    if !is_second {
        return crate::core::MergeTrainBisectPhaseView::PairProbeFirst { first, second };
    }
    crate::core::MergeTrainBisectPhaseView::PairProbeSecond {
        first,
        first_landed_sha: crate::core::codec::amber::alpha::non_empty_clean_str(
            phase_val,
            "first_landed_sha",
        )
        .unwrap_or("")
        .to_owned(),
        first_completed_at_ms: phase_val
            .get("first_completed_at_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        first_conflict_iterations: phase_val
            .get("first_conflict_iterations")
            .and_then(serde_json::Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
        second,
    }
}

fn parse_bisect_phase_view(
    phase_str: Option<&str>,
    raw_phase: Option<&serde_json::Value>,
    default_repo: Option<&str>,
    default_branch: &str,
) -> crate::core::MergeTrainBisectPhaseView {
    match (phase_str, raw_phase) {
        (Some("probing_left"), Some(p)) => crate::core::MergeTrainBisectPhaseView::ProbingLeft {
            left: crate::core::codec::beryl::beta::parse_merge_train_entry_list(
                p.get("left"),
                default_repo,
                default_branch,
                "bisecting",
            ),
            right: crate::core::codec::beryl::beta::parse_merge_train_entry_list(
                p.get("right"),
                default_repo,
                default_branch,
                "deferred",
            ),
        },
        (Some("probing_right"), Some(p)) => crate::core::MergeTrainBisectPhaseView::ProbingRight {
            right: crate::core::codec::beryl::beta::parse_merge_train_entry_list(
                p.get("right"),
                default_repo,
                default_branch,
                "bisecting",
            ),
        },
        (Some("pair_probe_first"), Some(p)) => {
            parse_pair_probe_phase("pair_probe_first", p, default_repo, default_branch, false)
        }
        (Some("pair_probe_second"), Some(p)) => {
            parse_pair_probe_phase("pair_probe_second", p, default_repo, default_branch, true)
        }
        (Some(other), _) => crate::core::MergeTrainBisectPhaseView::Unknown {
            label: other.to_owned(),
        },
        (None, _) => crate::core::MergeTrainBisectPhaseView::Unknown {
            label: "bisecting".to_owned(),
        },
    }
}

pub(crate) fn parse_merge_train_bisect(
    raw: Option<&serde_json::Value>,
    default_repo: Option<&str>,
    default_branch: &str,
) -> Option<ParsedBisect> {
    let Some(bisect_val) = raw.filter(|v| !v.is_null()) else {
        return Some((None, None, None));
    };
    let bisect = bisect_val.as_object()?;
    let root_id =
        crate::core::codec::amber::alpha::non_empty_clean_str(bisect_val, "root_batch_id")
            .map(ToOwned::to_owned);
    let base_sha = crate::core::codec::amber::alpha::non_empty_clean_str(bisect_val, "base_sha")
        .unwrap_or("")
        .to_owned();
    let raw_phase = bisect.get("phase");
    let phase_str = raw_phase
        .and_then(|p| {
            p.get("kind")
                .and_then(serde_json::Value::as_str)
                .or_else(|| p.as_str())
        })
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    let phase_view = parse_bisect_phase_view(
        phase_str.as_deref(),
        raw_phase,
        default_repo,
        default_branch,
    );
    let deferred = crate::core::codec::beryl::beta::parse_merge_train_entry_list(
        bisect.get("deferred"),
        default_repo,
        default_branch,
        "deferred",
    );
    let view = if root_id.is_some() || phase_str.is_some() || !deferred.is_empty() {
        Some(crate::core::MergeTrainBisectView {
            root_batch_id: root_id.clone().unwrap_or_default(),
            base_sha,
            phase: phase_view,
            deferred,
        })
    } else {
        None
    };
    Some((phase_str, root_id, view))
}
