//! Work queue filtering, sorting, admission, window input, and merge-train control requests.

mod craft;
mod marshal;
pub(crate) mod sieve;

#[cfg(test)]
pub use craft::{
    attach_tenant_to_work_request, build_admit_work_payload, build_promote_work_fleet_request,
    build_reprioritize_work_request, build_reprioritize_work_typed,
    build_reset_work_budget_request,
};
pub use craft::{
    build_admit_work_request, build_promote_work_fleet_typed, build_reprioritize_work_typed_cas,
    build_reset_work_budget_typed, validate_work_admit_form,
};
#[cfg(test)]
pub use marshal::{
    build_cancel_work_request, build_window_keys_request, build_window_send_request,
};
pub use marshal::{
    build_cancel_work_typed, build_merge_train_dequeue_request, build_merge_train_flush_request,
    build_merge_train_pause_request, build_merge_train_resume_request,
    build_window_interrupt_request, build_window_keys_typed, build_window_send_typed,
};
#[cfg(test)]
pub use sieve::work_matches_filter;
pub use sieve::{
    classify_work_badge, filter_and_sort_work, format_work_secondary_meta, summarize_work_queue,
};
