//! Domain 2 headless UI + live-contract audit:
//! `03 INBOX`, `04 CLAIMS` (claims, renew/release witnesses, tokens, OIDC),
//! and `06 MERGE QUEUE` (train stage canvas, enqueue drawer, PR detail/eject).

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_inbox_decisions_audit",
    "02_claims_active_board",
    "03_claims_tokens_oidc",
    "04_mq_stage_overview",
    "05_mq_enqueue_drawer",
    "06_mq_pr_detail_eject",
];

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-inbox-claims-mq.ncl"]
fn audit_inbox_claims_mq_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("inbox-claims-mq")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 03 INBOX
    let inbox_app = ctx.make_app(crate::core::CockpitTab::Inbox);
    ctx.capture_step("01_inbox_decisions_audit", &inbox_app, vp, 0.0)?;

    // 2. 04 CLAIMS + witness contract over every live claim
    let mut claims_app = ctx.make_app(crate::core::CockpitTab::Claims);
    let auth = claims_app.caller_auth_context();
    let mut bad_claims = Vec::new();
    let now_ms = claims_app.snapshot.observed_at_ms.max(1);
    for c in &claims_app.snapshot.claims {
        let meta = claims_app.snapshot.claim_meta.get(&c.identity);
        let expires_ms = meta.and_then(|m| m.expires_ms).or(c.expires_ms);
        let is_open = c.state.as_deref().is_none_or(|s| {
            s.trim().eq_ignore_ascii_case("open") || s.trim().eq_ignore_ascii_case("active")
        });
        let holder_host = meta
            .and_then(|m| m.host.as_deref())
            .or_else(|| c.holder.rsplit_once('@').map(|(_, host)| host));
        let renew_ok = kiln_fleet_core::action_witnesses::prove_claim_renew(
            &auth,
            &kiln_fleet_core::action_witnesses::ClaimRenewInput {
                identity: &c.identity,
                fence: c.fence,
                is_open,
                expires_ms,
                now_ms,
                holder_host,
            },
        )
        .is_ok();
        let release_ok = kiln_fleet_core::action_witnesses::prove_claim_release(
            &auth,
            &c.identity,
            c.fence,
            is_open,
            holder_host,
        )
        .is_ok();
        if is_open && (!renew_ok || !release_ok) {
            bad_claims.push(format!(
                "{}(fence={},renew={renew_ok},release={release_ok})",
                crate::core::abbreviate_id(&c.identity, 8),
                c.fence
            ));
        }
    }
    ctx.record_contract(
        "live_claims_witnesses_valid",
        bad_claims.is_empty(),
        format!(
            "checked={} invalid={}",
            claims_app.snapshot.claims.len(),
            bad_claims.join(", ")
        ),
    );
    ctx.capture_step("02_claims_active_board", &claims_app, vp, 0.0)?;

    // 3. 04 CLAIMS tokens + OIDC lower half
    let has_oidc = claims_app.snapshot.workload_identity.is_some();
    ctx.record_contract(
        "live_oidc_discovery_present",
        has_oidc,
        format!(
            "oidc_present={has_oidc} tokens={}",
            claims_app.snapshot.tokens.len()
        ),
    );
    if claims_app.snapshot.tokens.is_empty() {
        claims_app.snapshot.tokens = ctx.dense_fallback.tokens.clone();
    }
    ctx.capture_step("03_claims_tokens_oidc", &claims_app, vp, 1.0)?;

    // 4. 06 MERGE QUEUE live overview
    let mut mq_app = ctx.make_app(crate::core::CockpitTab::MergeQueue);
    let mq_present = mq_app.snapshot.merge_train.is_some();
    ctx.record_contract(
        "live_merge_train_status_present",
        mq_present,
        format!(
            "present={mq_present} queue_len={}",
            mq_app
                .snapshot
                .merge_train
                .as_ref()
                .map_or(0, |mt| mt.queue.len())
        ),
    );
    if mq_app
        .snapshot
        .merge_train
        .as_ref()
        .is_none_or(|mt| mt.queue.is_empty())
    {
        mq_app.snapshot.merge_train = ctx.dense_fallback.merge_train.clone();
    }
    engine::dispatch(&mut mq_app, crate::shell::Message::Noop);
    ctx.capture_step("04_mq_stage_overview", &mq_app, vp, 0.0)?;

    // 5. 06 MERGE QUEUE enqueue drawer open
    mq_app.mq_show_enqueue_form = true;
    ctx.capture_step("05_mq_enqueue_drawer", &mq_app, vp, 0.0)?;

    // 6. 06 MERGE QUEUE PR detail + eject confirm
    mq_app.mq_show_enqueue_form = false;
    mq_app.mq_selected_pr = mq_app
        .snapshot
        .merge_train
        .as_ref()
        .and_then(|mt| mt.queue.first().map(|e| e.pr_number))
        .or(Some(706));
    mq_app.mq_eject_confirm_open = true;
    ctx.capture_step("06_mq_pr_detail_eject", &mq_app, vp, 0.6)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-inbox-claims-mq.ncl"]
