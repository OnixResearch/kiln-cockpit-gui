//! Pure CLI launch argument parser, module resolution, and sample Egglog payloads.

const MAX_CLI_ARGS: usize = 256;

/// Parsed command-line launch arguments for `kiln-cockpit-gui`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LaunchArgs {
    pub url_override: Option<String>,
    pub once: bool,
    pub show_help: bool,
    pub initial_view: Option<super::roster::CockpitTab>,
    pub modules_override: Option<super::ledger::CockpitModuleConfig>,
    pub enable_modules: Vec<super::roster::CockpitTab>,
    pub disable_modules: Vec<super::roster::CockpitTab>,
}

fn parse_non_empty_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("--url requires a non-empty URL".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn apply_inline_flag(arg: &str, out: &mut LaunchArgs) -> Result<bool, String> {
    if let Some(val) = arg.strip_prefix("--url=") {
        out.url_override = Some(parse_non_empty_url(val)?);
        return Ok(true);
    }
    if let Some(val) = arg.strip_prefix("--view=") {
        out.initial_view = Some(super::roster::CockpitTab::parse(val)?);
        return Ok(true);
    }
    if let Some(val) = arg.strip_prefix("--modules=") {
        out.modules_override = Some(super::ledger::CockpitModuleConfig::from_csv(val)?);
        return Ok(true);
    }
    if let Some(val) = arg.strip_prefix("--enable-module=") {
        if out.enable_modules.len() < MAX_CLI_ARGS {
            out.enable_modules
                .push(super::roster::CockpitTab::parse(val)?);
        }
        return Ok(true);
    }
    if let Some(val) = arg.strip_prefix("--disable-module=") {
        if out.disable_modules.len() < MAX_CLI_ARGS {
            out.disable_modules
                .push(super::roster::CockpitTab::parse(val)?);
        }
        return Ok(true);
    }
    Ok(false)
}

fn apply_split_flag<I: Iterator<Item = String>>(
    arg: &str,
    iter: &mut I,
    out: &mut LaunchArgs,
) -> Result<(), String> {
    match arg {
        "--once" => out.once = true,
        "--help" | "-h" => out.show_help = true,
        "--url" => {
            let raw = iter
                .next()
                .ok_or_else(|| "--url requires a URL argument".to_owned())?;
            out.url_override = Some(parse_non_empty_url(&raw)?);
        }
        "--view" => {
            let raw = iter
                .next()
                .ok_or_else(|| "--view requires a module name".to_owned())?;
            out.initial_view = Some(super::roster::CockpitTab::parse(&raw)?);
        }
        "--modules" => {
            let raw = iter
                .next()
                .ok_or_else(|| "--modules requires a comma-separated module list".to_owned())?;
            out.modules_override = Some(super::ledger::CockpitModuleConfig::from_csv(&raw)?);
        }
        "--enable-module" => {
            let raw = iter
                .next()
                .ok_or_else(|| "--enable-module requires a module name".to_owned())?;
            if out.enable_modules.len() < MAX_CLI_ARGS {
                out.enable_modules
                    .push(super::roster::CockpitTab::parse(&raw)?);
            }
        }
        "--disable-module" => {
            let raw = iter
                .next()
                .ok_or_else(|| "--disable-module requires a module name".to_owned())?;
            if out.disable_modules.len() < MAX_CLI_ARGS {
                out.disable_modules
                    .push(super::roster::CockpitTab::parse(&raw)?);
            }
        }
        other => {
            return Err(format!("unknown argument '{other}' (run with --help)"));
        }
    }
    Ok(())
}

/// Pure CLI argument parser for `kiln-cockpit-gui`.
pub fn parse_cli_args<I, S>(args: I) -> Result<LaunchArgs, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = LaunchArgs {
        url_override: None,
        once: false,
        show_help: false,
        initial_view: None,
        modules_override: None,
        enable_modules: Vec::new(),
        disable_modules: Vec::new(),
    };
    let mut iter = args.into_iter().map(|s| s.as_ref().to_owned());
    for _ in 0..MAX_CLI_ARGS {
        let Some(arg) = iter.next() else {
            break;
        };
        if apply_inline_flag(&arg, &mut out)? {
            continue;
        }
        apply_split_flag(&arg, &mut iter, &mut out)?;
    }
    Ok(out)
}

/// Resolve the startup [`super::ledger::CockpitModuleConfig`] and initial active
/// [`super::roster::CockpitTab`] from persisted user config, `KILN_COCKPIT_MODULES`, and CLI flags.
///
/// Explicit `--view <tab>` automatically enables `<tab>` (so `--view egglog`
/// works seamlessly even though Egglog is disabled by default).
pub fn resolve_launch_modules(
    persisted: Option<super::ledger::CockpitModuleConfig>,
    env_modules: Option<&str>,
    cli: &LaunchArgs,
) -> Result<
    (
        super::ledger::CockpitModuleConfig,
        super::roster::CockpitTab,
    ),
    String,
> {
    let mut modules = persisted.unwrap_or_default();
    if let Some(raw_env) = env_modules
        && !raw_env.trim().is_empty()
    {
        modules = super::ledger::CockpitModuleConfig::from_csv(raw_env)?;
    }
    if let Some(ref override_cfg) = cli.modules_override {
        modules = override_cfg.clone();
    }
    modules.apply_overrides(&cli.enable_modules, &cli.disable_modules);

    let initial_tab = if let Some(view) = cli.initial_view {
        modules.enable(view);
        modules.ensure_active_tab(view)
    } else {
        modules.ensure_active_tab(super::roster::CockpitTab::Machines)
    };
    Ok((modules, initial_tab))
}

/// Compute the persistent `modules.json` path from `XDG_CONFIG_HOME` or `HOME`.
#[must_use]
pub fn resolve_module_config_path(
    xdg_config_home: Option<&str>,
    home: Option<&str>,
) -> Option<std::path::PathBuf> {
    if let Some(xdg) = xdg_config_home.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(
            std::path::PathBuf::from(xdg)
                .join("kiln-cockpit")
                .join("modules.json"),
        );
    }
    home.map(str::trim).filter(|s| !s.is_empty()).map(|h| {
        std::path::PathBuf::from(h)
            .join(".config")
            .join("kiln-cockpit")
            .join("modules.json")
    })
}

/// Sample Egglog workflow-equivalence request pre-loaded into the Verifier tab.
pub const SAMPLE_EGGLOG_WORKFLOW: &str = r#"{
  "mode": "workflow_equivalence",
  "old": {
    "nodes": {
      "gate": { "kind": "test", "depends_on": ["fmt", "lint"] }
    }
  },
  "new": {
    "nodes": {
      "gate": { "depends_on": ["lint", "fmt", "fmt"], "kind": "test" }
    }
  }
}"#;

/// Sample Egglog 4-version `(O, A, B, M)` semantic-merge request.
pub const SAMPLE_EGGLOG_MERGE: &str = r#"{
  "mode": "semantic_merge",
  "base": { "a": 1, "b": 2 },
  "variant_a": { "a": 10, "b": 2 },
  "variant_b": { "a": 1, "b": 20 },
  "candidate": { "a": 10, "b": 20 }
}"#;

/// Return the display label for a [`super::roster::CockpitTab`].
#[must_use]
pub fn tab_label(tab: super::roster::CockpitTab) -> &'static str {
    super::roster::module_spec(tab).label
}
