//! Structured ANSI log model: section detection, collapse/search filtering, and
//! line-range permalinks over the shared SGR parser.

const MAX_SECTION_TITLE_CHARS: usize = 120;
const MAX_STAGE_TAG_CHARS: usize = 40;
const MAX_LOG_SECTIONS: usize = 4_096;
const LOG_LEVEL_TAGS: [&str; 7] = [
    "info", "warn", "warning", "error", "debug", "trace", "notice",
];

/// One collapsible log section spanning `start_line..=end_line` (1-based).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogSection {
    pub id: u32,
    pub title: String,
    pub start_line: u32,
    pub end_line: u32,
}

/// One rendered log line with its ANSI-styled spans and owning section.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogLineView {
    pub line_no: u32,
    pub section_id: Option<u32>,
    pub raw: String,
    pub spans: Vec<crate::core::StyledSpan>,
    pub is_section_header: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SectionKind {
    Group,
    Banner,
    Stage,
}

fn banner_title(trimmed: &str) -> Option<&str> {
    let inner = trimmed.strip_prefix("===")?.strip_suffix("===")?;
    let title = inner.trim_matches('=').trim();
    (!title.is_empty()).then_some(title)
}

fn stage_tag(trimmed: &str) -> Option<&str> {
    let (tag, _) = trimmed.strip_prefix('[')?.split_once(']')?;
    let first = tag.chars().next()?;
    let is_allowed =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.' | '/');
    let is_level = LOG_LEVEL_TAGS
        .iter()
        .any(|lvl| tag.eq_ignore_ascii_case(lvl));
    (first.is_ascii_alphabetic()
        && tag.len() <= MAX_STAGE_TAG_CHARS
        && tag.chars().all(is_allowed)
        && !is_level)
        .then_some(tag)
}

/// Section header detection state carried across lines, owning the parsed sections.
struct SectionCursor {
    sections: Vec<LogSection>,
    open: Option<(u32, SectionKind)>,
    stage: Option<String>,
}

impl SectionCursor {
    /// Open a new section at `line_no`; `None` once [`MAX_LOG_SECTIONS`] is reached.
    fn start(&mut self, title: &str, line_no: u32) -> Option<u32> {
        if self.sections.len() >= MAX_LOG_SECTIONS {
            return None;
        }
        let id = u32::try_from(self.sections.len()).ok()?;
        let clipped: String = title.trim().chars().take(MAX_SECTION_TITLE_CHARS).collect();
        self.sections.push(LogSection {
            id,
            title: if clipped.is_empty() {
                "(untitled)".to_owned()
            } else {
                clipped
            },
            start_line: line_no,
            end_line: line_no,
        });
        Some(id)
    }

    /// Classify `trimmed`; returns `(is_header, should_close_after)`.
    fn advance(&mut self, trimmed: &str, line_no: u32) -> (bool, bool) {
        let opened = if let Some(title) = trimmed.strip_prefix("::group::") {
            Some((title, SectionKind::Group))
        } else if trimmed.starts_with("::endgroup::") {
            return (false, true);
        } else if let Some(title) = banner_title(trimmed) {
            Some((title, SectionKind::Banner))
        } else {
            stage_tag(trimmed)
                .filter(|tag| {
                    self.open.is_none_or(|(_, kind)| kind == SectionKind::Stage)
                        && self.stage.as_deref() != Some(*tag)
                })
                .map(|tag| (tag, SectionKind::Stage))
        };
        let Some((title, kind)) = opened else {
            return (false, false);
        };
        let Some(id) = self.start(title, line_no) else {
            return (false, false);
        };
        self.open = Some((id, kind));
        self.stage = (kind == SectionKind::Stage).then(|| title.to_owned());
        (true, false)
    }
}

/// Parse an ANSI log into sections and line views, keeping the last `max_lines` lines.
///
/// Headers: `::group::Title` … `::endgroup::`, `=== Title ===` banners, and `[stage] …`
/// prefixes (a new stage section starts only when the tag changes; log-level and
/// timestamp brackets are ignored). Line numbers stay absolute after truncation.
#[must_use]
pub fn parse_structured_log(raw: &str, max_lines: u32) -> (Vec<LogSection>, Vec<LogLineView>) {
    if max_lines == 0 {
        return (Vec::new(), Vec::new());
    }
    let styled = crate::core::parse_ansi_styled_lines(raw, usize::MAX);
    let keep = usize::try_from(max_lines).unwrap_or(styled.len());
    let skip = styled.len().saturating_sub(keep);
    let mut lines = Vec::with_capacity(styled.len().saturating_sub(skip));
    let mut cursor = SectionCursor {
        sections: Vec::new(),
        open: None,
        stage: None,
    };
    for (idx, spans) in styled.into_iter().enumerate().skip(skip) {
        let Ok(line_no) = u32::try_from(idx.saturating_add(1)) else {
            break;
        };
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        let (is_header, should_close) = cursor.advance(text.trim(), line_no);
        let section_id = cursor.open.map(|(id, _)| id);
        if let Some(section) = section_id
            .and_then(|id| usize::try_from(id).ok())
            .and_then(|idx| cursor.sections.get_mut(idx))
        {
            section.end_line = line_no;
        }
        lines.push(LogLineView {
            line_no,
            section_id,
            raw: text,
            spans,
            is_section_header: is_header,
        });
        if should_close {
            cursor.open = None;
            cursor.stage = None;
        }
    }
    (cursor.sections, lines)
}

/// Visible lines: with an empty `search`, hide bodies of `collapsed_sections` (headers stay);
/// with a search term, show every case-insensitive match regardless of collapse state.
#[must_use]
pub fn filter_log_lines<'a>(
    lines: &'a [LogLineView],
    collapsed_sections: &std::collections::BTreeSet<u32>,
    search: &str,
) -> Vec<&'a LogLineView> {
    let needle = search.trim().to_lowercase();
    lines
        .iter()
        .filter(|line| {
            if needle.is_empty() {
                line.is_section_header
                    || line
                        .section_id
                        .is_none_or(|id| !collapsed_sections.contains(&id))
            } else {
                line.raw.to_lowercase().contains(&needle)
            }
        })
        .collect()
}

/// Plain text of lines `start..=end` (order-insensitive, 1-based) joined by `\n`.
#[must_use]
pub fn extract_line_range(lines: &[LogLineView], start: u32, end: u32) -> String {
    let (lo, hi) = (start.min(end), start.max(end));
    lines
        .iter()
        .filter(|line| (lo..=hi).contains(&line.line_no))
        .map(|line| line.raw.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Hash permalink for a Slurm job log, e.g. `#/slurm/job/<id>#L120-140`.
#[must_use]
pub fn format_log_permalink(job_id: &str, range: Option<(u32, u32)>) -> String {
    super::format_route(&super::HashRoute {
        slurm_job: Some(job_id.to_owned()),
        log_lines: range.map(|(a, b)| (a.min(b), a.max(b))),
        ..super::HashRoute::for_tab(crate::core::CockpitTab::Work)
    })
}
