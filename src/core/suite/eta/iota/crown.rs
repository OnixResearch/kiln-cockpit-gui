//! Unit tests for CLI launch module resolution, config JSON serde, and config path lookup.

#[test]
fn cli_arg_parsing_and_launch_module_resolution() {
    let args = crate::core::parse_cli_args([
        "--url",
        "https://kiln.blr.dev/",
        "--modules",
        "machines,work,cairn",
        "--enable-module",
        "egglog",
        "--disable-module=cairn",
    ])
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(args.url_override.as_deref(), Some("https://kiln.blr.dev"));
    let (mods, tab) =
        crate::core::resolve_launch_modules(None, None, &args).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        mods.enabled_tabs(),
        &[
            crate::core::CockpitTab::Machines,
            crate::core::CockpitTab::Work,
            crate::core::CockpitTab::Egglog,
        ]
    );
    assert_eq!(tab, crate::core::CockpitTab::Machines);

    let egg_args =
        crate::core::parse_cli_args(["--view", "egglog"]).unwrap_or_else(|_| unreachable!());
    let (egg_mods, egg_tab) = crate::core::resolve_launch_modules(None, None, &egg_args)
        .unwrap_or_else(|_| unreachable!());
    assert!(egg_mods.is_enabled(crate::core::CockpitTab::Egglog));
    assert_eq!(egg_tab, crate::core::CockpitTab::Egglog);

    let persisted =
        crate::core::CockpitModuleConfig::from_csv("machines").unwrap_or_else(|_| unreachable!());
    let empty_cli = crate::core::LaunchArgs::default();
    let (env_mods, env_tab) = crate::core::resolve_launch_modules(
        Some(persisted.clone()),
        Some("work,panes"),
        &empty_cli,
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        env_mods.enabled_tabs(),
        &[
            crate::core::CockpitTab::Work,
            crate::core::CockpitTab::Panes,
        ]
    );
    assert_eq!(env_tab, crate::core::CockpitTab::Work);

    let (persisted_mods, persisted_tab) =
        crate::core::resolve_launch_modules(Some(persisted), None, &empty_cli)
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        persisted_mods.enabled_tabs(),
        &[crate::core::CockpitTab::Machines]
    );
    assert_eq!(persisted_tab, crate::core::CockpitTab::Machines);
}

#[test]
fn rejects_invalid_cli_arg_combinations() {
    assert!(crate::core::parse_cli_args(["--modules", ""]).is_err());
    assert!(crate::core::parse_cli_args(["--modules", "unknown"]).is_err());
    assert!(crate::core::parse_cli_args(["--enable-module"]).is_err());
    assert!(crate::core::parse_cli_args(["--disable-module", "nope"]).is_err());
    assert!(crate::core::parse_cli_args(["--view", "nope"]).is_err());
    assert!(crate::core::parse_cli_args(["--url", ""]).is_err());
    assert!(crate::core::parse_cli_args(["--unknown-flag"]).is_err());
}

#[test]
fn module_config_json_serde_round_trip_and_config_path() {
    let mut cfg = crate::core::CockpitModuleConfig::default();
    cfg.enable(crate::core::CockpitTab::Egglog);
    assert!(cfg.disable(crate::core::CockpitTab::Claims));

    let json = cfg.to_json_pretty().unwrap_or_else(|_| unreachable!());
    let decoded =
        crate::core::CockpitModuleConfig::from_json(&json).unwrap_or_else(|_| unreachable!());
    assert_eq!(decoded, cfg);

    let messy = r#"{"enabled":["cairn","machines","cairn"]}"#;
    let normalized =
        crate::core::CockpitModuleConfig::from_json(messy).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        normalized.enabled_tabs(),
        &[
            crate::core::CockpitTab::Machines,
            crate::core::CockpitTab::Cairn,
        ]
    );

    assert!(crate::core::CockpitModuleConfig::from_json(r#"{"enabled":[]}"#).is_err());
    assert!(crate::core::CockpitModuleConfig::from_json(r#"{"enabled":["bogus"]}"#).is_err());
    assert!(crate::core::CockpitModuleConfig::from_json("not json").is_err());

    assert_eq!(
        crate::core::resolve_module_config_path(Some("/tmp/xdg"), Some("/home/alice")),
        Some(std::path::PathBuf::from(
            "/tmp/xdg/kiln-cockpit/modules.json"
        ))
    );
    assert_eq!(
        crate::core::resolve_module_config_path(Some("   "), Some("/home/alice")),
        Some(std::path::PathBuf::from(
            "/home/alice/.config/kiln-cockpit/modules.json"
        ))
    );
    assert_eq!(crate::core::resolve_module_config_path(None, None), None);
}
