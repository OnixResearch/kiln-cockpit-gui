//! Zero-GPU fairness strip, pinned confirm bar visibility, and Cairn filter scale tests.

#[test]
fn live_scale_zero_gpu_and_pinned_confirm_bar_invariants() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(32);
    let vp = iced::Size::new(1100.0, 760.0);
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Work)?;
    check_zero_gpu_fairness(&mut app, vp, &tags, &mut violations);
    check_pinned_confirm_visibility(&mut app, vp, &tags, &mut violations)?;
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::All),
    );
    super::push_violations(
        &mut violations,
        super::super::engine::verify::inspect_app_view(&app, vp, &tags, "live-scale-cairn-all"),
    );
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Archived),
    );
    super::push_violations(
        &mut violations,
        super::super::engine::verify::inspect_app_view(
            &app,
            vp,
            &tags,
            "live-scale-cairn-archived",
        ),
    );
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn check_zero_gpu_fairness(
    app: &mut crate::shell::CockpitApp,
    vp: iced::Size,
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    if let Some(fair) = app.snapshot.fairness.as_mut() {
        fair.total_gpu_slots = 0;
        fair.active_gpu_slots = 0;
        for t in &mut fair.tenants {
            t.active_gpu_slots = 0;
        }
    }
    super::push_violations(
        violations,
        super::super::engine::verify::inspect_app_view(app, vp, tags, "live-scale-zero-gpu-work"),
    );
    let texts = render_drawn_texts(app, vp);
    if texts.iter().any(|t| t.content.contains("GPU 0/")) {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            "live-scale-zero-gpu-work".to_owned(),
            "fairness tenant pill still renders 'GPU 0/' when cluster has 0 GPU slots".to_owned(),
        );
    }
}

fn check_pinned_confirm_visibility(
    app: &mut crate::shell::CockpitApp,
    vp: iced::Size,
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    app.tab = crate::core::CockpitTab::Cairn;
    let peer_auth = super::peer_admin_auth();
    app.pending = Some(crate::core::PendingMutation::CairnPromote {
        witness: crate::core::prove_cairn_promote(
            &peer_auth,
            &crate::core::CairnPromoteInput {
                repository: "onixresearch/kiln",
                change_id: "add-kiln-deterministic-fuzzer-pipeline-000",
                project_has_checkout: true,
                is_dispatchable: true,
                archived: false,
                validation_passed: true,
                task_done: 1,
                task_total: 4,
                priority: 75,
                budget_attempts: 3,
            },
        )
        .map_err(|b| b.reason())?,
        interactive: true,
        permitted_paths: Vec::new(),
    });
    super::push_violations(
        violations,
        super::super::engine::verify::inspect_app_view(
            app,
            vp,
            tags,
            "live-scale-pinned-confirm-cairn",
        ),
    );
    let confirm_texts = render_drawn_texts(app, vp);
    let is_confirm_visible = confirm_texts.iter().any(|t| {
        t.content.contains("CONFIRM")
            && t.bounds.y >= 0.0
            && t.bounds.y + t.bounds.height <= vp.height
    });
    if !is_confirm_visible {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            "live-scale-pinned-confirm-cairn".to_owned(),
            "CONFIRM action banner is not visible inside viewport height".to_owned(),
        );
    }
    Ok(())
}

fn render_drawn_texts(
    app: &crate::shell::CockpitApp,
    vp: iced::Size,
) -> Vec<super::super::engine::model::DrawnTextSample> {
    let mut renderer = super::super::engine::ink::new_test_renderer();
    let theme = app.theme();
    let element = app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, vp);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    let style = iced::advanced::renderer::Style {
        text_color: iced::Color::BLACK,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &style,
        layout,
        iced::mouse::Cursor::Unavailable,
        &iced::Rectangle::with_size(vp),
    );
    super::super::engine::ink::extract_drawn_texts(&mut renderer)
}
