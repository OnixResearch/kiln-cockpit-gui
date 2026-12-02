//! Slurm cluster monitoring, ANSI log sanitization, batch submit, and Cairn DAG launch rules.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod eta;
pub(crate) mod gamma;
pub(crate) mod zeta;

pub use alpha::{
    SlurmJobDetailView, SlurmJobFilter, SlurmLogStream, WorkQueueSubView,
    build_slurm_job_detail_subpath, parse_slurm_job_detail_json, parse_slurm_job_summary_json,
    parse_slurm_status_json, slurm_job_matches_filter,
};
pub use beta::{build_slurm_cancel_request, format_slurm_job_log_text, validate_slurm_job_id};
pub use eta::{
    cairn_change_tasks_complete, evaluate_cairn_dag_launchability,
    slurm_cairn_dag_candidate_changes, slurm_cairn_dag_candidate_repos,
};
#[cfg(test)]
pub use gamma::slurm_mutation_allowed;
pub use gamma::{
    build_slurm_submit_request, classify_slurm_partition_tone, classify_slurm_phase_tone,
    format_slurm_elapsed_limit, format_slurm_max_time,
};
pub use zeta::{
    build_projects_sync_cairns_request, build_slurm_cairn_dag_launch_request,
    extract_cairn_change_id_from_work, format_projects_sync_cairns_notice,
    format_slurm_cairn_dag_launch_notice, parse_projects_sync_cairns_response_json,
    parse_slurm_cairn_dag_launch_response_json,
};
