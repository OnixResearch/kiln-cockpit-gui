//! Action dispatcher for randomized Bombadil UI exploration steps.

const FILTER_SAMPLES: [&str; 5] = [
    "",
    "kiln",
    "aspen3",
    "no-match-zzz-9999",
    "ultra-long-filter-query-for-stress-testing-horizontal-layout-width",
];
const WORK_FILTERS: [crate::core::WorkStatusFilter; 5] = [
    crate::core::WorkStatusFilter::All,
    crate::core::WorkStatusFilter::FleetReady,
    crate::core::WorkStatusFilter::Exhausted,
    crate::core::WorkStatusFilter::Blocked,
    crate::core::WorkStatusFilter::Lattice,
];
const MQ_FILTERS: [crate::core::MergeQueueFilter; 5] = [
    crate::core::MergeQueueFilter::All,
    crate::core::MergeQueueFilter::InFlight,
    crate::core::MergeQueueFilter::Queued,
    crate::core::MergeQueueFilter::Skipped,
    crate::core::MergeQueueFilter::GreenUnder2h,
];
const CAIRN_FILTERS: [crate::core::CairnStageFilter; 7] = [
    crate::core::CairnStageFilter::All,
    crate::core::CairnStageFilter::Proposal,
    crate::core::CairnStageFilter::Design,
    crate::core::CairnStageFilter::Tasks,
    crate::core::CairnStageFilter::Ready,
    crate::core::CairnStageFilter::Completed,
    crate::core::CairnStageFilter::Archived,
];

pub(super) fn apply_explorer_action(
    app: &mut crate::shell::CockpitApp,
    viewport: &mut iced::Size,
    rng: &mut super::super::engine::geom::XorShift64,
    step_meta: (u64, usize, usize),
    audit: (
        &super::super::engine::model::WidgetTags,
        &mut Vec<super::super::engine::model::Violation>,
    ),
) -> Result<(), String> {
    let (seed, step, action) = step_meta;
    let (tags, violations) = audit;
    match action {
        0..=9 => apply_shell_action(app, viewport, rng, (seed, step, action), (tags, violations)),
        10..=16 => apply_work_mq_panes_action(app, rng, action)?,
        17..=22 => apply_cairn_editor_egglog_action(app, rng, action),
        _ => super::deltas::apply_watch_and_mutation_action(
            app,
            rng,
            (seed, step, action),
            violations,
        ),
    }
    Ok(())
}

fn apply_shell_action(
    app: &mut crate::shell::CockpitApp,
    viewport: &mut iced::Size,
    rng: &mut super::super::engine::geom::XorShift64,
    step_meta: (u64, usize, usize),
    audit: (
        &super::super::engine::model::WidgetTags,
        &mut Vec<super::super::engine::model::Violation>,
    ),
) {
    let (seed, step, action) = step_meta;
    let (tags, violations) = audit;
    match action {
        0 => {
            let &(w, h) = super::super::engine::VIEWPORTS
                .get(rng.pick(super::super::engine::VIEWPORTS.len()))
                .unwrap_or(&(1280.0, 800.0));
            *viewport = iced::Size::new(w, h);
        }
        1 => {
            let &t = super::ALL_TABS
                .get(rng.pick(super::ALL_TABS.len()))
                .unwrap_or(&crate::core::CockpitTab::Machines);
            if !app.modules.is_enabled(t) {
                super::super::engine::dispatch(app, crate::shell::Message::ToggleModule(t));
            }
            super::super::engine::dispatch(app, crate::shell::Message::SelectTab(t));
        }
        2 => super::super::engine::dispatch(app, crate::shell::Message::ToggleTheme),
        3 => super::super::engine::dispatch(app, crate::shell::Message::ToggleModulesDrawer),
        4 => toggle_module_and_check(app, rng, seed, step, violations),
        5 => {
            super::super::engine::dispatch(app, crate::shell::Message::ResetModulesDefault);
            super::super::engine::dispatch(
                app,
                crate::shell::Message::ToggleModule(crate::core::CockpitTab::Egglog),
            );
        }
        6 => {
            let &f = FILTER_SAMPLES
                .get(rng.pick(FILTER_SAMPLES.len()))
                .unwrap_or(&"");
            super::super::engine::dispatch(app, crate::shell::Message::FilterChanged(f.to_owned()));
        }
        7 => super::deltas::apply_escape_modal_step(app, *viewport, (seed, step), tags, violations),
        8 => super::super::engine::dispatch(
            app,
            crate::shell::Message::KeyPressed(
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                iced::keyboard::Modifiers::empty(),
            ),
        ),
        _ => super::super::engine::dispatch(
            app,
            crate::shell::Message::KeyPressed(
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
                iced::keyboard::Modifiers::CTRL,
            ),
        ),
    }
}

