//! PendingMutation confirmation summaries (work, windows, projects, Cairn, sessions, Slurm, HC).

impl super::beacon::PendingMutation {
    pub(super) fn summary_work_and_windows(&self) -> Option<String> {
        let msg = match self {
            Self::AdmitWork {
                witness,
                interactive,
                ..
            } => {
                let p = witness.as_inner();
                let target = if *interactive { "FLEET" } else { "LATTICE" };
                format!(
                    "ADMIT WORK '{}' on '{}' (P{}, {target}, budget {})?",
                    p.title,
                    p.repository,
                    p.priority.get(),
                    p.budget_attempts.get()
                )
            }
            Self::ReprioritizeWork { witness, title, .. } => format!(
                "REPRIORITIZE work '{title}' to P{}?",
                witness.as_inner().target_priority.get()
            ),
            Self::ResetWorkBudget {
                title,
                add_attempts,
                ..
            } => format!("ADD +{add_attempts} attempts to work '{title}' budget?"),
            Self::PromoteWorkFleet {
                title, interactive, ..
            } => {
                if *interactive {
                    format!("PROMOTE work '{title}' to Fleet interactive dispatch?")
                } else {
                    format!("DEMOTE work '{title}' to Lattice batch dispatch?")
                }
            }
            Self::CancelWork { title, reason, .. } => {
                format!("CANCEL work '{title}' (reason: \"{reason}\")?")
            }
            Self::SendWindowText { witness } => {
                let p = witness.as_inner();
                let preview: String = p.text.as_deref().unwrap_or("").chars().take(48).collect();
                format!("SEND TEXT to {}:{}: \"{preview}\"?", p.machine, p.pane_id)
            }
            Self::SendWindowKeys { witness, keys } => {
                let p = witness.as_inner();
                format!(
                    "SEND KEYS [{}] to {}:{}?",
                    keys.join(" "),
                    p.machine,
                    p.pane_id
                )
            }
            Self::InterruptWindow { witness } => {
                let p = witness.as_inner();
                format!("INTERRUPT pane {}:{} (Ctrl-C)?", p.machine, p.pane_id)
            }
            _ => return None,
        };
        Some(msg)
    }

    pub(super) fn summary_projects(&self) -> Option<String> {
        let msg = match self {
            Self::EnrollProject { witness, mode, .. } => {
                let p = witness.as_inner();
                format!(
                    "ENROLL project '{}' ({}, mode={mode})?",
                    p.project, p.repository
                )
            }
            Self::RemoveProject {
                witness,
                cancel_queued_work,
                ..
            } => {
                let repo = &witness.as_inner().repository;
                if *cancel_queued_work {
                    format!("REMOVE project '{repo}' and cancel its queued work?")
                } else {
                    format!("REMOVE project '{repo}' from dynamic registry?")
                }
            }
            _ => return None,
        };
        Some(msg)
    }

    pub(super) fn summary_cairn(&self) -> Option<String> {
        let msg = match self {
            Self::CairnCreate { witness, .. } => {
                let p = witness.as_inner();
                format!(
                    "CREATE Cairn change '{}' on '{}'?",
                    p.change_id, p.repository
                )
            }
            Self::CairnUpdateArtifact { witness, .. } => {
                let p = witness.as_inner();
                format!(
                    "SAVE Cairn '{}.md' on '{}' ({})?",
                    p.artifact, p.repository, p.change_id
                )
            }
            Self::CairnValidate { witness } => {
                let p = witness.as_inner();
                format!(
                    "VALIDATE Cairn gates for '{}' on '{}'?",
                    p.change_id, p.repository
                )
            }
            Self::CairnDepend { witness } => {
                let p = witness.as_inner();
                let action = if p.add { "ADD" } else { "REMOVE" };
                format!(
                    "{action} Cairn dependency '{}' on '{}' ({})?",
                    p.dependency, p.repository, p.change_id
                )
            }
            Self::CairnPromote {
                witness,
                interactive,
                ..
            } => {
                let p = witness.as_inner();
                let target = if *interactive { "FLEET" } else { "LATTICE" };
                format!(
                    "PROMOTE Cairn change '{}' on '{}' to work queue (P{}, {target}, budget {})?",
                    p.change_id,
                    p.repository,
                    p.priority.get(),
                    p.budget_attempts.get()
                )
            }
            Self::CairnArchive { witness, .. } => {
                let p = witness.as_inner();
                format!(
                    "ARCHIVE Cairn change '{}' on '{}'?",
                    p.change_id, p.repository
                )
            }
            _ => return None,
        };
        Some(msg)
    }

