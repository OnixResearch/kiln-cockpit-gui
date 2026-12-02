//! Grid sizing, transport badge labels, and local `hc attach` command tests.

#[test]
fn grid_size_for_bounds_enforces_min_and_max_bounds() {
    let (cols, rows) = crate::tty::grid_size_for_bounds(iced::Size::new(960.0, 440.0));
    assert!(cols >= 100);
    assert!(rows >= 20);
    assert_eq!(
        crate::tty::grid_size_for_bounds(iced::Size::new(1.0, 1.0)),
        (kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MIN_SIDE)
    );
}

#[test]
fn transport_kind_badge_labels_include_coordinator_stream() {
    assert_eq!(
        crate::tty::HcTransportKind::LivePty.badge_label(),
        "HC LIVE PTY"
    );
    assert_eq!(
        crate::tty::HcTransportKind::CoordinatorStream.badge_label(),
        "COORDINATOR STREAM"
    );
    assert_eq!(
        crate::tty::HcTransportKind::HttpSnapshot.badge_label(),
        "HTTP SNAPSHOT"
    );
}

#[test]
fn local_hc_attach_command_sets_herdr_socket_only_when_configured() {
    let with_sock = crate::tty::bridge::proc::build_local_hc_attach_command(
        std::path::PathBuf::from("/usr/bin/hc"),
        "aspen3:t2p",
        false,
        Some("/run/user/1001/herdr-core/daemon.sock"),
    );
    assert_eq!(
        with_sock.get_env("HERDR_SOCKET"),
        Some(std::ffi::OsStr::new(
            "/run/user/1001/herdr-core/daemon.sock"
        ))
    );
    assert_eq!(
        with_sock.get_env("TERM"),
        Some(std::ffi::OsStr::new("xterm-256color"))
    );

    let without_sock = crate::tty::bridge::proc::build_local_hc_attach_command(
        std::path::PathBuf::from("/usr/bin/hc"),
        "aspen3:t2p",
        true,
        None,
    );
    assert_eq!(without_sock.get_env("HERDR_SOCKET"), None);

    let blank_sock = crate::tty::bridge::proc::build_local_hc_attach_command(
        std::path::PathBuf::from("/usr/bin/hc"),
        "aspen3:t2p",
        true,
        Some("   "),
    );
    assert_eq!(blank_sock.get_env("HERDR_SOCKET"), None);
}
