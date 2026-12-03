#[test]
fn parses_api_tokens_redacted_valid_rows() {
    let valid = serde_json::json!({
        "tokens": [
            {
                "token_id": "tok_01",
                "label": "deploy-bot",
                "owner": "britton",
                "role": "admin",
                "allowed_repos": ["onixresearch/*", "brittonr/aspen"],
                "digest_blake3": "should-never-be-stored",
                "token": "kiln_secret_should_be_ignored",
                "created_ms": 1_000,
                "expires_ms": 2_000,
                "revoked_at_ms": null
            },
            {
                "token_id": "tok_02",
                "label": "old-ci",
                "owner": "ci-runner",
                "role": "read_only",
                "allowed_repos": [],
                "created_ms": 500,
                "expires_ms": 1_500,
                "revoked_at_ms": 1_200
            },
            { "token_id": "", "owner": "bad", "role": "admin" },
            { "token_id": "tok_missing_role", "owner": "bad" },
            "not-an-object"
        ]
    });

    let parsed = crate::core::parse_tokens_json(&valid);
    assert_eq!(parsed.len(), 2);
    assert_eq!(
        parsed.first(),
        Some(&crate::core::ApiTokenView {
            token_id: "tok_01".to_owned(),
            label: "deploy-bot".to_owned(),
            owner: "britton".to_owned(),
            role: "admin".to_owned(),
            allowed_repos: vec!["onixresearch/*".to_owned(), "brittonr/aspen".to_owned()],
            created_ms: 1_000,
            expires_ms: 2_000,
            revoked_at_ms: None,
        })
    );
    assert_eq!(parsed.get(1).and_then(|t| t.revoked_at_ms), Some(1_200));

    let serialized = serde_json::to_string(&parsed).unwrap_or_default();
    assert!(!serialized.contains("should-never-be-stored"));
    assert!(!serialized.contains("kiln_secret_should_be_ignored"));
}

#[test]
fn rejects_malformed_api_tokens_and_formats_revoke_summary() {
    assert!(crate::core::parse_tokens_json(&serde_json::json!({})).is_empty());
    assert!(crate::core::parse_tokens_json(&serde_json::json!({"tokens": "bad"})).is_empty());
    assert!(crate::core::parse_tokens_json(&serde_json::json!({"tokens": [{}]})).is_empty());

    let auth = crate::core::suite::test_peer_admin_auth();
    let revoke_witness =
        crate::core::prove_token_revoke(&auth, "tok_01", false).unwrap_or_else(|_| unreachable!());
    let revoke = crate::core::PendingMutation::RevokeToken {
        witness: revoke_witness,
    };
    assert!(revoke.summary().contains("REVOKE API token 'tok_01'"));
}

#[test]
fn parses_pr_approvals_and_rejects_malformed() {
    let valid = serde_json::json!({
        "approvals": [
            {
                "approval_id": "apr_01",
                "repository": "onixresearch/kiln",
                "pull_request_number": 77,
                "candidate_id": "cand-abc",
                "revision": "deadbeef1234",
                "author": "ext-dev",
                "association": "first_time_contributor",
                "status": "pending",
                "decided_by": null,
                "reason": null
            },
            {
                "approval_id": "apr_02",
                "repository": "onixresearch/kiln",
                "pull_request_number": 78,
                "candidate_id": "cand-def",
                "revision": "cafebabe5678",
                "author": "contrib",
                "status": "approved",
                "decided_by": "britton-desktop",
                "reason": "reviewed diff"
            },
            {
                "approval_id": "apr_missing_pr_num",
                "repository": "onixresearch/kiln",
                "candidate_id": "cand-bad",
                "status": "pending"
            },
            {}
        ]
    });

    let parsed = crate::core::parse_approvals_json(&valid);
    assert_eq!(parsed.len(), 2);
    assert_eq!(
        parsed.first(),
        Some(&crate::core::PrApprovalView {
            approval_id: "apr_01".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            pull_request_number: 77,
            candidate_id: "cand-abc".to_owned(),
            revision: "deadbeef1234".to_owned(),
            author: "ext-dev".to_owned(),
            status: "pending".to_owned(),
            decided_by: None,
            reason: None,
        })
    );
    assert_eq!(
        parsed.get(1).and_then(|a| a.decided_by.as_deref()),
        Some("britton-desktop")
    );
    assert_eq!(
        parsed.get(1).and_then(|a| a.reason.as_deref()),
        Some("reviewed diff")
    );
    assert!(crate::core::parse_approvals_json(&serde_json::json!({})).is_empty());
    assert!(crate::core::parse_approvals_json(&serde_json::json!({"approvals": null})).is_empty());
}

