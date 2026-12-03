//! Unit tests for `CockpitModuleConfig` defaults, CSV parsing, hotkeys, and disable guards.

#[test]
fn default_module_config_omits_egglog_and_respects_specs() {
    let cfg = crate::core::CockpitModuleConfig::default();
    assert_eq!(cfg.enabled_tabs().len(), 9);
    assert_eq!(
        cfg.enabled_tabs(),
        &[
            crate::core::CockpitTab::Factory,
            crate::core::CockpitTab::Machines,
            crate::core::CockpitTab::Inbox,
            crate::core::CockpitTab::Claims,
            crate::core::CockpitTab::Work,
            crate::core::CockpitTab::MergeQueue,
            crate::core::CockpitTab::Panes,
            crate::core::CockpitTab::Cairn,
            crate::core::CockpitTab::Editor,
        ]
    );
    assert!(!cfg.is_enabled(crate::core::CockpitTab::Egglog));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Factory));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Machines));
    assert!(cfg.is_enabled(crate::core::CockpitTab::MergeQueue));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Panes));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Work));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Claims));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Cairn));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Editor));

    assert_eq!(crate::core::COCKPIT_MODULES.len(), 10);
    assert!(crate::core::module_spec(crate::core::CockpitTab::Factory).default_enabled);
    assert!(crate::core::module_spec(crate::core::CockpitTab::Inbox).default_enabled);
    assert_eq!(
        crate::core::CockpitTab::parse("inbox").ok(),
        Some(crate::core::CockpitTab::Inbox)
    );
    assert!(crate::core::module_spec(crate::core::CockpitTab::MergeQueue).default_enabled);
    assert!(crate::core::module_spec(crate::core::CockpitTab::Editor).default_enabled);
    assert!(!crate::core::module_spec(crate::core::CockpitTab::Egglog).default_enabled);
    for spec in crate::core::COCKPIT_MODULES {
        assert_eq!(crate::core::module_spec(spec.tab), &spec);
        assert_eq!(crate::core::tab_label(spec.tab), spec.label);
        assert_eq!(spec.id, spec.tab.as_str());
        assert_eq!(cfg.is_enabled(spec.tab), spec.default_enabled);
    }
    assert_eq!(
        crate::core::CockpitTab::parse("merge_queue").ok(),
        Some(crate::core::CockpitTab::MergeQueue)
    );
    assert_eq!(
        crate::core::CockpitTab::parse("merge").ok(),
        Some(crate::core::CockpitTab::MergeQueue)
    );
    assert_eq!(
        crate::core::CockpitTab::Work.next(),
        crate::core::CockpitTab::MergeQueue
    );
    assert_eq!(
        crate::core::CockpitTab::MergeQueue.next(),
        crate::core::CockpitTab::Panes
    );
}

#[test]
fn module_config_from_csv_canonicalizes_deduplicates_and_rejects_invalid() {
    let subset =
        crate::core::CockpitModuleConfig::from_csv("cairn, machines, panes, machines, WORK")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        subset.enabled_tabs(),
        &[
            crate::core::CockpitTab::Machines,
            crate::core::CockpitTab::Work,
            crate::core::CockpitTab::Panes,
            crate::core::CockpitTab::Cairn,
        ]
    );
    assert!(!subset.is_enabled(crate::core::CockpitTab::Claims));
    assert!(!subset.is_enabled(crate::core::CockpitTab::Egglog));

    let with_egglog = crate::core::CockpitModuleConfig::from_csv("egglog,machines")
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        with_egglog.enabled_tabs(),
        &[
            crate::core::CockpitTab::Machines,
            crate::core::CockpitTab::Egglog,
        ]
    );

    assert!(crate::core::CockpitModuleConfig::from_csv("").is_err());
    assert!(crate::core::CockpitModuleConfig::from_csv("   ").is_err());
    assert!(crate::core::CockpitModuleConfig::from_csv("machines,").is_err());
    assert!(crate::core::CockpitModuleConfig::from_csv(",machines").is_err());
    assert!(crate::core::CockpitModuleConfig::from_csv("machines,bogus").is_err());
}

