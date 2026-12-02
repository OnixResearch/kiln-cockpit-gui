//! PendingMutation confirmation summaries (fleet, claims, policy, and merge train).

const MAX_PRESSURE_PERMILLE: u16 = 1_000;
const PERMILLE_TO_PCT_DIV: u16 = 10;

impl super::beacon::PendingMutation {
    #[must_use]
    pub fn summary(&self) -> String {
        if let Some(text) = self.summary_fleet_and_claims() {
            return text;
        }
        if let Some(text) = self.summary_policy_and_remediate() {
            return text;
        }
        if let Some(text) = self.summary_merge_train() {
            return text;
        }
        if let Some(text) = self.summary_work_and_windows() {
            return text;
        }
        if let Some(text) = self.summary_projects() {
            return text;
        }
        if let Some(text) = self.summary_cairn() {
            return text;
        }
        self.summary_sessions_slurm_hc()
    }

    fn summary_fleet_and_claims(&self) -> Option<String> {
        let msg = match self {
            Self::DrainMachine { witness } => {
                let p = witness.as_inner();
                if p.draining {
                    format!("DRAIN host '{}' (stops new dispatches to it)?", p.machine)
                } else {
                    format!("UNDRAIN host '{}' (re-admits dispatches)?", p.machine)
                }
            }
            Self::PauseMachine { witness, .. } => format!(
                "PAUSE host '{}' (blocks new scheduling; checks FDB quorum)?",
                witness.as_inner().machine
            ),
            Self::ResumeMachine { witness } => format!(
                "RESUME host '{}' (re-admits scheduling if not degraded)?",
                witness.as_inner().machine
            ),
            Self::DispatchPause { witness } => {
                if witness.as_inner().pause {
                    "PAUSE global fleet dispatch?".to_owned()
                } else {
                    "RESUME global fleet dispatch?".to_owned()
                }
            }
            Self::RenewClaim { witness, scope } => format!(
                "RENEW claim '{scope}' (fence {}) by +{}m?",
                witness.as_inner().fence,
                crate::core::claim_renew_minutes_for_scope(scope)
            ),
            Self::ReleaseClaim { witness, scope } => format!(
                "RELEASE claim '{scope}' (fence {}) immediately?",
                witness.as_inner().fence
            ),
            Self::ForceClearFinalizer { witness } => {
                let p = witness.as_inner();
                format!(
                    "FORCE-CLEAR finalizer '{}' on attempt '{}' (reason: \"{}\")?",
                    crate::core::finalizer_key_wire_str(p.key),
                    p.attempt_id,
                    p.reason
                )
            }
            Self::PromptAttempt {
                witness,
                agent_name,
            } => {
                let preview: String = witness.as_inner().text.chars().take(60).collect();
                format!("SEND PROMPT to '{agent_name}': \"{preview}\"?")
            }
            Self::InterruptAttempt { agent_name, .. } => {
                format!("INTERRUPT active agent '{agent_name}' (sends Ctrl-C)?")
            }
            Self::RevokeToken { witness } => format!(
                "REVOKE API token '{}' permanently?",
                witness.as_inner().token_id
            ),
            _ => return None,
        };
        Some(msg)
    }

