fn rich_work_queue_fixture() -> serde_json::Value {
    serde_json::json!({
        "ready_unclaimed": 1,
        "total_ranked": 105,
        "total_blocked": 1,
        "truncated": true,
        "ranked": [
            {
                "identity": "id-fleet",
                "priority": 10,
                "repository": "onixresearch/kiln",
                "title": "implement-gate",
                "permitted_paths": ["crates/kiln-fleet", "src/"],
                "sources": [{ "kind": "cairn_task" }],
                "interactive": true,
                "exhausted": false,
                "attempt_count": 0,
                "budget_attempts": 2,
                "dispatch_target": "fleet",
                "deferral_reason": null
            },
            {
                "identity": "id-exh",
                "priority": 20,
                "repository": "onixresearch/kiln",
                "title": "greet-by-name",
                "permitted_paths": ["src/"],
                "sources": [{ "kind": "cairn_task" }],
                "interactive": true,
                "exhausted": true,
                "attempt_count": 2,
                "budget_attempts": 2,
                "dispatch_target": "fleet",
                "deferral_reason": "attempt budget exhausted"
            },
            {
                "identity": "id-lat",
                "priority": 30,
                "repository": "onixresearch/lattice",
                "title": "non-interactive-job",
                "permitted_paths": ["docs/"],
                "sources": [{ "kind": "github_issue" }],
                "interactive": false,
                "exhausted": false,
                "attempt_count": 0,
                "budget_attempts": 2,
                "dispatch_target": "lattice",
                "deferral_reason": "work does not permit interactive_agent; left for Lattice"
            }
        ],
        "blocked": [
            {
                "identity": "id-blk",
                "repository": "onixresearch/kiln",
                "title": "blocked-work",
                "sources": [{ "kind": "cairn_task" }],
                "reasons": ["waiting on dependency"]
            }
        ]
    })
}

#[test]
fn work_queue_badges_summary_and_secondary_meta() {
    let rich_work_json = rich_work_queue_fixture();
    let work_rows = crate::core::parse_work_json(&rich_work_json);
    let (meta_map, summary) = crate::core::parse_work_meta_and_summary(&rich_work_json);
    assert_eq!(summary.ready_unclaimed, 1);
    assert_eq!(summary.total_ranked, 105);
    assert_eq!(summary.total_blocked, 1);
    assert!(summary.truncated);

    let fleet_row = work_rows.first().unwrap_or_else(|| unreachable!());
    let exh_row = work_rows.get(1).unwrap_or_else(|| unreachable!());
    let lat_row = work_rows.get(2).unwrap_or_else(|| unreachable!());
    let blk_row = work_rows.get(3).unwrap_or_else(|| unreachable!());

    let fleet_meta = meta_map.get(&crate::core::work_meta_key(
        &fleet_row.repository,
        &fleet_row.title,
    ));
    let exh_meta = meta_map.get(&crate::core::work_meta_key(
        &exh_row.repository,
        &exh_row.title,
    ));
    let lat_meta = meta_map.get(&crate::core::work_meta_key(
        &lat_row.repository,
        &lat_row.title,
    ));
    let blk_meta = meta_map.get(&crate::core::work_meta_key(
        &blk_row.repository,
        &blk_row.title,
    ));

    assert_eq!(
        crate::core::classify_work_badge(fleet_row, fleet_meta),
        ("INT", crate::core::SignalTone::Success)
    );
    assert_eq!(
        crate::core::classify_work_badge(exh_row, exh_meta),
        ("EXH", crate::core::SignalTone::Danger)
    );
    assert_eq!(
        crate::core::classify_work_badge(lat_row, lat_meta),
        ("LAT", crate::core::SignalTone::Queued)
    );
    assert_eq!(
        crate::core::classify_work_badge(blk_row, blk_meta),
        ("BLK", crate::core::SignalTone::Warning)
    );
    assert_eq!(
        crate::core::summarize_work_queue(&work_rows, &meta_map, &summary),
        crate::core::WorkQueueCounts {
            total: 106,
            fleet_ready: 1,
            lattice: 1,
            exhausted: 1,
            blocked: 1,
            truncated: true,
        }
    );
    assert_eq!(
        crate::core::format_work_secondary_meta(exh_row, exh_meta).as_deref(),
        Some("2/2 attempts  ·  cairn_task  ·  attempt budget exhausted")
    );
    assert_eq!(
        crate::core::format_work_secondary_meta(fleet_row, fleet_meta).as_deref(),
        Some("cairn_task  ·  paths: crates/kiln-fleet, src/")
    );
}

