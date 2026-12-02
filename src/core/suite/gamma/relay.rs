//! Shared wire-types request serialization roundtrip checks across all 18 DTOs.

fn check_wire_serde<T>(dto: &T) -> T
where
    T: serde::Serialize + for<'de> serde::Deserialize<'de>,
{
    let json = serde_json::to_string(dto).unwrap_or_else(|_| unreachable!());
    serde_json::from_str::<T>(&json).unwrap_or_else(|_| unreachable!())
}

#[test]
fn serializes_work_wire_request_dtos() {
    let work_id = "0123456789abcdef".repeat(4);

    let admit: kiln_fleet_core::wire_types::WorkAdmitRequest =
        crate::core::build_admit_work_request(&crate::core::AdmitWorkSpec {
            repository: "OnixResearch/Kiln",
            title: "Ship typed DTOs",
            requested_outcome: "Compile-time parity",
            priority: 85,
            permitted_paths: &["src/core.rs".to_owned()],
            is_interactive: true,
            budget_attempts: 4,
        })
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(admit.repository.as_str(), "onixresearch/kiln");
    assert_eq!(admit.priority.get(), 85);
    assert_eq!(admit.budget_attempts.get(), 4);
    assert_eq!(check_wire_serde(&admit), admit);

    let (prio_path, prio_req): (String, kiln_fleet_core::wire_types::WorkPriorityRequest) =
        crate::core::build_reprioritize_work_typed(&work_id, 120)
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(prio_path, format!("/work/{work_id}/priority"));
    assert_eq!(check_wire_serde(&prio_req), prio_req);

    let (budget_path, budget_req): (String, kiln_fleet_core::wire_types::WorkResetBudgetRequest) =
        crate::core::build_reset_work_budget_typed(&work_id, 10).unwrap_or_else(|_| unreachable!());
    assert_eq!(budget_path, format!("/work/{work_id}/reset-budget"));
    assert_eq!(check_wire_serde(&budget_req), budget_req);

    let (promote_path, promote_req): (
        String,
        kiln_fleet_core::wire_types::WorkPromoteFleetRequest,
    ) = crate::core::build_promote_work_fleet_typed(&work_id, false)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(promote_path, format!("/work/{work_id}/promote-fleet"));
    assert_eq!(check_wire_serde(&promote_req), promote_req);

    let (cancel_path, cancel_req): (String, kiln_fleet_core::wire_types::WorkCancelRequest) =
        crate::core::build_cancel_work_typed(&work_id, "obsolete")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(cancel_path, format!("/work/{work_id}/cancel"));
    assert_eq!(check_wire_serde(&cancel_req), cancel_req);
}

#[test]
fn serializes_project_and_cairn_create_wire_request_dtos() {
    let enroll_req: kiln_fleet_core::wire_types::ProjectEnrollRequest =
        crate::core::build_enroll_project_request(
            "OnixResearch/Kiln",
            "kiln",
            Some("/home/brittonr/git/OnixResearch/kiln"),
            "dispatchable",
        )
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(enroll_req.repository.as_str(), "onixresearch/kiln");
    assert_eq!(
        enroll_req.mode,
        kiln_fleet_core::wire_types::ProjectMode::Dispatchable
    );
    assert_eq!(check_wire_serde(&enroll_req), enroll_req);

    let remove_req: kiln_fleet_core::wire_types::ProjectRemoveRequest =
        crate::core::build_remove_project_request("OnixResearch/Kiln", true)
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(remove_req.repository.as_str(), "onixresearch/kiln");
    assert_eq!(check_wire_serde(&remove_req), remove_req);

    let cairn_create: kiln_fleet_core::wire_types::CairnCreateRequest =
        crate::core::build_cairn_create_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "Share wire types",
            Some("fleet"),
        )
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(check_wire_serde(&cairn_create), cairn_create);

    let cairn_artifact: kiln_fleet_core::wire_types::CairnArtifactRequest =
        crate::core::build_cairn_artifact_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "design",
            "# Design\nShared crate",
        )
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        cairn_artifact.artifact,
        kiln_fleet_core::wire_types::CairnArtifactKind::Design
    );
    assert_eq!(check_wire_serde(&cairn_artifact), cairn_artifact);
}

#[test]
fn serializes_cairn_lifecycle_wire_request_dtos() {
    let cairn_validate: kiln_fleet_core::wire_types::CairnValidateRequest =
        crate::core::build_cairn_validate_request("onixresearch/kiln", "typed-wire-dtos")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(check_wire_serde(&cairn_validate), cairn_validate);

    let cairn_depend: kiln_fleet_core::wire_types::CairnDependRequest =
        crate::core::build_cairn_depend_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            "wire-routes",
            "add",
        )
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        cairn_depend.action,
        kiln_fleet_core::wire_types::CairnDependAction::Add
    );
    assert_eq!(check_wire_serde(&cairn_depend), cairn_depend);

    let cairn_promote: kiln_fleet_core::wire_types::CairnPromoteRequest =
        crate::core::build_cairn_promote_request(&crate::core::CairnPromoteSpec {
            repository: "onixresearch/kiln",
            change_id: "typed-wire-dtos",
            priority: 255,
            is_interactive: true,
            permitted_paths: &["src/client.rs".to_owned()],
            budget_attempts: 1,
        })
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(cairn_promote.priority.get(), 255);
    assert_eq!(cairn_promote.budget_attempts.get(), 1);
    assert_eq!(check_wire_serde(&cairn_promote), cairn_promote);

    let cairn_archive: kiln_fleet_core::wire_types::CairnArchiveRequest =
        crate::core::build_cairn_archive_request(
            "onixresearch/kiln",
            "typed-wire-dtos",
            Some("landed"),
        )
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(check_wire_serde(&cairn_archive), cairn_archive);
}

#[test]
fn serializes_merge_train_and_window_wire_request_dtos() {
    let mt_pause: kiln_fleet_core::wire_types::MergeTrainPauseRequest =
        crate::core::build_merge_train_pause_request(Some("brittonr"), Some("maintenance"));
    assert_eq!(check_wire_serde(&mt_pause), mt_pause);

    let mt_resume: kiln_fleet_core::wire_types::MergeTrainResumeRequest =
        crate::core::build_merge_train_resume_request(Some("brittonr"));
    assert_eq!(check_wire_serde(&mt_resume), mt_resume);

    let mt_dequeue: kiln_fleet_core::wire_types::MergeTrainDequeueRequest =
        crate::core::build_merge_train_dequeue_request(42, None, Some("operator dequeue"));
    assert_eq!(check_wire_serde(&mt_dequeue), mt_dequeue);

    let (send_path, send_req): (String, kiln_fleet_core::wire_types::WindowSendTextRequest) =
        crate::core::build_window_send_typed("britton-desktop", "t2p", "cargo test\n")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(send_path, "/machines/britton-desktop/windows/t2p/send");
    assert_eq!(check_wire_serde(&send_req), send_req);

    let (keys_path, keys_req): (String, kiln_fleet_core::wire_types::WindowSendKeysRequest) =
        crate::core::build_window_keys_typed("aspen3", "ws_1:p2", &["ctrl+c".to_owned()])
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(keys_path, "/machines/aspen3/windows/ws_1:p2/keys");
    assert_eq!(check_wire_serde(&keys_req), keys_req);
}
