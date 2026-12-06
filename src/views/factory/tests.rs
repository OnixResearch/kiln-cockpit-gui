//! Unit tests for Command Deck pure helpers (live pane count, host quick-filter,
//! threshold telemetry colors, and active-agent / swarm-feed focus routing).

use super::fleet::{resolve_agent_focus, resolve_swarm_news_action};
use super::hosts::telemetry_threshold_color;
use super::hotbar::{live_active_pane_count, working_herdr_pane_count};
use super::topbar::next_host_filter_query;

fn sample_pane(machine: &str, pane_id: &str) -> crate::core::PaneRow {
    crate::core::PaneRow {
        machine: machine.to_owned(),
        pane_id: pane_id.to_owned(),
        command: "omp".to_owned(),
        title: pane_id.to_owned(),
        ..crate::core::PaneRow::default()
    }
}

fn sample_meta(machine: &str, pane_id: &str, status: &str) -> crate::core::HerdrPaneMeta {
    crate::core::HerdrPaneMeta {
        machine: machine.to_owned(),
        pane_id: pane_id.to_owned(),
        agent_status: Some(status.to_owned()),
        seen: true,
        ..crate::core::HerdrPaneMeta::default()
    }
}

fn sample_machine(name: &str) -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: name.to_owned(),
        health: "available".to_owned(),
        ..crate::core::MachineRow::default()
    }
}

#[test]
fn command_deck_live_active_pane_count_uses_working_herdr_panes() {
    let panes = vec![
        sample_pane("britton-desktop", "p1"),
        sample_pane("britton-desktop", "p2"),
        sample_pane("aspen3", "p3"),
        sample_pane("aspen3", "p4"),
        sample_pane("aspen1", "p5"),
    ];
    let mut meta = std::collections::BTreeMap::new();
    for (host, id, st) in [
        ("britton-desktop", "p1", "working"),
        ("britton-desktop", "p2", "running"),
        ("aspen3", "p3", "working"),
        ("aspen3", "p4", "idle"),
        ("aspen1", "p5", "done"),
    ] {
        let _ = meta.insert(
            crate::core::pane_meta_key(host, id),
            sample_meta(host, id, st),
        );
    }

    assert_eq!(working_herdr_pane_count(&panes, &meta), 3);
    assert_eq!(live_active_pane_count(0, &panes, &meta), 3);
    assert_eq!(live_active_pane_count(2, &panes, &meta), 3);
    assert_eq!(live_active_pane_count(5, &panes, &meta), 5);
}

#[test]
fn host_filter_chip_toggles_and_switches_cleanly() {
    assert_eq!(next_host_filter_query("", "britton-desktop"), "britton-desktop");
    assert_eq!(next_host_filter_query("britton-desktop", "britton-desktop"), "");
    assert_eq!(next_host_filter_query("BRITTON-DESKTOP", "britton-desktop"), "");
    assert_eq!(next_host_filter_query("britton-desktop", "aspen3"), "aspen3");
}

#[test]
fn telemetry_thresholds_match_65_and_85_boundaries_in_dark_and_light() {
    for p in [
        crate::theme::KilnPalette::dark(),
        crate::theme::KilnPalette::light(),
    ] {
        assert_eq!(telemetry_threshold_color(p, None), p.muted_foreground);
        assert_eq!(telemetry_threshold_color(p, Some(0)), p.success);
        assert_eq!(telemetry_threshold_color(p, Some(64)), p.success);
        assert_eq!(telemetry_threshold_color(p, Some(65)), p.warning);
        assert_eq!(telemetry_threshold_color(p, Some(85)), p.warning);
        assert_eq!(telemetry_threshold_color(p, Some(86)), p.danger);
        assert_eq!(telemetry_threshold_color(p, Some(100)), p.danger);
    }
}

#[test]
fn active_agent_focus_resolves_claim_identity_fence_or_host() {
    let mut snapshot = crate::core::CockpitSnapshot::default();
    snapshot.machines.push(sample_machine("aspen3"));
    snapshot.claims.push(crate::core::ClaimRow {
        identity: "claim-abc".to_owned(),
        fence: 4248,
        scope: "onixresearch/kiln-cockpit-gui src".to_owned(),
        ..crate::core::ClaimRow::default()
    });

    let by_id = crate::core::ActiveAgentSummary {
        claim_id: "claim-abc".to_owned(),
        host: "britton-desktop".to_owned(),
        fence: 9999,
        ..crate::core::ActiveAgentSummary::default()
    };
    assert_eq!(
        resolve_agent_focus(&by_id, &snapshot),
        crate::core::factory::DeckFocus::Claim("claim-abc".to_owned())
    );

    let by_fence = crate::core::ActiveAgentSummary {
        claim_id: String::new(),
        host: "britton-desktop".to_owned(),
        fence: 4248,
        ..crate::core::ActiveAgentSummary::default()
    };
    assert_eq!(
        resolve_agent_focus(&by_fence, &snapshot),
        crate::core::factory::DeckFocus::Claim("claim-abc".to_owned())
    );

    let host_only = crate::core::ActiveAgentSummary {
        claim_id: String::new(),
        host: "ASPEN3".to_owned(),
        fence: 0,
        ..crate::core::ActiveAgentSummary::default()
    };
    assert_eq!(
        resolve_agent_focus(&host_only, &snapshot),
        crate::core::factory::DeckFocus::Machine("aspen3".to_owned())
    );
}

#[test]
fn swarm_news_click_routes_to_host_claims_or_machines() {
    let machines = vec![sample_machine("britton-desktop"), sample_machine("aspen3")];

    let host_news = crate::core::SwarmNewsSummary {
        group: "bots.announce".to_owned(),
        author: "omp on aspen3, session abc".to_owned(),
        subject: "Finished audit".to_owned(),
        ..crate::core::SwarmNewsSummary::default()
    };
    assert!(matches!(
        resolve_swarm_news_action(&host_news, &machines),
        crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(
            crate::core::factory::DeckFocus::Machine(ref h)
        )) if h == "aspen3"
    ));

    let claim_news = crate::core::SwarmNewsSummary {
        group: "bots.claims".to_owned(),
        author: "swarm".to_owned(),
        subject: "CLAIM foo/bar".to_owned(),
        ..crate::core::SwarmNewsSummary::default()
    };
    assert!(matches!(
        resolve_swarm_news_action(&claim_news, &machines),
        crate::shell::Message::SelectTab(crate::core::CockpitTab::Claims)
    ));

    let general_news = crate::core::SwarmNewsSummary {
        group: "bots.announce".to_owned(),
        author: "coordinator".to_owned(),
        subject: "Starting Pass 11".to_owned(),
        ..crate::core::SwarmNewsSummary::default()
    };
    assert!(matches!(
        resolve_swarm_news_action(&general_news, &machines),
        crate::shell::Message::SelectTab(crate::core::CockpitTab::Machines)
    ));
}