    fn summary_policy_and_remediate(&self) -> Option<String> {
        let msg = match self {
            Self::DecidePrApproval { witness } => {
                let p = witness.as_inner();
                let verb = if p.approve { "APPROVE" } else { "REJECT" };
                format!(
                    "{verb} PR gate '{}' (candidate '{}')?",
                    p.approval_id, p.candidate_id
                )
            }
            Self::ReloadConfig {
                machine_slot,
                autonomous_reconcile,
                auto_remediate,
                reload_from_disk,
                ..
            } => format_reload_config_summary(
                machine_slot.as_ref(),
                *autonomous_reconcile,
                *auto_remediate,
                *reload_from_disk,
            ),
            Self::ApplyRemediation {
                repository,
                branch,
                revision,
                candidate_id,
                gate_name,
                error_summary,
                ..
            } => {
                let rev_short: String = revision.chars().take(12).collect();
                let err_preview: String = error_summary.chars().take(48).collect();
                format!(
                    "APPLY REMEDIATION for '{repository}'@{branch} ({rev_short}, candidate '{candidate_id}', gate '{gate_name}'): \"{err_preview}\"?"
                )
            }
            Self::ApplyComputeScale {
                witness,
                min_workers,
                max_workers,
                queue_depth,
                active_workers,
                idle_workers,
                pressure_permille,
            } => {
                let p = witness.as_inner();
                let provider = crate::core::compute_provider_wire_str(p.provider);
                let pct = (*pressure_permille).min(MAX_PRESSURE_PERMILLE) / PERMILLE_TO_PCT_DIV;
                format!(
                    "APPLY COMPUTE SCALE on pool '{}' ({provider}, bounds {min_workers}..={max_workers}, queue={queue_depth}, active={active_workers}, idle={idle_workers}, pressure={pct}%)?",
                    p.pool_id,
                )
            }
            _ => return None,
        };
        Some(msg)
    }

    fn summary_merge_train(&self) -> Option<String> {
        let msg = match self {
            Self::MergeTrainPause { reason, .. } => {
                match reason.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(r) => format!(
                        "PAUSE merge train (reason: \"{r}\"; stops launching new merge batches)?"
                    ),
                    None => "PAUSE merge train (stops launching new merge batches)?".to_owned(),
                }
            }
            Self::MergeTrainResume { .. } => {
                "RESUME merge train (re-enables automatic merge batches)?".to_owned()
            }
            Self::MergeTrainDequeue {
                witness,
                reason,
                cancels_in_flight,
                active_batch_id,
            } => {
                let pr_number = witness.as_inner().pr_number;
                if *cancels_in_flight {
                    let batch_note = active_batch_id
                        .as_deref()
                        .map(|id| format!(" {}", crate::core::abbreviate_id(id, 12)))
                        .unwrap_or_default();
                    format!(
                        "EJECT IN-FLIGHT PR #{pr_number} (CANCELS active batch{batch_note} CI & unwinds train! reason: \"{reason}\")?"
                    )
                } else {
                    format!("DEQUEUE PR #{pr_number} from merge train (reason: \"{reason}\")?")
                }
            }
            Self::MergeTrainFlush { .. } => {
                "FLUSH merge train now (force-plan next speculative batch without waiting for partial-batch timer)?".to_owned()
            }
            Self::MergeTrainReorder { witness } => {
                let p = witness.as_inner();
                format!(
                    "REORDER PR #{} to merge queue position #{}?",
                    p.pr_number, p.new_position
                )
            }
            Self::MergeTrainEnqueue { witness, .. } => {
                let p = witness.as_inner();
                let short_sha: String = p.head_sha.chars().take(8).collect();
                format!(
                    "ENQUEUE PR #{} ({} -> {} @ {short_sha}) onto merge train?",
                    p.pr_number, p.repository, p.target_branch
                )
            }
            _ => return None,
        };
        Some(msg)
    }
}

fn format_reload_config_summary(
    machine_slot: Option<&(String, u32)>,
    autonomous_reconcile: Option<bool>,
    auto_remediate: Option<bool>,
    is_reload_from_disk: bool,
) -> String {
    let mut parts = Vec::with_capacity(4);
    if is_reload_from_disk {
        parts.push("reload from disk".to_owned());
    }
    if let Some((machine, max_slots)) = machine_slot {
        parts.push(format!("machine '{machine}' max_slots={max_slots}"));
    }
    if let Some(is_enabled) = autonomous_reconcile {
        parts.push(format!("autonomous_reconcile={is_enabled}"));
    }
    if let Some(is_enabled) = auto_remediate {
        parts.push(format!("auto_remediate={is_enabled}"));
    }
    if parts.is_empty() {
        "RELOAD live fleet config (no-op patch)?".to_owned()
    } else {
        format!("RELOAD live fleet config ({})?", parts.join(", "))
    }
}
