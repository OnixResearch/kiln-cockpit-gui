//! Response JSON codecs, merge-train projection, offline verification, and OSC 7501 parsing.

pub(crate) mod amber;
pub(crate) mod beryl;
pub(crate) mod cobalt;
pub(crate) mod flint;
pub(crate) mod garnet;

pub use amber::{
    parse_approvals_json, parse_autoscale_decision_json, parse_live_policy_json,
    parse_reconcile_plan_json, parse_remediation_plan_json, parse_tokens_json,
    parse_workload_identity_json,
};
#[cfg(test)]
pub use beryl::classify_merge_train_status_tone;
pub use beryl::{
    classify_pr_touched_paths, compute_green_freshness, format_compact_duration_ms,
    format_merge_queue_sidebar_badge, format_utc_hms_ms, merge_train_entry_matches_filter,
    parse_merge_train_status_json, project_merge_queue_rows,
};
pub use cobalt::{
    enrich_claim_scopes, enrich_work_meta_with_fallbacks, parse_claims_json, parse_work_json,
    parse_work_meta_and_summary,
};
pub use flint::{
    format_plain_snapshot, parse_attempts_json, parse_windows_json, parse_windows_meta_json,
    summarize_pane_osc7501, verify_egglog_offline,
};
pub use garnet::{
    parse_cairn_changes_json, parse_cairn_detail_json, parse_cairn_validation_json,
    parse_projects_json,
};
