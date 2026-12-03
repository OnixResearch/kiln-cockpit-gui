//! Hash route parse/format round trips and the browser-safe `g`-chord keymap.

fn press(
    state: &mut crate::core::upgrade::KeyChordState,
    key: &str,
    now_ms: u64,
) -> crate::core::upgrade::KeyIntent {
    let event = crate::core::upgrade::WebKeyEvent {
        key,
        ctrl_or_cmd: false,
        alt: false,
        shift: false,
        now_ms,
        text_input_focused: false,
    };
    crate::core::upgrade::resolve_web_key_intent(state, &event)
}

#[test]
fn every_documented_hash_parses_and_round_trips() -> Result<(), String> {
    let cases = [
        ("#/machines", crate::core::CockpitTab::Machines),
        ("#/inbox", crate::core::CockpitTab::Inbox),
        ("#/claims", crate::core::CockpitTab::Claims),
        ("#/work", crate::core::CockpitTab::Work),
        ("#/merge-queue", crate::core::CockpitTab::MergeQueue),
        ("#/panes", crate::core::CockpitTab::Panes),
        ("#/editor", crate::core::CockpitTab::Editor),
        ("#/egglog", crate::core::CockpitTab::Egglog),
        ("#/machines/aspen3", crate::core::CockpitTab::Machines),
        ("#/cairn/kiln/add-inbox", crate::core::CockpitTab::Cairn),
        ("#/slurm/job/job-42", crate::core::CockpitTab::Work),
        ("#/slurm/job/job-42#L120-140", crate::core::CockpitTab::Work),
        ("#/slurm/job/job-42#L7", crate::core::CockpitTab::Work),
    ];
    for (raw, tab) in cases {
        let parsed =
            crate::core::upgrade::parse_route(raw).ok_or(format!("{raw} did not parse"))?;
        assert_eq!(parsed.tab, tab, "{raw}");
        assert_eq!(crate::core::upgrade::format_route(&parsed), raw);
    }
    Ok(())
}

#[test]
fn hash_entities_decode_and_reencode() -> Result<(), String> {
    let host = crate::core::upgrade::parse_route("#/machines/aspen3").ok_or("host")?;
    assert_eq!(host.host.as_deref(), Some("aspen3"));
    let job = crate::core::upgrade::parse_route("#/slurm/job/job-42#L120-140").ok_or("job")?;
    assert_eq!(job.slurm_job.as_deref(), Some("job-42"));
    assert_eq!(job.log_lines, Some((120, 140)));
    let nested =
        crate::core::upgrade::parse_route("#/cairn/OnixResearch/kiln/add-inbox").ok_or("nested")?;
    let expected = ("OnixResearch/kiln".to_owned(), "add-inbox".to_owned());
    assert_eq!(nested.cairn, Some(expected.clone()));
    assert_eq!(
        crate::core::upgrade::format_route(&nested),
        "#/cairn/OnixResearch%2Fkiln/add-inbox"
    );
    let encoded = crate::core::upgrade::parse_route("#/cairn/OnixResearch%2Fkiln/add-inbox")
        .ok_or("encoded")?;
    assert_eq!(encoded.cairn, Some(expected));
    let bare = crate::core::upgrade::parse_route("/machines").map(|r| r.tab);
    assert_eq!(bare, Some(crate::core::CockpitTab::Machines));
    let root = crate::core::upgrade::parse_route("#/").map(|r| r.tab);
    assert_eq!(root, Some(crate::core::CockpitTab::Machines));
    Ok(())
}

#[test]
fn malformed_hashes_are_rejected() {
    for raw in [
        "",
        "#/unknown",
        "#/machines/a/b",
        "#/machines/%zz",
        "#/machines/%0a",
        "#/slurm/job",
        "#/slurm/job/job-1#L0",
        "#/slurm/job/job-1#L9-3",
        "#/slurm/job/job-1#X1",
        "#/inbox#L1-2",
        "#/cairn/only-repo",
    ] {
        assert_eq!(crate::core::upgrade::parse_route(raw), None, "{raw}");
    }
    let oversized = format!("#/{}", "a".repeat(4_096));
    assert_eq!(crate::core::upgrade::parse_route(&oversized), None);
}

#[test]
fn formatting_ignores_entities_foreign_to_the_tab() {
    let stray = crate::core::upgrade::HashRoute {
        host: Some("aspen3".to_owned()),
        ..crate::core::upgrade::HashRoute::for_tab(crate::core::CockpitTab::MergeQueue)
    };
    assert_eq!(crate::core::upgrade::format_route(&stray), "#/merge-queue");
}

#[test]
fn g_chords_jump_tabs_within_timeout_only() {
    let mut state = crate::core::upgrade::KeyChordState::default();
    let none = crate::core::upgrade::KeyIntent::None;
    assert_eq!(press(&mut state, "g", 1_000), none);
    assert_eq!(state.since_ms, Some(1_000));
    let jump = crate::core::upgrade::KeyIntent::JumpTab(crate::core::CockpitTab::Inbox);
    assert_eq!(press(&mut state, "i", 1_500), jump);
    assert_eq!(state.since_ms, None);
    assert_eq!(press(&mut state, "g", 2_000), none);
    let late = 2_000 + crate::core::upgrade::CHORD_TIMEOUT_MS + 1;
    assert_eq!(press(&mut state, "m", late), none);
    assert_eq!(press(&mut state, "g", 5_000), none);
    assert_eq!(press(&mut state, "z", 5_100), none);
    assert_eq!(press(&mut state, "m", 5_200), none);
    assert_eq!(press(&mut state, "g", 9_000), none);
    assert_eq!(
        press(&mut state, "q", 8_000),
        none,
        "clock regression expires chord"
    );
}

/// Keymap fixture: key, `[ctrl_or_cmd, alt, shift, text_input_focused]`, expected intent.
type KeymapCase = (&'static str, [bool; 4], crate::core::upgrade::KeyIntent);

const KEYMAP_CASES: [KeymapCase; 11] = [
    ("k", [true, false, false, false], crate::core::upgrade::KeyIntent::OpenPalette),
    ("P", [false, false, true, true], crate::core::upgrade::KeyIntent::None),
    ("P", [true, false, true, false], crate::core::upgrade::KeyIntent::OpenPalette),
    ("k", [true, true, false, false], crate::core::upgrade::KeyIntent::None),
    ("r", [true, false, false, false], crate::core::upgrade::KeyIntent::None),
    ("?", [false, false, true, false], crate::core::upgrade::KeyIntent::ToggleHelp),
    ("/", [false, false, false, false], crate::core::upgrade::KeyIntent::FocusFilter),
    ("/", [false, false, false, true], crate::core::upgrade::KeyIntent::None),
    ("g", [false, false, false, true], crate::core::upgrade::KeyIntent::None),
    ("Escape", [false, false, false, true], crate::core::upgrade::KeyIntent::Escape),
    ("G", [false, false, true, false], crate::core::upgrade::KeyIntent::None),
];

#[test]
fn web_keymap_is_browser_safe() {
    for (key, [ctrl_or_cmd, alt, shift, text_input_focused], expected) in KEYMAP_CASES {
        let event = crate::core::upgrade::WebKeyEvent {
            key,
            ctrl_or_cmd,
            alt,
            shift,
            now_ms: 10,
            text_input_focused,
        };
        let mut state = crate::core::upgrade::KeyChordState::default();
        assert_eq!(
            crate::core::upgrade::resolve_web_key_intent(&mut state, &event),
            expected,
            "{event:?}"
        );
    }
}
