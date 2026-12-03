//! Multi-seed randomized Bombadil explorer over 1,100 state-machine steps.

const EXPLORER_SEEDS: [u64; 5] = [
    0xCAFE_BABE_0001,
    0xD1CE_F00D_0002,
    0xB0BB_AD11_0003,
    0x5EED_F00D_0004,
    0xFACE_B00C_0005,
];
const STEPS_PER_SEED: usize = 220;

#[test]
fn bombadil_randomized_explorer_multi_seed_1100_steps() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(64);
    let mut total_steps = 0usize;
    for seed in EXPLORER_SEEDS {
        total_steps += run_seed_episode(seed, &tags, &mut violations)?;
    }
    assert!(total_steps >= 1_000);
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn run_seed_episode(
    seed: u64,
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<usize, String> {
    let mut rng = super::super::engine::geom::XorShift64::new(seed);
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    let mut viewport = iced::Size::new(1280.0, 800.0);
    let mut steps = 0usize;
    for step in 0..STEPS_PER_SEED {
        steps += 1;
        let action = rng.pick(28);
        super::moves::apply_explorer_action(
            &mut app,
            &mut viewport,
            &mut rng,
            (seed, step, action),
            (tags, violations),
        )?;
        let ctx = format!(
            "seed={seed:#x} step={step} action={action} tab={} {}x{}",
            app.tab.as_str(),
            viewport.width as u32,
            viewport.height as u32
        );
        super::push_violations(
            violations,
            super::super::engine::verify::inspect_app_view(&app, viewport, tags, &ctx),
        );
    }
    if crate::core::COCKPIT_MODULES.len() != 10 {
        return Err("unexpected COCKPIT_MODULES count".to_owned());
    }
    Ok(steps)
}

pub(super) fn apply_editor_and_egglog_step(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
    action: usize,
) {
    match action {
        20 => {
            let dom = if rng.pick(2) == 0 {
                crate::blueprint::EditorDomain::Lattice
            } else {
                crate::blueprint::EditorDomain::Cairn
            };
            super::super::engine::dispatch(app, crate::shell::Message::EditorSwitchDomain(dom));
            let node_kind = match dom {
                crate::blueprint::EditorDomain::Lattice => {
                    crate::blueprint::EditorNodeKind::Lattice(
                        crate::blueprint::LatticeNodeKind::Test,
                    )
                }
                crate::blueprint::EditorDomain::Cairn => {
                    crate::blueprint::EditorNodeKind::Cairn(crate::blueprint::CairnNodeKind::Task)
                }
            };
            super::super::engine::dispatch(app, crate::shell::Message::EditorAddNode(node_kind));
            super::super::engine::dispatch(app, crate::shell::Message::EditorAutoLayout);
            super::super::engine::dispatch(app, crate::shell::Message::EditorToggleLayoutDirection);
            super::super::engine::dispatch(app, crate::shell::Message::EditorUndo);
            super::super::engine::dispatch(app, crate::shell::Message::EditorRedo);
        }
        21 => {
            super::super::engine::dispatch(app, crate::shell::Message::EditorToggleImportBox);
            super::super::engine::dispatch(
                app,
                crate::shell::Message::EditorImportDraftChanged("{not-valid-json".to_owned()),
            );
            super::super::engine::dispatch(app, crate::shell::Message::EditorApplyImportJson);
        }
        _ => {
            let sample = if rng.pick(2) == 0 {
                crate::core::SAMPLE_EGGLOG_WORKFLOW
            } else {
                crate::core::SAMPLE_EGGLOG_MERGE
            };
            super::super::engine::dispatch(app, crate::shell::Message::LoadEgglogSample(sample));
            super::super::engine::dispatch(app, crate::shell::Message::RunEgglogOffline);
        }
    }
}
