#[test]
fn ansi_sgr_parser_handles_colors_styles_and_osc7501_stripping() {
    assert_eq!(
        crate::core::build_pane_capture_ansi_subpath(
            "aspen3",
            "w1:p1",
            crate::core::DEFAULT_ANSI_CAPTURE_LINES
        ),
        Ok(
            "/machines/aspen3/windows/w1:p1/capture?lines=500&format=ansi&source=visible"
                .to_owned()
        )
    );
    assert!(crate::core::build_pane_capture_ansi_subpath("bad/host", "w1:p1", 500).is_err());

    let raw = concat!(
        "\x1b]7501;app=codex:state=working:msg=Y29tcGlsaW5n\x1b\\",
        "\x1b[?25l\x1b[1;31mERR\x1b[0m ",
        "\x1b[2;3;38;5;196mhot\x1b[0m ",
        "\x1b[38;2;10;20;30;48;2;40;50;60mrgb\x1b[m\n",
        "\x1b]0;Window Title\x07\x1b[92mOK\x1b[0m"
    );
    assert_eq!(
        crate::core::summarize_pane_osc7501(raw),
        Some("OSC 7501: codex:working (compiling)".to_owned())
    );

    let lines = crate::core::parse_ansi_styled_lines(raw, 40);
    assert_eq!(lines.len(), 2);
    let Some(line0) = lines.first() else {
        assert_eq!(lines.len(), 2);
        return;
    };
    let plain0: String = line0.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(plain0, "ERR hot rgb");
    assert!(!plain0.contains("7501"));
    assert!(!plain0.contains("?25l"));

    let err_span = line0.first().unwrap_or_else(|| unreachable!());
    assert_eq!(err_span.text, "ERR");
    assert!(err_span.bold);
    assert_eq!(err_span.fg, Some(crate::core::AnsiRgb::new(243, 139, 168)));

    let hot_span = line0.get(2).unwrap_or_else(|| unreachable!());
    assert_eq!(hot_span.text, "hot");
    assert!(hot_span.dim);
    assert!(hot_span.italic);
    assert_eq!(hot_span.fg, Some(crate::core::AnsiRgb::new(255, 0, 0)));

    let rgb_span = line0.get(4).unwrap_or_else(|| unreachable!());
    assert_eq!(rgb_span.text, "rgb");
    assert_eq!(rgb_span.fg, Some(crate::core::AnsiRgb::new(10, 20, 30)));
    assert_eq!(rgb_span.bg, Some(crate::core::AnsiRgb::new(40, 50, 60)));

    let ok_span = lines
        .get(1)
        .and_then(|l| l.first())
        .unwrap_or_else(|| unreachable!());
    assert_eq!(ok_span.text, "OK");
    assert_eq!(ok_span.fg, Some(crate::core::AnsiRgb::new(137, 216, 139)));
}

#[test]
fn ansi_sgr_parser_handles_colon_rgb_tail_and_malformed_escapes() {
    let tail_lines =
        crate::core::parse_ansi_styled_lines("l1\nl2\n\x1b[38:2:12:34:56mcol\x1b[38;5;240mgray", 2);
    assert_eq!(tail_lines.len(), 2);
    let Some(last_line) = tail_lines.get(1) else {
        assert_eq!(tail_lines.len(), 2);
        return;
    };
    assert_eq!(
        last_line.first().and_then(|s| s.fg),
        Some(crate::core::AnsiRgb::new(12, 34, 56))
    );
    assert_eq!(
        last_line.get(1).and_then(|s| s.fg),
        Some(crate::core::AnsiRgb::new(88, 88, 88))
    );

    for malformed in [
        "\x1b",
        "\x1b[",
        "\x1b[38;2;255",
        "\x1b[38;5",
        "\x1b[99999999999999999999mhi",
        "\x1b]7501;unterminated",
        "\x1bPdcsterminatorless",
        "\x1b(",
    ] {
        let parsed = crate::core::parse_ansi_styled_lines(malformed, 10);
        assert!(parsed.len() <= 10);
    }
    assert!(crate::core::parse_ansi_styled_lines("abc", 0).is_empty());
}

#[test]
fn classifies_attempt_phase_tones_and_validates_hc_pane_ids() {
    for phase in ["blocked", "FAILED", "Error", " blocked "] {
        assert_eq!(
            crate::core::classify_attempt_phase_tone(phase),
            crate::core::SignalTone::Danger
        );
    }
    for phase in ["working", "RUNNING", "executing"] {
        assert_eq!(
            crate::core::classify_attempt_phase_tone(phase),
            crate::core::SignalTone::Warning
        );
    }
    for phase in ["done", "Completed", "SUCCEEDED"] {
        assert_eq!(
            crate::core::classify_attempt_phase_tone(phase),
            crate::core::SignalTone::Success
        );
    }
    for phase in ["starting", "claimed", "unknown", ""] {
        assert_eq!(
            crate::core::classify_attempt_phase_tone(phase),
            crate::core::SignalTone::Info
        );
    }

    assert_eq!(
        crate::core::build_pane_capture_subpath("britton-desktop", "t2p", 40),
        Ok("/machines/britton-desktop/windows/t2p/capture?lines=40".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_ansi_subpath(
            "aspen3",
            "t2p",
            crate::core::DEFAULT_ANSI_CAPTURE_LINES
        ),
        Ok("/machines/aspen3/windows/t2p/capture?lines=500&format=ansi&source=visible".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_ansi_subpath("aspen3", "w1:p1", 120),
        Ok(
            "/machines/aspen3/windows/w1:p1/capture?lines=120&format=ansi&source=visible"
                .to_owned()
        )
    );

    for bad in [
        "",
        "   ",
        "../etc",
        "a/b",
        "t2p?foo=1",
        "t2p#frag",
        "bad\nid",
    ] {
        assert!(crate::core::build_pane_capture_subpath("aspen3", bad, 40).is_err());
        assert!(crate::core::build_pane_capture_ansi_subpath("aspen3", bad, 40).is_err());
        assert!(crate::core::build_pane_capture_ansi_subpath(bad, "t2p", 40).is_err());
    }
}