    pub(super) fn summary_sessions_slurm_hc(&self) -> String {
        match self {
            Self::RenewSession {
                witness,
                tool,
                lease_minutes,
            } => {
                let session = &witness.as_inner().session;
                let mins = lease_minutes.unwrap_or(crate::core::CLAIM_RENEW_MINUTES);
                match tool.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(t) => format!(
                        "RENEW all live claims for session '{session}' (tool '{t}') by +{mins}m?"
                    ),
                    None => format!("RENEW all live claims for session '{session}' by +{mins}m?"),
                }
            }
            Self::SubmitSlurmJob { witness, .. } => {
                let p = witness.as_inner();
                let cmd_preview: String = p.command.join(" ").chars().take(48).collect();
                format!(
                    "SUBMIT SLURM JOB on '{}' ({} CPU, {} MiB, {} GPU, {}m): \"{cmd_preview}\"?",
                    p.partition, p.cpus, p.memory_mb, p.gpus, p.time_limit_minutes,
                )
            }
            Self::LaunchSlurmCairnDag { witness } => {
                let p = witness.as_inner();
                let root = p.root_change_id.as_ref().map_or(
                    "ALL READY",
                    kiln_fleet_core::wire_types::CairnChangeId::as_str,
                );
                let cpus = p.cpus.unwrap_or(crate::core::DEFAULT_SLURM_CAIRN_DAG_CPUS);
                format!(
                    "LAUNCH SLURM AGENT DAG on '{}' (root={root}, agent={}, partition={}, {cpus} CPU)?",
                    p.repository, p.agent_kind, p.partition,
                )
            }
            Self::CancelSlurmJob {
                witness,
                external_ref,
                reason,
            } => format!(
                "CANCEL SLURM JOB {} ({external_ref}, reason: \"{reason}\")?",
                crate::core::abbreviate_id(&witness.as_inner().job_id, 12),
            ),
            Self::RegisterHcConnection { request, .. } => format_hc_register_summary(request),
            Self::RemoveHcConnection { witness, label, .. } => format!(
                "REMOVE per-user hc connection '{}' ({})?",
                label,
                witness.as_inner().connection_id
            ),
            Self::AnswerDecision { witness } => format!(
                "ANSWER decision {} with \"{}\"?",
                crate::core::abbreviate_id(witness.decision_id(), 12),
                witness.answer_text().chars().take(64).collect::<String>(),
            ),
            _ => String::new(),
        }
    }
}

fn format_hc_register_summary(
    request: &kiln_fleet_core::wire_types::HcConnectionRegisterRequest,
) -> String {
    let mut details = Vec::with_capacity(3);
    if let Some(sock) = request.socket_path.as_deref() {
        details.push(format!("socket={sock}"));
    }
    if let Some(hm) = request.herdr_machine.as_deref() {
        details.push(format!("herdr={hm}"));
    }
    if let Some(m) = request.machine.as_ref() {
        details.push(format!("machine={m}"));
    }
    if details.is_empty() {
        format!("REGISTER per-user hc connection '{}'?", request.label)
    } else {
        format!(
            "REGISTER per-user hc connection '{}' ({})?",
            request.label,
            details.join(", ")
        )
    }
}
