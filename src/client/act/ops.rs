//! Host, finalizer, merge-train, and egglog verification mutation actions.

/// Metadata accompanying a verified merge-train enqueue request.
pub struct EnqueueMergeTrainMeta<'a> {
    pub change_id: Option<&'a str>,
    pub author: &'a str,
    pub last_green_ms: Option<u64>,
    pub touched_paths: &'a [String],
}

#[derive(Clone, Debug)]
pub struct MutationOutcome {
    pub message: String,
    pub live_policy: Option<crate::core::LivePolicyView>,
    pub autoscale_decision: Option<crate::core::AutoscaleDecisionView>,
    pub cairn_validation: Option<crate::core::CairnValidationResultView>,
    pub registered_hc_connection: Option<kiln_fleet_core::wire_types::HcConnectionProfileDto>,
    pub removed_hc_connection_id: Option<String>,
    pub slurm_cairn_dag_wave: Option<kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse>,
}

impl MutationOutcome {
    pub(crate) fn text(message: String) -> Self {
        Self {
            message,
            live_policy: None,
            autoscale_decision: None,
            cairn_validation: None,
            registered_hc_connection: None,
            removed_hc_connection_id: None,
            slurm_cairn_dag_wave: None,
        }
    }
}

pub(crate) struct MutationCtx<'a> {
    pub(crate) agent: &'a ureq::Agent,
    pub(crate) base: &'a str,
    pub(crate) prefix: &'a str,
    pub(crate) connection: &'a str,
}

impl MutationCtx<'_> {
    pub(crate) fn url(&self, subpath: &str) -> String {
        format!("{}{}{subpath}", self.base, self.prefix)
    }

    pub(crate) fn post_text<T: serde::Serialize>(
        &self,
        subpath: &str,
        payload: &T,
        label: String,
    ) -> Result<MutationOutcome, crate::client::base::MutationError> {
        let url = self.url(subpath);
        crate::client::wire::post_json(self.agent, self.base, &url, payload)?;
        Ok(MutationOutcome::text(label))
    }
}

pub fn pause_machine(
    base_url: &str,
    witness: &crate::core::VerifiedMachinePause,
    reason: &str,
) -> Result<String, crate::client::base::MutationError> {
    let machine = witness.as_inner().machine.as_str();
    let (subpath, payload) = crate::core::build_pause_machine_request(machine, reason)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &payload)?;
    Ok(format!("Paused host {machine}."))
}

pub fn resume_machine(
    base_url: &str,
    witness: &crate::core::VerifiedMachineResume,
) -> Result<String, crate::client::base::MutationError> {
    let machine = witness.as_inner().machine.as_str();
    let (subpath, payload) = crate::core::build_resume_machine_request(machine)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &payload)?;
    Ok(format!("Resumed host {machine}."))
}

pub fn force_clear_finalizer(
    base_url: &str,
    witness: &crate::core::VerifiedFinalizerForceClear,
) -> Result<String, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let key = crate::core::finalizer_key_wire_str(p.key);
    let (subpath, payload) = crate::core::build_force_clear_request(&p.attempt_id, key, &p.reason)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Force-cleared finalizer '{key}' on attempt {}.",
        p.attempt_id
    ))
}

/// Trigger `POST /v1/merge-train/flush` using a sealed [`crate::core::VerifiedMergeTrainFlush`] witness.
pub fn flush_merge_train(
    base_url: &str,
    _witness: &crate::core::VerifiedMergeTrainFlush,
    actor: Option<&str>,
) -> Result<String, crate::client::base::MutationError> {
    let req = crate::core::build_merge_train_flush_request(actor);
    let url = crate::client::base::endpoint_url(base_url, "/merge-train/flush");
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &req)?;
    Ok("Flushed merge train batch.".to_owned())
}

/// Trigger `POST /v1/merge-train/reorder` using a sealed [`crate::core::VerifiedMergeTrainReorder`] witness.
pub fn reorder_merge_train(
    base_url: &str,
    witness: &crate::core::VerifiedMergeTrainReorder,
) -> Result<String, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let payload = crate::core::build_merge_train_reorder_payload(
        p.pr_number,
        p.new_position,
        Some(&p.actor),
    )?;
    let url = crate::client::base::endpoint_url(base_url, "/merge-train/reorder");
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Moved PR #{} to merge queue position #{}.",
        p.pr_number, p.new_position
    ))
}

/// Trigger `POST /v1/merge-train/enqueue` using a sealed [`crate::core::VerifiedMergeTrainEnqueue`] witness.
pub fn enqueue_merge_train(
    base_url: &str,
    witness: &crate::core::VerifiedMergeTrainEnqueue,
    meta: &EnqueueMergeTrainMeta<'_>,
) -> Result<String, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let payload =
        crate::core::build_merge_train_enqueue_payload(&crate::core::MergeTrainEnqueueSpec {
            pr_number: p.pr_number,
            repository: p.repository.as_str(),
            target_branch: &p.target_branch,
            head_sha: &p.head_sha,
            change_id: meta.change_id,
            author: meta.author,
            is_reviewed: true,
            last_green_ms: meta.last_green_ms,
            touched_paths: meta.touched_paths,
            actor: Some(&p.actor),
        })?;
    let url = crate::client::base::endpoint_url(base_url, "/merge-train/enqueue");
    crate::client::wire::post_json(crate::client::base::agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Enqueued PR #{} ({} -> {}) onto merge train.",
        p.pr_number, p.repository, p.target_branch
    ))
}

pub fn verify_egglog(
    base_url: &str,
    proof: &crate::core::VerifiedEgglogRemoteProof,
) -> Result<String, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(proof.payload()).map_err(|err| format!("Invalid JSON: {err}"))?;
    let url = crate::core::resolve_egglog_url(base_url);
    let origin = crate::core::extract_origin(&url);
    let out =
        crate::client::wire::post_json_value(crate::client::base::agent(), &origin, &url, &parsed)
            .map_err(crate::client::base::MutationError::into_message)?;
    serde_json::to_string_pretty(&out).map_err(|err| format!("format receipt: {err}"))
}
