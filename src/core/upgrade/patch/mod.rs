//! Unified diff parser for per-attempt commit diffs and captured pane output.

const MAX_DIFF_LINES: usize = 20_000;
const MAX_DIFF_FILES: usize = 1_000;
const FILE_META_PREFIXES: [&str; 12] = [
    "index ",
    "new file mode",
    "deleted file mode",
    "old mode",
    "new mode",
    "similarity index",
    "dissimilarity index",
    "rename from",
    "rename to",
    "copy from",
    "copy to",
    "Binary files",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiffLineKind {
    FileHeader,
    HunkHeader,
    Added,
    Removed,
    Context,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DiffFileSummary {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AttemptDiffView {
    pub commit: Option<String>,
    pub files: Vec<DiffFileSummary>,
    pub lines: Vec<(DiffLineKind, String)>,
}

fn commit_line(line: &str) -> Option<String> {
    let hash = line.strip_prefix("commit ")?.split_whitespace().next()?;
    ((7..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hash.to_owned())
}

fn hunk_counts(line: &str) -> Option<(usize, usize)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old_spec, rest) = rest.split_once(" +")?;
    let (new_spec, _) = rest.split_once(" @@")?;
    let count = |spec: &str| match spec.split_once(',') {
        Some((_, n)) => n.parse::<usize>().ok(),
        None => spec.parse::<usize>().ok().map(|_| 1),
    };
    Some((count(old_spec)?, count(new_spec)?))
}

fn side_path(rest: &str) -> Option<&str> {
    let path = rest.split('\t').next()?.trim();
    if path == "/dev/null" || path.is_empty() {
        return None;
    }
    Some(
        path.strip_prefix("a/")
            .or_else(|| path.strip_prefix("b/"))
            .unwrap_or(path),
    )
}

struct DiffBuilder {
    view: AttemptDiffView,
    hunk: Option<(usize, usize)>,
    expect_new_file: bool,
}

impl DiffBuilder {
    fn start_file(&mut self, path: &str) {
        if self.view.files.len() < MAX_DIFF_FILES {
            self.view.files.push(DiffFileSummary {
                path: path.to_owned(),
                added: 0,
                removed: 0,
            });
        }
    }

    fn header(&mut self, kind: DiffLineKind, line: &str) {
        self.view.lines.push((kind, line.to_owned()));
    }

    /// Consume `line` as hunk body; returns `false` when it is not body content.
    /// An exhausted hunk stays open only for a trailing `\ No newline` marker.
    fn hunk_body(&mut self, line: &str) -> bool {
        let Some((old, new)) = self.hunk else {
            return false;
        };
        let kind = match line.chars().next() {
            Some('\\') => {
                self.header(DiffLineKind::Context, line);
                return true;
            }
            Some('+') if new > 0 => DiffLineKind::Added,
            Some('-') if old > 0 => DiffLineKind::Removed,
            Some(' ') | None if old > 0 && new > 0 => DiffLineKind::Context,
            _ => {
                self.hunk = None;
                return false;
            }
        };
        let file = self.view.files.last_mut();
        let (old, new) = match kind {
            DiffLineKind::Added => {
                if let Some(f) = file {
                    f.added = f.added.saturating_add(1);
                }
                (old, new.saturating_sub(1))
            }
            DiffLineKind::Removed => {
                if let Some(f) = file {
                    f.removed = f.removed.saturating_add(1);
                }
                (old.saturating_sub(1), new)
            }
            _ => (old.saturating_sub(1), new.saturating_sub(1)),
        };
        self.hunk = Some((old, new));
        self.header(kind, line);
        true
    }

    fn feed(&mut self, line: &str) {
        if self.hunk_body(line) {
            return;
        }
        if self.view.commit.is_none()
            && let Some(hash) = commit_line(line)
        {
            self.view.commit = Some(hash);
        } else if let Some(rest) = line.strip_prefix("diff --git ") {
            let path = rest.rsplit_once(" b/").map_or(rest, |(_, b)| b);
            self.start_file(path);
            self.expect_new_file = false;
            self.header(DiffLineKind::FileHeader, line);
        } else if let Some(rest) = line.strip_prefix("--- ") {
            if self.expect_new_file {
                self.start_file(side_path(rest).unwrap_or_default());
                self.expect_new_file = false;
            }
            self.header(DiffLineKind::FileHeader, line);
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            if let (Some(path), Some(file)) = (side_path(rest), self.view.files.last_mut()) {
                path.clone_into(&mut file.path);
            }
            self.expect_new_file = true;
            self.header(DiffLineKind::FileHeader, line);
        } else if line.starts_with("@@") && !self.view.files.is_empty() {
            self.hunk = Some(hunk_counts(line).unwrap_or((usize::MAX, usize::MAX)));
            self.header(DiffLineKind::HunkHeader, line);
        } else if !self.view.files.is_empty()
            && FILE_META_PREFIXES.iter().any(|p| line.starts_with(p))
        {
            self.header(DiffLineKind::FileHeader, line);
        }
    }
}

/// Parse unified diff text (`git diff`, `git show`, or plain `---`/`+++` hunks).
/// Hunk bodies are bounded by their `@@ -a,b +c,d @@` counts, so `--- `/`+++ `
/// content lines inside a hunk are never mistaken for file headers.
#[must_use]
pub fn parse_unified_diff(raw: &str, commit: Option<String>) -> AttemptDiffView {
    let mut builder = DiffBuilder {
        view: AttemptDiffView {
            commit,
            ..AttemptDiffView::default()
        },
        hunk: None,
        expect_new_file: true,
    };
    for line in raw.lines().take(MAX_DIFF_LINES) {
        builder.feed(line);
    }
    builder.view
}

/// Locate a diff inside ANSI terminal capture text (first `diff --git` line, or a
/// `--- ` line directly followed by `+++ `). Returns `None` when no file diff is found.
#[must_use]
pub fn extract_diff_from_capture(capture: &str) -> Option<AttemptDiffView> {
    let plain: Vec<String> = crate::core::parse_ansi_styled_lines(capture, MAX_DIFF_LINES)
        .into_iter()
        .map(|spans| spans.iter().map(|span| span.text.as_str()).collect())
        .collect();
    let start = (0..plain.len()).find(|&idx| {
        plain.get(idx).is_some_and(|line| {
            line.starts_with("diff --git ")
                || (line.starts_with("--- ")
                    && plain
                        .get(idx.saturating_add(1))
                        .is_some_and(|next| next.starts_with("+++ ")))
        })
    })?;
    let commit = plain
        .get(..start)?
        .iter()
        .rev()
        .find_map(|line| commit_line(line));
    let view = parse_unified_diff(&plain.get(start..)?.join("\n"), commit);
    (!view.files.is_empty()).then_some(view)
}
