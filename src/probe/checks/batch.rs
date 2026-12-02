//! Work-queue live Slurm subview layout invariants and job detail log parsing checks.

#[test]
fn work_queue_live_slurm_subview_invariants_and_detail_log_parsing() -> Result<(), String> {
    let detail = check_slurm_detail_parsing()?;
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Work)?;
    let (active, total) = crate::core::count_slurm_active_jobs(app.snapshot.slurm_status.as_ref());
    assert!(total >= active);

    app.work_sub_view = crate::core::WorkQueueSubView::LiveSlurm;
    app.slurm_selected_job_id = Some(detail.job.external_ref.clone());
    app.slurm_job_detail = Some(detail);
    app.slurm_work_submit_open = true;

    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(32);
    for is_dark in [false, true] {
        app.dark_mode = is_dark;
        for vp in [
            iced::Size::new(800.0, 600.0),
            iced::Size::new(1532.0, 966.0),
        ] {
            super::super::matrix::push_violations(
                &mut violations,
                super::super::engine::verify::inspect_app_view(
                    &app,
                    vp,
                    &tags,
                    &format!("live-slurm dark={is_dark} {}x{}", vp.width, vp.height),
                ),
            );
        }
    }
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    if let Ok(dir) = std::env::var("KILN_GUI_HIDPI_PNG_DIR") {
        app.dark_mode = false;
        app.slurm_work_submit_open = false;
        let pixmap = super::retina::render_hidpi_pixmap(&app, (1532.0, 966.0), 1.25)?;
        let out_path = std::path::PathBuf::from(dir).join("hidpi-125x-live-slurm.png");
        super::retina::save_bgra_pixmap_png(&pixmap, &out_path)?;
    }
    Ok(())
}

fn check_slurm_detail_parsing() -> Result<crate::core::SlurmJobDetailView, String> {
    assert!(crate::core::build_slurm_job_detail_subpath("../etc/passwd").is_err());
    assert!(crate::core::build_slurm_job_detail_subpath("   ").is_err());
    assert_eq!(
        crate::core::build_slurm_job_detail_subpath("1042")?,
        "/slurm/jobs/1042"
    );
    let detail_json = serde_json::json!({
        "job": {
            "correlation_id": "slurm-1042",
            "external_ref": "1042",
            "name": "cairn-dag:kiln-linear",
            "partition": "compute",
            "state": "RUNNING",
            "phase": "running",
            "cpus": 8,
            "memory_mb": 16384,
            "gpus": 0,
            "elapsed_secs": 95,
            "time_limit_minutes": 60,
            "node_list": "aspen3"
        },
        "stdout_tail": "\u{001b}[32mRunning cargo test...\u{001b}[0m\n42 passed",
        "stderr_tail": "warning: none"
    });
    let detail: crate::core::SlurmJobDetailView =
        crate::core::parse_slurm_job_detail_json(&detail_json)
            .ok_or_else(|| "expected valid SlurmJobDetailView".to_owned())?;
    assert!(crate::core::parse_slurm_job_detail_json(&serde_json::json!({"bad": true})).is_none());

    let both = crate::core::format_slurm_job_log_text(&detail, crate::core::SlurmLogStream::Both);
    assert!(!both.contains('\x1b'), "ANSI leaked into Slurm log: {both}");
    assert!(both.contains("Running cargo test..."));
    assert!(both.contains("warning: none"));
    assert_eq!(
        crate::core::format_slurm_job_log_text(&detail, crate::core::SlurmLogStream::Stdout),
        "Running cargo test...\n42 passed"
    );
    assert_eq!(
        crate::core::format_slurm_job_log_text(&detail, crate::core::SlurmLogStream::Stderr),
        "warning: none"
    );
    assert!(crate::core::slurm_job_matches_filter(
        &detail.job,
        crate::core::SlurmJobFilter::Running,
        "aspen3"
    ));
    assert!(!crate::core::slurm_job_matches_filter(
        &detail.job,
        crate::core::SlurmJobFilter::Pending,
        ""
    ));
    Ok(detail)
}