#[test]
fn work_queue_filter_matching_covers_all_badges_and_reasons() {
    let rich_work_json = rich_work_queue_fixture();
    let work_rows = crate::core::parse_work_json(&rich_work_json);
    let (meta_map, _) = crate::core::parse_work_meta_and_summary(&rich_work_json);

    let fleet_row = work_rows.first().unwrap_or_else(|| unreachable!());
    let exh_row = work_rows.get(1).unwrap_or_else(|| unreachable!());
    let lat_row = work_rows.get(2).unwrap_or_else(|| unreachable!());
    let blk_row = work_rows.get(3).unwrap_or_else(|| unreachable!());

    let fleet_meta = meta_map.get(&crate::core::work_meta_key(
        &fleet_row.repository,
        &fleet_row.title,
    ));
    let exh_meta = meta_map.get(&crate::core::work_meta_key(
        &exh_row.repository,
        &exh_row.title,
    ));
    let lat_meta = meta_map.get(&crate::core::work_meta_key(
        &lat_row.repository,
        &lat_row.title,
    ));
    let blk_meta = meta_map.get(&crate::core::work_meta_key(
        &blk_row.repository,
        &blk_row.title,
    ));

    assert!(crate::core::work_matches_filter(
        fleet_row, fleet_meta, "int"
    ));
    assert!(crate::core::work_matches_filter(
        fleet_row, fleet_meta, "fleet"
    ));
    assert!(!crate::core::work_matches_filter(
        fleet_row, fleet_meta, "lattice"
    ));
    assert!(crate::core::work_matches_filter(exh_row, exh_meta, "exh"));
    assert!(crate::core::work_matches_filter(
        exh_row,
        exh_meta,
        "exhausted"
    ));
    assert!(crate::core::work_matches_filter(
        exh_row, exh_meta, "budget"
    ));
    assert!(crate::core::work_matches_filter(exh_row, exh_meta, "fleet"));
    assert!(!crate::core::work_matches_filter(
        exh_row, exh_meta, "lattice"
    ));
    assert!(crate::core::work_matches_filter(lat_row, lat_meta, "lat"));
    assert!(crate::core::work_matches_filter(
        lat_row, lat_meta, "lattice"
    ));
    assert!(crate::core::work_matches_filter(
        lat_row,
        lat_meta,
        "interactive_agent"
    ));
    assert!(!crate::core::work_matches_filter(
        lat_row, lat_meta, "ready"
    ));
    assert!(crate::core::work_matches_filter(blk_row, blk_meta, "blk"));
    assert!(crate::core::work_matches_filter(
        blk_row,
        blk_meta,
        "dependency"
    ));
}

fn legacy_work_fallback_inputs() -> (serde_json::Value, serde_json::Value, serde_json::Value) {
    let legacy_work_json = serde_json::json!({
        "ready_unclaimed": 1,
        "ranked": [
            { "identity": "id-legacy-exh", "priority": 10, "repository": "onixresearch/kiln", "title": "greet-by-name", "interactive": true },
            { "identity": "id-legacy-lat", "priority": 20, "repository": "onixresearch/lattice", "title": "sweeper", "interactive": false },
            { "identity": "id-legacy-deferred", "priority": 30, "repository": "onixresearch/kiln", "title": "waiting-slot", "interactive": true }
        ],
        "blocked": []
    });
    let attempts_json = serde_json::json!({
        "attempts": [
            { "work": "id-legacy-exh", "repository": "onixresearch/kiln", "title": "greet-by-name", "phase": "blocked" },
            { "work": "id-legacy-exh", "repository": "onixresearch/kiln", "title": "greet-by-name", "phase": "failed" }
        ]
    });
    let dispatch_json = serde_json::json!({
        "state": "running",
        "last_tick": {
            "deferred": [{ "work": "id-legacy-deferred", "reason": "all available machines are draining" }]
        }
    });
    (legacy_work_json, attempts_json, dispatch_json)
}

#[test]
fn work_queue_legacy_fallback_infers_exhausted_lattice_and_deferred() {
    let (legacy_work_json, attempts_json, dispatch_json) = legacy_work_fallback_inputs();
    let legacy_rows = crate::core::parse_work_json(&legacy_work_json);
    let (mut legacy_meta, legacy_summary) =
        crate::core::parse_work_meta_and_summary(&legacy_work_json);
    assert_eq!(legacy_summary.total_ranked, 3);
    assert!(!legacy_summary.truncated);

    crate::core::enrich_work_meta_with_fallbacks(
        &legacy_rows,
        &mut legacy_meta,
        Some(&attempts_json),
        Some(&dispatch_json),
    );

    let legacy_exh = legacy_meta
        .get(&crate::core::work_meta_key(
            "onixresearch/kiln",
            "greet-by-name",
        ))
        .unwrap_or_else(|| unreachable!());
    assert!(legacy_exh.exhausted);
    assert_eq!(legacy_exh.attempt_count, 2);
    assert_eq!(
        legacy_exh.deferral_reason.as_deref(),
        Some("attempt budget exhausted")
    );

    let legacy_lat = legacy_meta
        .get(&crate::core::work_meta_key(
            "onixresearch/lattice",
            "sweeper",
        ))
        .unwrap_or_else(|| unreachable!());
    assert!(!legacy_lat.exhausted);
    assert_eq!(legacy_lat.dispatch_target, "lattice");
    assert_eq!(
        legacy_lat.deferral_reason.as_deref(),
        Some("work does not permit interactive_agent; left for Lattice")
    );

    let legacy_def = legacy_meta
        .get(&crate::core::work_meta_key(
            "onixresearch/kiln",
            "waiting-slot",
        ))
        .unwrap_or_else(|| unreachable!());
    assert!(!legacy_def.exhausted);
    assert_eq!(
        legacy_def.deferral_reason.as_deref(),
        Some("all available machines are draining")
    );
}
