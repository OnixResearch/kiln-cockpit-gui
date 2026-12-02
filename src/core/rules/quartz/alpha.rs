//! Conditional GET (`ETag`/`304`) cache, caller RBAC permissions, and whoami badge formatting.

/// Maximum URL entries retained inside [`EtagCache`] before oldest-key eviction.
pub const MAX_ETAG_CACHE_ENTRIES: usize = 128;
/// Default scrollback history lines requested on `GET /v1/machines/{m}/windows/{p}/stream`.
pub const DEFAULT_STREAM_HISTORY_LINES: u16 = 500;
/// Maximum scrollback history lines accepted on `GET /v1/machines/{m}/windows/{p}/stream`.
pub const MAX_STREAM_HISTORY_LINES: u16 = 5_000;
/// Maximum base64 bytes accepted in a single SSE terminal stream chunk (256 KiB).
pub const MAX_STREAM_CHUNK_B64_BYTES: usize = 262_144;

const _: () = {
    assert!(MAX_ETAG_CACHE_ENTRIES > 0);
    assert!(DEFAULT_STREAM_HISTORY_LINES <= MAX_STREAM_HISTORY_LINES);
};

/// Result of a conditional HTTP GET using `If-None-Match` / `ETag`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FetchOutcome<T> {
    /// Server returned `200 OK` with fresh payload.
    Modified(T),
    /// Server returned `304 Not Modified`; caller keeps existing cached state.
    NotModified,
}

impl<T> FetchOutcome<T> {
    /// Returns `true` when the server responded with a fresh payload (`200 OK`).
    #[cfg(test)]
    #[must_use]
    pub const fn is_modified(&self) -> bool {
        !matches!(self, Self::NotModified)
    }

    /// Consume and return the fresh payload when modified, or `None` on `304`.
    #[cfg(test)]
    #[must_use]
    pub fn into_modified(self) -> Option<T> {
        match self {
            Self::Modified(v) => Some(v),
            Self::NotModified => None,
        }
    }

    /// Transform the modified payload while preserving [`FetchOutcome::NotModified`].
    #[must_use]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> FetchOutcome<U> {
        match self {
            Self::Modified(v) => FetchOutcome::Modified(f(v)),
            Self::NotModified => FetchOutcome::NotModified,
        }
    }
}

/// Pure bounded `ETag` cache keyed by exact request URL for `If-None-Match` conditional GETs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EtagCache {
    entries: std::collections::BTreeMap<String, String>,
}

impl EtagCache {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: std::collections::BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn get(&self, url: &str) -> Option<&str> {
        self.entries.get(url).map(String::as_str)
    }

    /// Record a sanitized non-empty ETag for `url`, evicting the lexicographically first key
    /// if the cache reaches [`MAX_ETAG_CACHE_ENTRIES`].
    pub fn record(&mut self, url: impl Into<String>, etag: &str) {
        let cleaned = etag.trim();
        if cleaned.is_empty() || cleaned.bytes().any(|b| b.is_ascii_control()) {
            return;
        }
        let key = url.into();
        if key.is_empty() {
            return;
        }
        if !self.entries.contains_key(&key)
            && self.entries.len() >= MAX_ETAG_CACHE_ENTRIES
            && let Some(first_key) = self.entries.keys().next().cloned()
        {
            self.entries.remove(&first_key);
        }
        self.entries.insert(key, cleaned.to_owned());
    }

    #[cfg(test)]
    pub fn invalidate(&mut self, url: &str) {
        self.entries.remove(url);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Effective UI write permissions derived from `GET /v1/whoami`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CallerPermissions {
    pub can_mutate_work: bool,
    pub can_write_cairn: bool,
    pub can_manage_projects: bool,
    pub can_control_panes: bool,
    pub is_admin: bool,
}

impl CallerPermissions {
    /// Derive UI capability flags from an optional `CallerWhoamiDto`.
    ///
    /// When `whoami` is `None` (e.g. talking to an older server without `/v1/whoami`),
    /// defaults to permissive operator capabilities so legacy deployments stay usable.
    #[must_use]
    pub const fn from_whoami(
        whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
    ) -> Self {
        match whoami {
            Some(w) => Self {
                can_mutate_work: w.can_mutate_work,
                can_write_cairn: w.can_write_cairn,
                can_manage_projects: w.can_manage_projects,
                can_control_panes: w.can_control_panes,
                is_admin: w.is_admin,
            },
            None => Self {
                can_mutate_work: true,
                can_write_cairn: true,
                can_manage_projects: true,
                can_control_panes: true,
                is_admin: true,
            },
        }
    }

    /// Returns `true` when the caller has no write or pane-control privileges.
    #[cfg(test)]
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        !self.can_mutate_work
            && !self.can_write_cairn
            && !self.can_manage_projects
            && !self.can_control_panes
    }
}

/// Canonical uppercase role tag rendered in the cockpit header badge.
#[must_use]
pub const fn token_role_label(role: crate::core::TokenRole) -> &'static str {
    match role {
        crate::core::TokenRole::Admin => "ADMIN",
        crate::core::TokenRole::RepoWriter => "REPO_WRITER",
        crate::core::TokenRole::PrAuthor => "PR_AUTHOR",
        crate::core::TokenRole::ReadOnly => "READ_ONLY",
    }
}

/// Format the top-header identity + role badge from `CallerWhoamiDto`,
/// e.g. `("alice@example.com · ADMIN", SignalTone::Info)` or `("READ_ONLY", SignalTone::Queued)`.
#[must_use]
pub fn format_whoami_badge(
    whoami: &kiln_fleet_core::wire_types::CallerWhoamiDto,
) -> (String, crate::core::SignalTone) {
    let role_str = token_role_label(whoami.role);
    let tone = match whoami.role {
        crate::core::TokenRole::Admin => crate::core::SignalTone::Info,
        crate::core::TokenRole::RepoWriter => crate::core::SignalTone::Success,
        crate::core::TokenRole::PrAuthor => crate::core::SignalTone::Warning,
        crate::core::TokenRole::ReadOnly => crate::core::SignalTone::Queued,
    };
    let identity = whoami
        .user_login
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = crate::core::schema::clean_inline_text(&whoami.principal);
            (!p.is_empty()).then_some(p)
        })
        .or_else(|| {
            let m = crate::core::schema::clean_inline_text(&whoami.machine);
            (!m.is_empty()).then_some(m)
        });
    let label = match identity {
        Some(user) => format!("{user} · {role_str}"),
        None => role_str.to_owned(),
    };
    (label, tone)
}

/// Parse `GET /v1/whoami` JSON into a `CallerWhoamiDto`.
#[must_use]
pub fn parse_whoami_json(
    value: &serde_json::Value,
) -> Option<kiln_fleet_core::wire_types::CallerWhoamiDto> {
    serde_json::from_value::<kiln_fleet_core::wire_types::CallerWhoamiDto>(value.clone()).ok()
}
