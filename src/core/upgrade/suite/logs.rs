//! Structured ANSI log sections, collapse/search filtering, ranges, and permalinks.

const SAMPLE: &str = "boot\n::group::Build crate\n\x1b[32mcompiling\x1b[0m foo\n::endgroup::\n\
=== Tests ===\nrunning 3 tests\n\x1b[31mFAILED\x1b[0m one\n[deploy] staging\n[deploy] prod\n\
[INFO] steady\n[verify] smoke ok\n[2026-12-02] stamped";

#[test]
fn sections_cover_group_banner_and_stage_headers() {
    let (sections, lines) = crate::core::upgrade::parse_structured_log(SAMPLE, 1_000);
    let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, vec!["Build crate", "Tests"]);
    let bounds: Vec<(u32, u32)> = sections
        .iter()
        .map(|s| (s.start_line, s.end_line))
        .collect();
    assert_eq!(bounds, vec![(2, 4), (5, 12)]);
    assert_eq!(lines.len(), 12);
    let boot = lines.first().map(|l| (l.section_id, l.is_section_header));
    assert_eq!(boot, Some((None, false)));
    let compiling = lines
        .get(2)
        .map(|l| (l.raw.as_str(), l.section_id, l.spans.len()));
    assert_eq!(compiling, Some(("compiling foo", Some(0), 2)));
    let headers: Vec<bool> = lines.iter().skip(7).map(|l| l.is_section_header).collect();
    assert_eq!(headers, vec![false; 5], "banner absorbs stage tags");
}

#[test]
fn stage_tags_open_sections_only_on_tag_change_outside_groups() {
    let raw = "[build] a\n[build] b\n[test] c\n[WARN] noisy\n[2026] ts\n[test] d";
    let (sections, lines) = crate::core::upgrade::parse_structured_log(raw, 100);
    let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, vec!["build", "test"]);
    let ids: Vec<Option<u32>> = lines.iter().map(|l| l.section_id).collect();
    assert_eq!(
        ids,
        vec![Some(0), Some(0), Some(1), Some(1), Some(1), Some(1)]
    );
    assert_eq!(sections.get(1).map(|s| s.end_line), Some(6));
}

#[test]
fn truncation_keeps_absolute_line_numbers_and_zero_is_empty() {
    let (_, lines) = crate::core::upgrade::parse_structured_log("one\ntwo\nthree\nfour", 2);
    let numbers: Vec<u32> = lines.iter().map(|l| l.line_no).collect();
    assert_eq!(numbers, vec![3, 4]);
    let (sections, lines) = crate::core::upgrade::parse_structured_log("x", 0);
    assert!(sections.is_empty());
    assert!(lines.is_empty());
    let (sections, lines) = crate::core::upgrade::parse_structured_log("::group::\nbody", 10);
    assert_eq!(
        sections.first().map(|s| s.title.as_str()),
        Some("(untitled)")
    );
    assert_eq!(lines.len(), 2);
}

#[test]
fn collapse_hides_bodies_and_search_overrides_collapse() {
    let (_, lines) = crate::core::upgrade::parse_structured_log(SAMPLE, 1_000);
    let collapsed = std::collections::BTreeSet::from([0_u32]);
    let visible = crate::core::upgrade::filter_log_lines(&lines, &collapsed, "");
    assert!(visible.iter().any(|l| l.raw == "::group::Build crate"));
    assert!(visible.iter().all(|l| l.raw != "compiling foo"));
    assert_eq!(visible.len(), lines.len() - 2);
    let hits = crate::core::upgrade::filter_log_lines(&lines, &collapsed, "  COMPILING ");
    assert_eq!(hits.iter().map(|l| l.line_no).collect::<Vec<_>>(), vec![3]);
    let none = std::collections::BTreeSet::new();
    assert!(crate::core::upgrade::filter_log_lines(&lines, &none, "absent").is_empty());
}

#[test]
fn ranges_and_permalinks() {
    let (_, lines) = crate::core::upgrade::parse_structured_log("a\nb\nc\nd", 100);
    assert_eq!(
        crate::core::upgrade::extract_line_range(&lines, 2, 3),
        "b\nc"
    );
    assert_eq!(
        crate::core::upgrade::extract_line_range(&lines, 3, 2),
        "b\nc"
    );
    assert_eq!(crate::core::upgrade::extract_line_range(&lines, 9, 12), "");
    let link = |range| crate::core::upgrade::format_log_permalink("job-42", range);
    assert_eq!(link(Some((120, 140))), "#/slurm/job/job-42#L120-140");
    assert_eq!(link(Some((140, 120))), "#/slurm/job/job-42#L120-140");
    assert_eq!(link(None), "#/slurm/job/job-42");
    let parsed = crate::core::upgrade::parse_route(&link(Some((5, 5))));
    assert_eq!(parsed.and_then(|r| r.log_lines), Some((5, 5)));
}
