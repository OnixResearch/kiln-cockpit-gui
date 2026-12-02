//! Work, Panes, Visual Editor, and Egglog lower-half screenshot audit helpers.

pub(super) fn capture_work_and_panes_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut work_app = ctx.make_live_app(crate::core::CockpitTab::Work, is_dark);
    work_app.work_show_admit_form = true;
    if work_app.snapshot.approvals.is_empty() {
        work_app.snapshot.approvals = ctx.dense_fallback.approvals.clone();
    }
    let vp_top = iced::Size::new(1100.0, 1000.0);
    ctx.record_view(
        &work_app,
        vp_top,
        &format!("p1-lower work_admit theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &work_app,
        vp_top,
        &ctx.out_dir.join(format!("p1_work_admit_{theme_name}.png")),
    )?;
    let vp_bot = iced::Size::new(1100.0, 1200.0);
    ctx.record_view(
        &work_app,
        vp_bot,
        &format!("p1-lower work_pagination_approvals theme={theme_name}"),
    );
    super::deck::render_app_to_png_scrolled(
        &work_app,
        vp_bot,
        1.0,
        &ctx.out_dir.join(format!("p1_work_lower_{theme_name}.png")),
    )?;

    let mut panes_app = ctx.make_live_app(crate::core::CockpitTab::Panes, is_dark);
    panes_app.hc_show_register_form = true;
    super::super::seed::attach_headless_rio(&mut panes_app)?;
    let vp_panes = iced::Size::new(1100.0, 2100.0);
    ctx.record_view(
        &panes_app,
        vp_panes,
        &format!("p1-lower panes_rio_hc theme={theme_name}"),
    );
    super::deck::render_app_to_png_scrolled(
        &panes_app,
        vp_panes,
        1.0,
        &ctx.out_dir
            .join(format!("p1_panes_lower_rio_hc_{theme_name}.png")),
    )
}

pub(super) fn capture_editor_and_egglog_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut ed_app = ctx.make_live_app(crate::core::CockpitTab::Editor, is_dark);
    super::super::engine::dispatch(
        &mut ed_app,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
    );
    if let Some(repo) = ed_app
        .snapshot
        .projects
        .first()
        .map(|pr| pr.repository.clone())
        .or_else(|| {
            ed_app
                .snapshot
                .cairn_changes
                .first()
                .map(|ch| ch.repository.clone())
        })
    {
        super::super::engine::dispatch(
            &mut ed_app,
            crate::shell::Message::EditorLoadCairnProject(repo),
        );
    }
    super::super::engine::dispatch(
        &mut ed_app,
        crate::shell::Message::EditorSetExportFormat(crate::blueprint::ExportFormat::Markdown),
    );
    ed_app.editor_import_open = true;
    let vp_ed = iced::Size::new(1100.0, 1500.0);
    ctx.record_view(
        &ed_app,
        vp_ed,
        &format!("p1-lower editor_cairn_md theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &ed_app,
        vp_ed,
        &ctx.out_dir
            .join(format!("p1_editor_cairn_md_{theme_name}.png")),
    )?;
    capture_editor_json_and_lattice(ctx, &mut ed_app, vp_ed, theme_name)?;
    capture_egglog_lower(ctx, is_dark, theme_name)
}

fn capture_editor_json_and_lattice(
    ctx: &mut super::snap::LiveAuditCtx,
    ed_app: &mut crate::shell::CockpitApp,
    vp_ed: iced::Size,
    theme_name: &str,
) -> Result<(), String> {
    super::super::engine::dispatch(
        ed_app,
        crate::shell::Message::EditorSetExportFormat(crate::blueprint::ExportFormat::Json),
    );
    super::deck::render_app_to_png_scrolled(
        ed_app,
        vp_ed,
        1.0,
        &ctx.out_dir
            .join(format!("p1_editor_cairn_json_{theme_name}.png")),
    )?;
    super::super::engine::dispatch(
        ed_app,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Lattice),
    );
    super::super::engine::dispatch(
        ed_app,
        crate::shell::Message::EditorSetExportFormat(crate::blueprint::ExportFormat::Nickel),
    );
    ctx.record_view(
        ed_app,
        vp_ed,
        &format!("p1-lower editor_lattice_ncl theme={theme_name}"),
    );
    super::deck::render_app_to_png_scrolled(
        ed_app,
        vp_ed,
        1.0,
        &ctx.out_dir
            .join(format!("p1_editor_lattice_ncl_{theme_name}.png")),
    )
}

fn capture_egglog_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut app = ctx.make_live_app(crate::core::CockpitTab::Egglog, is_dark);
    super::super::engine::dispatch(&mut app, crate::shell::Message::RunEgglogOffline);
    let vp = iced::Size::new(1100.0, 1050.0);
    ctx.record_view(
        &app,
        vp,
        &format!("p1-lower egglog_pass theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &app,
        vp,
        &ctx.out_dir.join(format!("p1_egglog_pass_{theme_name}.png")),
    )?;
    app.egglog_output = Some(
        "FAILED: counterexample found — merge conflict between branch-a and branch-b on rule `gate_eval`\n  expected: Equivalent\n  actual: Divergent(2 nodes)"
            .to_owned(),
    );
    ctx.record_view(
        &app,
        vp,
        &format!("p1-lower egglog_fail theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &app,
        vp,
        &ctx.out_dir.join(format!("p1_egglog_fail_{theme_name}.png")),
    )
}