#[test]
fn formats_pr_approval_decision_mutation_summaries() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let approve_witness = crate::core::prove_pr_approval_decision(
        &auth,
        &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
            approval_id: "apr_01",
            repository: Some("onixresearch/kiln"),
            candidate_id: "cand-abc",
            is_pending: true,
            approve: true,
            reason: Some("lgtm"),
        },
    )
    .unwrap_or_else(|_| unreachable!());
    let approve = crate::core::PendingMutation::DecidePrApproval {
        witness: approve_witness,
    };
    assert!(approve.summary().contains("APPROVE PR gate 'apr_01'"));
    assert!(approve.summary().contains("cand-abc"));

    let reject_witness = crate::core::prove_pr_approval_decision(
        &auth,
        &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
            approval_id: "apr_01",
            repository: Some("onixresearch/kiln"),
            candidate_id: "cand-abc",
            is_pending: true,
            approve: false,
            reason: None,
        },
    )
    .unwrap_or_else(|_| unreachable!());
    let reject = crate::core::PendingMutation::DecidePrApproval {
        witness: reject_witness,
    };
    assert!(reject.summary().contains("REJECT PR gate 'apr_01'"));
}

#[test]
fn parses_workload_identity_discovery_and_jwks_valid() {
    let discovery = serde_json::json!({
        "issuer": "https://kiln.blr.dev",
        "jwks_uri": "https://kiln.blr.dev/.well-known/jwks.json",
        "id_token_signing_alg_values_supported": ["EdDSA"]
    });
    let jwks = serde_json::json!({
        "keys": [
            {
                "kty": "OKP", "crv": "Ed25519", "use": "sig",
                "alg": "EdDSA", "kid": "0123456789abcdef", "x": "abc"
            },
            {
                "kty": "OKP", "crv": "Ed25519", "use": "sig",
                "alg": "EdDSA", "kid": "fedcba9876543210", "x": "def"
            }
        ]
    });
    assert_eq!(
        crate::core::parse_workload_identity_json(&discovery, &jwks),
        Some(crate::core::WorkloadIdentityView {
            issuer: "https://kiln.blr.dev".to_owned(),
            jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
            key_count: 2,
            active_kid: Some("0123456789abcdef".to_owned()),
        })
    );
    assert_eq!(
        crate::core::parse_workload_identity_json(&discovery, &serde_json::json!({ "keys": [] })),
        Some(crate::core::WorkloadIdentityView {
            issuer: "https://kiln.blr.dev".to_owned(),
            jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
            key_count: 0,
            active_kid: None,
        })
    );
}

#[test]
fn rejects_malformed_workload_identity_discovery_and_jwks() {
    let discovery = serde_json::json!({
        "issuer": "https://kiln.blr.dev",
        "jwks_uri": "https://kiln.blr.dev/.well-known/jwks.json",
        "id_token_signing_alg_values_supported": ["EdDSA"]
    });
    let jwks = serde_json::json!({ "keys": [] });

    assert_eq!(
        crate::core::parse_workload_identity_json(&serde_json::json!({}), &jwks),
        None
    );
    assert_eq!(
        crate::core::parse_workload_identity_json(
            &serde_json::json!({ "issuer": "ftp://bad", "jwks_uri": "https://kiln.blr.dev/jwks" }),
            &jwks
        ),
        None
    );
    assert_eq!(
        crate::core::parse_workload_identity_json(&discovery, &serde_json::json!({})),
        None
    );
    assert_eq!(
        crate::core::parse_workload_identity_json(
            &discovery,
            &serde_json::json!({ "keys": ["bad"] })
        ),
        None
    );
}
