//! Runtime-configurable enabled cockpit views.

const MAX_CSV_MODULES: usize = 64;

/// Runtime-configurable set of enabled cockpit views.
///
/// Invariants:
/// - Always ordered according to [`super::roster::COCKPIT_MODULES`].
/// - Always deduplicated.
/// - Guaranteed non-empty (refuses to disable the last remaining module).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CockpitModuleConfig {
    enabled: Vec<super::roster::CockpitTab>,
}

impl Default for CockpitModuleConfig {
    fn default() -> Self {
        Self {
            enabled: super::roster::COCKPIT_MODULES
                .iter()
                .filter(|spec| spec.default_enabled)
                .map(|spec| spec.tab)
                .collect(),
        }
    }
}

impl CockpitModuleConfig {
    fn canonicalize(tabs: &[super::roster::CockpitTab]) -> Vec<super::roster::CockpitTab> {
        super::roster::COCKPIT_MODULES
            .iter()
            .map(|spec| spec.tab)
            .filter(|tab| tabs.contains(tab))
            .collect()
    }

    /// Whether `tab` is currently enabled.
    #[must_use]
    pub fn is_enabled(&self, tab: super::roster::CockpitTab) -> bool {
        self.enabled.contains(&tab)
    }

    /// Enabled tabs in canonical navigation order.
    #[must_use]
    pub fn enabled_tabs(&self) -> &[super::roster::CockpitTab] {
        &self.enabled
    }

    /// Enable `tab`, maintaining canonical order and deduplication.
    pub fn enable(&mut self, tab: super::roster::CockpitTab) {
        if !self.is_enabled(tab) {
            self.enabled.push(tab);
            self.enabled = Self::canonicalize(&self.enabled);
        }
    }

    /// Disable `tab`. Refuses to disable the last remaining enabled module,
    /// returning `false` when refused or when `tab` was already disabled.
    pub fn disable(&mut self, tab: super::roster::CockpitTab) -> bool {
        if !self.is_enabled(tab) || self.enabled.len() <= 1 {
            return false;
        }
        self.enabled.retain(|candidate| *candidate != tab);
        true
    }

    /// Toggle `tab` on or off. Returns `true` if the enabled module set changed,
    /// or `false` if disabling the last remaining enabled module was refused.
    pub fn toggle(&mut self, tab: super::roster::CockpitTab) -> bool {
        if self.is_enabled(tab) {
            self.disable(tab)
        } else {
            self.enable(tab);
            true
        }
    }

    /// Return `current` if it is enabled, otherwise fall back to the first enabled tab.
    #[must_use]
    pub fn ensure_active_tab(
        &self,
        current: super::roster::CockpitTab,
    ) -> super::roster::CockpitTab {
        if self.is_enabled(current) {
            current
        } else {
            self.enabled
                .first()
                .copied()
                .unwrap_or(super::roster::CockpitTab::Machines)
        }
    }

    /// Cycle to the next enabled tab in canonical order, skipping disabled modules.
    #[must_use]
    pub fn next_enabled(&self, current: super::roster::CockpitTab) -> super::roster::CockpitTab {
        if let Some(pos) = self.enabled.iter().position(|tab| *tab == current) {
            return self
                .enabled
                .get(pos + 1)
                .or_else(|| self.enabled.first())
                .copied()
                .unwrap_or(super::roster::CockpitTab::Machines);
        }
        let module_count = super::roster::COCKPIT_MODULES.len();
        if let Some(cur_canonical) = super::roster::COCKPIT_MODULES
            .iter()
            .position(|spec| spec.tab == current)
        {
            for offset in 1..=module_count {
                let idx = cur_canonical
                    .saturating_add(offset)
                    .checked_rem(module_count)
                    .unwrap_or(0);
                if let Some(spec) = super::roster::COCKPIT_MODULES.get(idx)
                    && self.is_enabled(spec.tab)
                {
                    return spec.tab;
                }
            }
        }
        self.enabled
            .first()
            .copied()
            .unwrap_or(super::roster::CockpitTab::Machines)
    }

    /// Map a 1-based hotkey (`1..=enabled.len()`) dynamically to the enabled tab.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub(crate) fn tab_for_hotkey(
        &self,
        one_based_index: usize,
    ) -> Option<super::roster::CockpitTab> {
        let zero_based = one_based_index.checked_sub(1)?;
        self.enabled.get(zero_based).copied()
    }

    /// Parse a comma-separated module list (e.g. `"machines,panes,work"`).
    /// Rejects empty lists, empty entries, and unknown module identifiers.
    pub fn from_csv(spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("module list cannot be empty".to_owned());
        }
        let mut parsed = Vec::with_capacity(super::roster::COCKPIT_MODULES.len());
        for part in trimmed.split(',').take(MAX_CSV_MODULES) {
            let token = part.trim();
            if token.is_empty() {
                return Err(format!("empty module identifier in '{spec}'"));
            }
            if parsed.len() < MAX_CSV_MODULES {
                parsed.push(super::roster::CockpitTab::parse(token)?);
            }
        }
        let canonical = Self::canonicalize(&parsed);
        if canonical.is_empty() {
            return Err("module list must enable at least one module".to_owned());
        }
        Ok(Self { enabled: canonical })
    }

    /// Apply explicit enable and disable overrides while preserving the non-empty invariant.
    pub fn apply_overrides(
        &mut self,
        enable: &[super::roster::CockpitTab],
        disable: &[super::roster::CockpitTab],
    ) {
        for &tab in enable {
            self.enable(tab);
        }
        for &tab in disable {
            if !self.disable(tab) {}
        }
    }

    /// Parse a persisted JSON module configuration, normalizing order and rejecting empty sets.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|err| format!("invalid modules.json: {err}"))?;
        let canonical = Self::canonicalize(&parsed.enabled);
        if canonical.is_empty() {
            return Err("modules.json must enable at least one module".to_owned());
        }
        Ok(Self { enabled: canonical })
    }

    /// Serialize this module configuration as pretty-printed JSON for persistence.
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("failed to serialize modules.json: {err}"))
    }
}
