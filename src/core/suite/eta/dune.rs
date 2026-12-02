//! Unit tests for connection-scoped window and pane URL builders.

#[test]
fn builds_connection_scoped_urls_for_all_profile() {
    assert_eq!(
        crate::core::build_windows_list_subpath("all").ok(),
        Some("/windows".to_owned())
    );
    assert_eq!(
        crate::core::build_machine_windows_subpath("aspen3", "all").ok(),
        Some("/machines/aspen3/windows".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_subpath_for_connection("aspen3", "t2p", 80, "all").ok(),
        Some("/machines/aspen3/windows/t2p/capture?lines=80".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_ansi_subpath_for_connection("aspen3", "t2p", 200, "all")
            .ok(),
        Some(
            "/machines/aspen3/windows/t2p/capture?lines=200&format=ansi&source=visible".to_owned()
        )
    );
    assert_eq!(
        crate::core::build_pane_stream_subpath_for_connection("aspen3", "t2p", 500, true, "all")
            .ok(),
        Some("/machines/aspen3/windows/t2p/stream?history=500&observe=true".to_owned())
    );
    assert_eq!(
        crate::core::build_window_send_typed_for_connection("aspen3", "t2p", "ls\n", "all")
            .map(|(p, _)| p)
            .ok(),
        Some("/machines/aspen3/windows/t2p/send".to_owned())
    );
    assert_eq!(
        crate::core::build_window_keys_typed_for_connection(
            "aspen3",
            "t2p",
            &["C-c".to_owned()],
            "all",
        )
        .map(|(p, _)| p)
        .ok(),
        Some("/machines/aspen3/windows/t2p/keys".to_owned())
    );
    assert_eq!(
        crate::core::build_window_interrupt_request_for_connection("aspen3", "t2p", "all")
            .map(|(p, _)| p)
            .ok(),
        Some("/machines/aspen3/windows/t2p/interrupt".to_owned())
    );
}

#[test]
fn builds_connection_scoped_urls_for_user_profile() {
    assert_eq!(
        crate::core::build_windows_list_subpath("Alice-Local").ok(),
        Some("/windows?connection=alice-local".to_owned())
    );
    assert_eq!(
        crate::core::build_machine_windows_subpath("aspen3", "alice-local").ok(),
        Some("/machines/aspen3/windows?connection=alice-local".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_subpath_for_connection("aspen3", "t2p", 80, "alice-local")
            .ok(),
        Some("/machines/aspen3/windows/t2p/capture?lines=80&connection=alice-local".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_ansi_subpath_for_connection(
            "aspen3",
            "t2p",
            200,
            "alice-local",
        )
        .ok(),
        Some(
            "/machines/aspen3/windows/t2p/capture?lines=200&format=ansi&source=visible&connection=alice-local"
                .to_owned()
        )
    );
    assert_eq!(
        crate::core::build_pane_stream_subpath_for_connection(
            "aspen3",
            "t2p",
            500,
            false,
            "alice-local",
        )
        .ok(),
        Some(
            "/machines/aspen3/windows/t2p/stream?history=500&observe=false&connection=alice-local"
                .to_owned()
        )
    );
    assert_eq!(
        crate::core::build_window_send_typed_for_connection("aspen3", "t2p", "ls\n", "alice-local")
            .map(|(p, _)| p)
            .ok(),
        Some("/machines/aspen3/windows/t2p/send?connection=alice-local".to_owned())
    );
    assert_eq!(
        crate::core::build_window_keys_typed_for_connection(
            "aspen3",
            "t2p",
            &["Escape".to_owned()],
            "alice-local",
        )
        .map(|(p, _)| p)
        .ok(),
        Some("/machines/aspen3/windows/t2p/keys?connection=alice-local".to_owned())
    );
    assert_eq!(
        crate::core::build_window_interrupt_request_for_connection("aspen3", "t2p", "alice-local")
            .map(|(p, _)| p)
            .ok(),
        Some("/machines/aspen3/windows/t2p/interrupt?connection=alice-local".to_owned())
    );
}

#[test]
fn rejects_invalid_connection_ids_in_scoped_urls() {
    for bad in [
        "../escape",
        "bad/id",
        "bad\\id",
        "bad id",
        "-leading",
        "a..b",
    ] {
        assert!(
            crate::core::build_windows_list_subpath(bad).is_err(),
            "must reject invalid connection id {bad:?}"
        );
        assert!(
            crate::core::build_pane_capture_ansi_subpath_for_connection("aspen3", "t2p", 80, bad)
                .is_err()
        );
        assert!(
            crate::core::build_pane_stream_subpath_for_connection("aspen3", "t2p", 500, true, bad)
                .is_err()
        );
        assert!(
            crate::core::build_window_send_typed_for_connection("aspen3", "t2p", "hi", bad)
                .is_err()
        );
    }
}