fn audit_inbox_claims_mq_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("inbox_vs_claims", 0, 1),
        ("claims_top_vs_tokens", 1, 2),
        ("mq_stage_vs_enqueue", 3, 4),
        ("mq_stage_vs_pr_detail", 3, 5),
    ];
    run_domain_compare("inbox-claims-mq", &STEPS, &transitions)
}

#[test]
fn clipped_canvas_respects_scrollable_viewport_clip_when_scrolled() -> Result<(), String> {
    let dense = super::super::super::seed::dense_cockpit_snapshot()?;
    let (mut app, _) = crate::shell::CockpitApp::new(
        "http://127.0.0.1:8095".to_owned(),
        crate::core::CockpitModuleConfig::default(),
        crate::core::CockpitTab::MergeQueue,
    );
    app.loading = false;
    app.dark_mode = false;
    app.snapshot = dense;
    engine::dispatch(&mut app, crate::shell::Message::Noop);

    let viewport = iced::Size::new(1440.0, 960.0);
    let mut renderer = engine::ink::new_test_renderer();
    let theme = app.theme();
    let element = app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);

    let mut scanner = engine::model::ScrollableScanner::new();
    element
        .as_widget()
        .operate(&mut tree, layout, &renderer, &mut scanner);
    let workspace_scroll_top = scanner
        .scrollables
        .iter()
        .find(|s| s.bounds.x >= 200.0 && s.content_bounds.height > s.bounds.height + 1.0)
        .map(|s| s.bounds.y)
        .ok_or_else(|| "expected workspace vertical scrollable on MergeQueue view".to_owned())?;

    struct SnapOp;
    impl iced::advanced::widget::Operation<()> for SnapOp {
        fn container(
            &mut self,
            _id: Option<&iced::advanced::widget::Id>,
            _bounds: iced::Rectangle,
            operate_on_children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<()>),
        ) {
            operate_on_children(self);
        }
        fn scrollable(
            &mut self,
            state: &mut dyn iced::advanced::widget::operation::Scrollable,
            _id: Option<&iced::advanced::widget::Id>,
            bounds: iced::Rectangle,
            content_bounds: iced::Rectangle,
            _translation: iced::Vector,
        ) {
            if bounds.x >= 200.0 && content_bounds.height > bounds.height + 1.0 {
                state.snap_to(iced::widget::scrollable::RelativeOffset { x: 0.0, y: 0.6 });
            }
        }
        fn finish(&self) -> iced::advanced::widget::operation::Outcome<()> {
            iced::advanced::widget::operation::Outcome::None
        }
    }
    element
        .as_widget()
        .operate(&mut tree, layout, &renderer, &mut SnapOp);

    let vp_rect = iced::Rectangle::with_size(viewport);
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
        &vp_rect,
    );

    // Every canvas layer (`primitives` non-empty) must be clipped strictly at
    // or below the workspace Scrollable's top edge so scrolled canvases can
    // never paint over the sticky masthead header.
    for layer in engine::ink::tiny_skia_layers(&mut renderer) {
        if !layer.primitives.is_empty() {
            assert!(
                layer.bounds.y >= workspace_scroll_top - 1.0,
                "ClippedCanvas layer bled above scrollable top ({workspace_scroll_top}): layer.bounds={:?}",
                layer.bounds
            );
        }
    }
    Ok(())
}
