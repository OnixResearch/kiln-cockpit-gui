//! Command palette entries with proof-gated mutations and a deterministic fuzzy scorer.

mod catalog;
mod sweep;

pub use catalog::build_palette_entries;

const MAX_QUERY_TERMS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PaletteCategory {
    View,
    Host,
    Cairn,
    Slurm,
    Claim,
    Pane,
    Action,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaletteAction {
    SelectTab(crate::core::CockpitTab),
    InspectHost(String),
    InspectCairn { repo: String, change_id: String },
    InspectSlurmJob(String),
    Mutation(crate::core::PendingMutation),
    ToggleTheme,
    ToggleRail,
    ToggleDebug,
    ToggleHelp,
    RefreshNow,
    PlanAutoscale,
    SyncAllCairns,
    OpenModulesDrawer,
}

/// One palette row. Exactly one of `action` / `blocked_reason` is `Some`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaletteEntry {
    pub id: String,
    pub category: PaletteCategory,
    pub title: String,
    pub subtitle: String,
    pub keywords: String,
    pub action: Option<PaletteAction>,
    pub blocked_reason: Option<String>,
}

/// Subsequence score of `needle` in `hay` rewarding contiguous runs; `None` if absent.
fn subsequence_score(hay: &str, needle: &str) -> Option<u32> {
    let mut hay_chars = hay.chars();
    let (mut score, mut run, mut gaps) = (0_u32, 0_u32, 0_u32);
    for wanted in needle.chars() {
        let mut is_matched = false;
        for candidate in hay_chars.by_ref() {
            if candidate == wanted {
                is_matched = true;
                break;
            }
            run = 0;
            gaps = gaps.saturating_add(1);
        }
        if !is_matched {
            return None;
        }
        run = run.saturating_add(1);
        score = score.saturating_add(run.saturating_mul(4));
    }
    Some(score.saturating_add(100).saturating_sub(gaps.min(99)))
}

fn term_score(title: &str, hay: &str, term: &str) -> Option<u32> {
    if title.starts_with(term) {
        return Some(1_000);
    }
    if title.split_whitespace().any(|word| word.starts_with(term)) {
        return Some(800);
    }
    if title.contains(term) {
        return Some(600);
    }
    if hay.contains(term) {
        return Some(400);
    }
    subsequence_score(title, term)
        .map(|s| s.saturating_add(100))
        .or_else(|| subsequence_score(hay, term))
}

/// Rank `entries` against `query` (prefix > word-prefix > substring > fuzzy subsequence);
/// every whitespace term must match. Ties keep input order; actionable rows outrank blocked.
#[must_use]
pub fn filter_palette_entries(
    entries: &[PaletteEntry],
    query: &str,
    limit: u32,
) -> Vec<PaletteEntry> {
    let lowered = query.trim().to_lowercase();
    let terms: Vec<&str> = lowered.split_whitespace().take(MAX_QUERY_TERMS).collect();
    let mut scored: Vec<(u32, usize, &PaletteEntry)> = Vec::with_capacity(entries.len());
    for (idx, item) in entries.iter().enumerate() {
        let title = item.title.to_lowercase();
        let hay = format!("{title} {} {} {}", item.subtitle, item.keywords, item.id).to_lowercase();
        let total = terms.iter().try_fold(0_u32, |acc, term| {
            term_score(&title, &hay, term).map(|s| acc.saturating_add(s))
        });
        if let Some(total) = total {
            let bonus = u32::from(item.action.is_some()).saturating_mul(10);
            scored.push((total.saturating_add(bonus), idx, item));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(usize::try_from(limit).unwrap_or(entries.len()))
        .map(|(_, _, item)| item.clone())
        .collect()
}
