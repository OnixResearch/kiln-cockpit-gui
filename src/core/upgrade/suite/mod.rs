//! Positive and negative unit tests for the pure upgrade core, plus unified diff parsing.

mod chronicle;
mod compass;
mod launcher;
mod logs;
mod spark;
mod steering;

const GIT_SHOW: &str = "commit 0123456789abcdef0123456789abcdef01234567\n\
Author: agent\n\n    tweak\n\n\
diff --git a/src/lib.rs b/src/lib.rs\nindex 1..2 100644\n--- a/src/lib.rs\n+++ b/src/lib.rs\n\
@@ -1,3 +1,3 @@\n fn a() {}\n--- not a header\n+++ not a header\n fn b() {}\n\
diff --git a/new.txt b/new.txt\nnew file mode 100644\n--- /dev/null\n+++ b/new.txt\n\
@@ -0,0 +1,2 @@\n+hello\n+world\n\\ No newline at end of file\ntrailing prompt $";

fn file_counts(view: &crate::core::upgrade::AttemptDiffView) -> Vec<(&str, usize, usize)> {
    view.files
        .iter()
        .map(|f| (f.path.as_str(), f.added, f.removed))
        .collect()
}

#[test]
fn git_show_counts_files_and_keeps_hunk_body_dashes() {
    let view = crate::core::upgrade::parse_unified_diff(GIT_SHOW, None);
    let hash = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(view.commit.as_deref(), Some(hash));
    assert_eq!(
        file_counts(&view),
        vec![("src/lib.rs", 1, 1), ("new.txt", 2, 0)]
    );
    let count = |kind| view.lines.iter().filter(|(k, _)| *k == kind).count();
    assert_eq!(count(crate::core::upgrade::DiffLineKind::HunkHeader), 2);
    assert_eq!(count(crate::core::upgrade::DiffLineKind::Added), 3);
    assert_eq!(count(crate::core::upgrade::DiffLineKind::Removed), 1);
    let removed = view
        .lines
        .iter()
        .find(|(k, _)| *k == crate::core::upgrade::DiffLineKind::Removed);
    assert_eq!(removed.map(|(_, l)| l.as_str()), Some("--- not a header"));
    assert!(view.lines.iter().all(|(_, l)| l != "trailing prompt $"));
    assert!(view.lines.iter().all(|(_, l)| l != "Author: agent"));
    let explicit = crate::core::upgrade::parse_unified_diff(GIT_SHOW, Some("pinned".to_owned()));
    assert_eq!(explicit.commit.as_deref(), Some("pinned"));
}

#[test]
fn plain_minus_plus_hunks_without_git_headers_split_files() {
    let raw =
        "--- a/one\n+++ b/one\n@@ -1 +1 @@\n-x\n+y\n--- old/two\n+++ new/two\n@@ -2,0 +3 @@\n+z";
    let view = crate::core::upgrade::parse_unified_diff(raw, None);
    assert_eq!(file_counts(&view), vec![("one", 1, 1), ("new/two", 1, 0)]);
    assert_eq!(view.commit, None);
}

#[test]
fn non_patch_text_yields_no_files() {
    for raw in [
        "",
        "hello\nworld",
        "@@ -1 +1 @@\n+orphan hunk",
        "commit nothex\n",
    ] {
        let view = crate::core::upgrade::parse_unified_diff(raw, None);
        assert!(view.files.is_empty(), "{raw:?}");
        assert!(view.lines.is_empty(), "{raw:?}");
    }
}

#[test]
fn extraction_from_ansi_pane_capture() -> Result<(), String> {
    let capture = "$ git show\n\x1b[33mcommit abcdef1\x1b[0m\n\x1b[1mdiff --git a/x b/x\x1b[0m\n\
--- a/x\n+++ b/x\n@@ -1 +1 @@\n\x1b[31m-old\x1b[0m\n\x1b[32m+new\x1b[0m\n$ ";
    let view = crate::core::upgrade::extract_diff_from_capture(capture).ok_or("diff not found")?;
    assert_eq!(view.commit.as_deref(), Some("abcdef1"));
    assert_eq!(file_counts(&view), vec![("x", 1, 1)]);
    let bare_capture = "noise\n--- a/y\n+++ b/y\n@@ -0,0 +1 @@\n+line\n";
    let bare = crate::core::upgrade::extract_diff_from_capture(bare_capture).ok_or("bare")?;
    assert_eq!(file_counts(&bare), vec![("y", 1, 0)]);
    let dashes = "no diff here\n--- just dashes\nplain";
    assert!(crate::core::upgrade::extract_diff_from_capture(dashes).is_none());
    assert!(crate::core::upgrade::extract_diff_from_capture("").is_none());
    Ok(())
}
