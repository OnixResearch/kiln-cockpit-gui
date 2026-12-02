//! Unit tests for `hc` connections list parsing, synthetic fallback, and active profile resolution.

fn sample_hc_connections_payload() -> serde_json::Value {
    serde_json::json!({
        "rv": 42,
        "active_principal": "alice",
        "connections": [
            {
                "id": "all",
                "owner": "all",
                "label": "All Fleet Hosts",
                "scope": "all",
                "backend": "herdr",
                "active": true,
                "source": "builtin",
                "created_at_ms": 0
            },
            {
                "id": "alice-local",
                "owner": "alice",
                "label": "alice-local",
                "scope": "user",
                "backend": "herdr",
                "machine": "aspen3",
                "socket_path": "/run/user/1001/herdr-core/daemon.sock",
                "herdr_machine": "alice-box",
                "active": true,
                "source": "dynamic",
                "created_at_ms": 1_733_000_000_000u64
            },
            {
                "id": "alice-static",
                "owner": "alice",
                "label": "Alice Static",
                "scope": "user",
                "backend": "herdr",
                "active": true,
                "source": "static",
                "created_at_ms": 0
            }
        ]
    })
}

#[test]
fn parses_hc_connections_list_and_effective_chips() {
    let payload = sample_hc_connections_payload();
    let parsed = crate::core::parse_hc_connections_json(&payload).unwrap_or_else(|| unreachable!());
    assert_eq!(parsed.rv, 42);
    assert_eq!(parsed.active_principal, "alice");
    assert_eq!(parsed.connections.len(), 3);

    let effective = crate::core::effective_hc_connections(&parsed.connections);
    assert_eq!(effective.len(), 3);
    assert_eq!(effective.first().map(|c| c.id.as_str()), Some("all"));
    assert_eq!(
        effective
            .first()
            .map(crate::core::format_hc_connection_chip_label),
        Some("ALL (FLEET)".to_owned())
    );
    assert_eq!(
        effective
            .get(1)
            .map(crate::core::format_hc_connection_chip_label),
        Some("alice-local · @alice".to_owned())
    );
    assert_eq!(
        effective
            .first()
            .map(crate::core::is_removable_hc_connection),
        Some(false)
    );
    assert_eq!(
        effective
            .get(1)
            .map(crate::core::is_removable_hc_connection),
        Some(true)
    );
    assert_eq!(
        effective
            .get(2)
            .map(crate::core::is_removable_hc_connection),
        Some(false)
    );
}

#[test]
fn hc_connections_synthetic_all_profile_and_negatives() {
    let synth = crate::core::synthetic_all_hc_connections_response();
    assert_eq!(synth.connections.len(), 1);
    assert_eq!(
        synth.connections.first().map(|c| c.id.as_str()),
        Some("all")
    );
    assert_eq!(
        synth.connections.first().map(|c| c.scope),
        Some(kiln_fleet_core::wire_types::HcConnectionScope::All)
    );

    let profile_dto = serde_json::json!({
        "connection": {
            "id": "bob-local",
            "owner": "bob",
            "label": "Bob Local",
            "scope": "user",
            "backend": "herdr",
            "socket_path": "/run/user/1002/herdr-core/daemon.sock",
            "active": true,
            "source": "dynamic",
            "created_at_ms": 1_733_000_000_123u64
        }
    });
    let prof = crate::core::parse_hc_connection_profile_json(&profile_dto)
        .unwrap_or_else(|| unreachable!());
    assert_eq!(prof.id, "bob-local");
    assert_eq!(
        prof.socket_path.as_deref(),
        Some("/run/user/1002/herdr-core/daemon.sock")
    );

    assert!(crate::core::parse_hc_connections_json(&serde_json::json!({})).is_none());
    assert!(crate::core::parse_hc_connections_json(&serde_json::json!([])).is_none());
    assert!(
        crate::core::parse_hc_connections_json(&serde_json::json!({"connections": "bad"}))
            .is_none()
    );
}

#[test]
fn active_hc_connection_falls_back_to_all_when_removed() {
    let all = crate::core::synthetic_all_hc_connection_profile();
    let alice = kiln_fleet_core::wire_types::HcConnectionProfileDto {
        id: "alice-local".to_owned(),
        owner: "alice".to_owned(),
        label: "Alice Local".to_owned(),
        scope: kiln_fleet_core::wire_types::HcConnectionScope::User,
        backend: "herdr".to_owned(),
        machine: Some("aspen3".to_owned()),
        socket_path: Some("/run/user/1001/herdr-core/daemon.sock".to_owned()),
        herdr_machine: None,
        active: true,
        source: "dynamic".to_owned(),
        created_at_ms: 100,
    };
    let with_alice = vec![all.clone(), alice];
    assert_eq!(
        crate::core::resolve_active_hc_connection("alice-local", &with_alice),
        "alice-local"
    );
    assert_eq!(
        crate::core::format_hc_connection_header_badge("alice-local", &with_alice),
        "HC: Alice Local"
    );
    assert_eq!(
        crate::core::format_hc_connection_header_badge("all", &with_alice),
        "HC: ALL"
    );

    let after_removal = vec![all];
    assert_eq!(
        crate::core::resolve_active_hc_connection("alice-local", &after_removal),
        "all"
    );
    assert_eq!(
        crate::core::format_hc_connection_header_badge("all", &after_removal),
        "HC: ALL"
    );
}