fn toggle_module_and_check(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
    seed: u64,
    step: usize,
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    let &t = super::ALL_TABS
        .get(rng.pick(super::ALL_TABS.len()))
        .unwrap_or(&crate::core::CockpitTab::Egglog);
    super::super::engine::dispatch(app, crate::shell::Message::ToggleModule(t));
    if app.modules.enabled_tabs().is_empty() {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            format!("seed={seed:#x} step={step}"),
            "module config became empty after ToggleModule".to_owned(),
        );
    }
    if !app.modules.is_enabled(app.tab) {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            format!("seed={seed:#x} step={step}"),
            format!("active tab {:?} is disabled", app.tab),
        );
    }
}

fn apply_work_mq_panes_action(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
    action: usize,
) -> Result<(), String> {
    match action {
        10 => {
            let &wf = WORK_FILTERS
                .get(rng.pick(WORK_FILTERS.len()))
                .unwrap_or(&crate::core::WorkStatusFilter::All);
            super::super::engine::dispatch(app, crate::shell::Message::SetWorkStatusFilter(wf));
            super::super::engine::dispatch(app, crate::shell::Message::CycleWorkSortMode);
            super::super::engine::dispatch(app, crate::shell::Message::ToggleWorkMineOnly);
        }
        11 => {
            super::super::engine::dispatch(app, crate::shell::Message::ToggleWorkAdmitForm);
            super::super::engine::dispatch(
                app,
                crate::shell::Message::WorkAdmitPriorityChanged("999999".to_owned()),
            );
            super::super::engine::dispatch(app, crate::shell::Message::SubmitWorkAdmit);
        }
        12 => {
            if let Some(w) = app
                .snapshot
                .work
                .get(rng.pick(app.snapshot.work.len().min(10)))
            {
                let key = crate::core::work_meta_key(&w.repository, &w.title);
                super::super::engine::dispatch(app, crate::shell::Message::ToggleInspectWork(key));
            }
        }
        13 => {
            let &mf = MQ_FILTERS
                .get(rng.pick(MQ_FILTERS.len()))
                .unwrap_or(&crate::core::MergeQueueFilter::All);
            super::super::engine::dispatch(app, crate::shell::Message::SetMergeQueueFilter(mf));
            super::super::engine::dispatch(
                app,
                crate::shell::Message::SelectMergeQueuePr(Some(706)),
            );
        }
        14 => {
            super::super::engine::dispatch(app, crate::shell::Message::ToggleMergeQueueEnqueueForm);
            super::super::engine::dispatch(
                app,
                crate::shell::Message::MergeQueueEnqueuePrChanged("not-a-number".to_owned()),
            );
            super::super::engine::dispatch(app, crate::shell::Message::SubmitMergeQueueEnqueue);
        }
        15 => toggle_mq_eject_confirm(app),
        _ => toggle_hc_and_rio(app)?,
    }
    Ok(())
}

fn toggle_mq_eject_confirm(app: &mut crate::shell::CockpitApp) {
    if app.mq_eject_confirm_open {
        super::super::engine::dispatch(app, crate::shell::Message::CloseMergeQueueEjectConfirm);
    } else {
        super::super::engine::dispatch(app, crate::shell::Message::OpenMergeQueueEjectConfirm(701));
    }
}

fn toggle_hc_and_rio(app: &mut crate::shell::CockpitApp) -> Result<(), String> {
    super::super::engine::dispatch(app, crate::shell::Message::ToggleHcRegisterForm);
    if app.rio_session.is_none() {
        super::super::seed::attach_headless_rio(app)?;
    } else {
        super::super::engine::dispatch(app, crate::shell::Message::DetachRio);
    }
    Ok(())
}

fn apply_cairn_editor_egglog_action(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
    action: usize,
) {
    match action {
        17 => {
            let &cf = CAIRN_FILTERS
                .get(rng.pick(CAIRN_FILTERS.len()))
                .unwrap_or(&crate::core::CairnStageFilter::All);
            super::super::engine::dispatch(app, crate::shell::Message::SetCairnStageFilter(cf));
            super::super::engine::dispatch(app, crate::shell::Message::ToggleProjectEnrollForm);
            super::super::engine::dispatch(app, crate::shell::Message::ToggleCairnCreateForm);
        }
        18 => {
            super::super::engine::dispatch(app, crate::shell::Message::ToggleSlurmCairnDagPanel);
            if app.cairn_inspected.is_none() {
                super::super::seed::attach_cairn_inspector(app);
            } else {
                super::super::engine::dispatch(app, crate::shell::Message::CloseCairnInspector);
            }
        }
        19 => {
            let tab_choice = match rng.pick(3) {
                0 => crate::core::CairnArtifactTab::Proposal,
                1 => crate::core::CairnArtifactTab::Design,
                _ => crate::core::CairnArtifactTab::Tasks,
            };
            super::super::engine::dispatch(
                app,
                crate::shell::Message::SelectCairnArtifactTab(tab_choice),
            );
        }
        _ => super::chaos::apply_editor_and_egglog_step(app, rng, action),
    }
}