#[test]
fn module_config_next_enabled_and_hotkeys() {
    let mut cfg = crate::core::CockpitModuleConfig::default();

    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Cairn),
        crate::core::CockpitTab::Editor
    );
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Editor),
        crate::core::CockpitTab::Factory
    );
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Factory),
        crate::core::CockpitTab::Machines
    );
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Machines),
        crate::core::CockpitTab::Inbox
    );
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Egglog),
        crate::core::CockpitTab::Factory
    );

    assert_eq!(cfg.tab_for_hotkey(0), None);
    assert_eq!(
        cfg.tab_for_hotkey(1),
        Some(crate::core::CockpitTab::Factory)
    );
    assert_eq!(
        cfg.tab_for_hotkey(2),
        Some(crate::core::CockpitTab::Machines)
    );
    assert_eq!(cfg.tab_for_hotkey(3), Some(crate::core::CockpitTab::Inbox));
    assert_eq!(cfg.tab_for_hotkey(4), Some(crate::core::CockpitTab::Claims));
    assert_eq!(cfg.tab_for_hotkey(5), Some(crate::core::CockpitTab::Work));
    assert_eq!(
        cfg.tab_for_hotkey(6),
        Some(crate::core::CockpitTab::MergeQueue)
    );
    assert_eq!(cfg.tab_for_hotkey(7), Some(crate::core::CockpitTab::Panes));
    assert_eq!(cfg.tab_for_hotkey(8), Some(crate::core::CockpitTab::Cairn));
    assert_eq!(cfg.tab_for_hotkey(9), Some(crate::core::CockpitTab::Editor));
    assert_eq!(cfg.tab_for_hotkey(10), None);

    assert!(cfg.toggle(crate::core::CockpitTab::Egglog));
    assert!(cfg.is_enabled(crate::core::CockpitTab::Egglog));
    assert_eq!(cfg.tab_for_hotkey(10), Some(crate::core::CockpitTab::Egglog));
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Editor),
        crate::core::CockpitTab::Egglog
    );
    assert_eq!(
        cfg.next_enabled(crate::core::CockpitTab::Egglog),
        crate::core::CockpitTab::Factory
    );
}

#[test]
fn module_config_disable_guard_and_single_module() {
    let mut cfg = crate::core::CockpitModuleConfig::default();
    assert!(cfg.toggle(crate::core::CockpitTab::Egglog));
    assert!(cfg.disable(crate::core::CockpitTab::Egglog));
    assert!(!cfg.disable(crate::core::CockpitTab::Egglog));
    assert_eq!(
        cfg.ensure_active_tab(crate::core::CockpitTab::Egglog),
        crate::core::CockpitTab::Factory
    );

    let mut single =
        crate::core::CockpitModuleConfig::from_csv("panes,work").unwrap_or_else(|_| unreachable!());
    assert_eq!(
        single.tab_for_hotkey(1),
        Some(crate::core::CockpitTab::Work)
    );
    assert_eq!(
        single.tab_for_hotkey(2),
        Some(crate::core::CockpitTab::Panes)
    );
    assert_eq!(single.tab_for_hotkey(3), None);
    assert!(single.disable(crate::core::CockpitTab::Work));
    assert_eq!(single.enabled_tabs(), &[crate::core::CockpitTab::Panes]);
    assert_eq!(
        single.ensure_active_tab(crate::core::CockpitTab::Work),
        crate::core::CockpitTab::Panes
    );
    assert_eq!(
        single.next_enabled(crate::core::CockpitTab::Panes),
        crate::core::CockpitTab::Panes
    );
    assert!(!single.disable(crate::core::CockpitTab::Panes));
    assert!(!single.toggle(crate::core::CockpitTab::Panes));
    assert_eq!(single.enabled_tabs(), &[crate::core::CockpitTab::Panes]);
}
