//! Unit tests for `hc` connection register and remove request validation.

fn sample_valid_hc_register_form() -> crate::core::HcConnectionRegisterForm {
    crate::core::HcConnectionRegisterForm {
        label: "alice-local".to_owned(),
        socket_path: "/run/user/1001/herdr-core/daemon.sock".to_owned(),
        herdr_machine: "alice-dev".to_owned(),
        machine: "aspen3".to_owned(),
    }
}

#[test]
fn validates_hc_connection_register_positive_and_minimal() {
    let valid_form = sample_valid_hc_register_form();
    let req = crate::core::build_hc_connection_register_request(&valid_form, Some(77))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(req.label, "alice-local");
    assert_eq!(
        req.socket_path.as_deref(),
        Some("/run/user/1001/herdr-core/daemon.sock")
    );
    assert_eq!(req.herdr_machine.as_deref(), Some("alice-dev"));
    assert_eq!(
        req.machine
            .as_ref()
            .map(kiln_fleet_core::wire_types::MachineLabel::as_str),
        Some("aspen3")
    );
    assert_eq!(req.expected_rv, Some(77));

    let encoded = serde_json::to_string(&req).unwrap_or_default();
    assert_eq!(
        serde_json::from_str::<kiln_fleet_core::wire_types::HcConnectionRegisterRequest>(&encoded)
            .ok(),
        Some(req.clone())
    );
    let auth = crate::core::suite::test_peer_admin_auth();
    let reg_witness =
        crate::core::prove_hc_connection_register(&auth, "alice-local", "aspen3", &[], false)
            .unwrap_or_else(|_| unreachable!());
    assert!(
        crate::core::PendingMutation::RegisterHcConnection {
            witness: reg_witness,
            request: req,
        }
        .summary()
        .contains("alice-local")
    );

    let minimal = crate::core::HcConnectionRegisterForm {
        label: "My local hc".to_owned(),
        ..crate::core::HcConnectionRegisterForm::default()
    };
    let min_req = crate::core::build_hc_connection_register_request(&minimal, None)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(min_req.label, "My local hc");
    assert!(min_req.socket_path.is_none());
    assert!(min_req.herdr_machine.is_none());
    assert!(min_req.machine.is_none());
}

#[test]
fn rejects_invalid_hc_connection_register_forms() {
    let valid_form = sample_valid_hc_register_form();

    let empty_label = crate::core::HcConnectionRegisterForm::default();
    assert!(crate::core::build_hc_connection_register_request(&empty_label, None).is_err());

    let mut rel_sock = valid_form.clone();
    rel_sock.socket_path = "run/user/1001/daemon.sock".to_owned();
    assert!(crate::core::build_hc_connection_register_request(&rel_sock, None).is_err());

    let mut traversal_sock = valid_form.clone();
    traversal_sock.socket_path = "/run/user/../etc/passwd".to_owned();
    assert!(crate::core::build_hc_connection_register_request(&traversal_sock, None).is_err());

    let mut bad_hm = valid_form.clone();
    bad_hm.herdr_machine = "bad/machine".to_owned();
    assert!(crate::core::build_hc_connection_register_request(&bad_hm, None).is_err());

    let mut bad_machine = valid_form;
    bad_machine.machine = "Bad_Host!".to_owned();
    assert!(crate::core::build_hc_connection_register_request(&bad_machine, None).is_err());
}

#[test]
fn validates_hc_connection_remove_requests() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let rem = crate::core::build_hc_connection_remove_request("Alice-Local", Some(88))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(rem.id.as_str(), "alice-local");
    assert_eq!(rem.expected_rv, Some(88));
    let rem_witness =
        crate::core::prove_hc_connection_remove(&auth, "alice-local", true, "britton")
            .unwrap_or_else(|_| unreachable!());
    assert!(
        crate::core::PendingMutation::RemoveHcConnection {
            witness: rem_witness,
            request: rem,
            label: "alice-local".to_owned(),
        }
        .summary()
        .contains("REMOVE")
    );
    assert!(crate::core::build_hc_connection_remove_request("all", None).is_err());
    assert!(crate::core::build_hc_connection_remove_request("ALL", None).is_err());
    assert!(crate::core::build_hc_connection_remove_request("../bad", None).is_err());
}
