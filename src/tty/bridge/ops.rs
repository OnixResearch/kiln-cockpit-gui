//! Runtime event draining, HTTP snapshot application, resizing, scrolling, and PTY writes.

#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;

impl super::HcRioSession {
    pub(super) fn refresh_grid(&mut self) {
        if let Some(terminal) = &mut self.terminal {
            self.grid = terminal.snapshot();
            self.display_offset = terminal.display_offset();
            self.history_size = terminal.history_size();
        }
    }

    /// Drain pending PTY output chunks into `RioTerminal` and return `true` if the grid changed.
    #[cfg(target_arch = "wasm32")]
    pub fn drain_pty_events(&mut self) -> bool {
        false
    }

    /// Drain pending PTY output chunks into `RioTerminal` and return `true` if the grid changed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn drain_pty_events(&mut self) -> bool {
        let Some(rx) = &self.native.rx else {
            return false;
        };
        let mut is_updated = false;
        let mut closed_msg: Option<Option<String>> = None;
        for _ in 0..crate::tty::model::MAX_PTY_CHUNKS_PER_TICK {
            match rx.try_recv() {
                Ok(crate::tty::model::PtyEvent::Data(bytes)) => {
                    if !bytes.is_empty() {
                        self.bytes_received = self.bytes_received.saturating_add(bytes.len());
                        let lossy = String::from_utf8_lossy(&bytes);
                        if let Some(osc) = crate::core::summarize_pane_osc7501(&lossy) {
                            self.osc_summary = Some(osc);
                        }
                        if let Some(terminal) = &mut self.terminal {
                            terminal.feed(&bytes);
                        }
                        is_updated = true;
                    }
                }
                Ok(crate::tty::model::PtyEvent::Closed(err)) => {
                    closed_msg = Some(err);
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    closed_msg = Some(None);
                    break;
                }
            }
        }
        if let Some(err_opt) = closed_msg {
            return self.handle_stream_closed(err_opt, is_updated);
        }
        if is_updated {
            self.refresh_grid();
        }
        is_updated
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn handle_stream_closed(&mut self, err_opt: Option<String>, is_updated: bool) -> bool {
        let prev_transport = self.transport;
        self.stop_pty();
        if prev_transport == crate::tty::model::HcTransportKind::LivePty
            && self.bytes_received == 0
            && !self.native.has_tried_coordinator_stream
            && self.try_start_coordinator_stream().is_ok()
        {
            if is_updated {
                self.refresh_grid();
            }
            return is_updated;
        }
        self.transport = crate::tty::model::HcTransportKind::HttpSnapshot;
        if self.bytes_received == 0 {
            self.needs_http_fallback = true;
            self.last_error = Some(err_opt.unwrap_or_else(|| {
                if prev_transport == crate::tty::model::HcTransportKind::CoordinatorStream {
                    "coordinator stream closed before output; using HTTP capture".to_owned()
                } else {
                    "hc attach exited before streaming; using HTTP capture".to_owned()
                }
            }));
        } else if let Some(err) = err_opt {
            self.last_error = Some(format!("stream closed: {err}"));
        }
        if is_updated {
            self.refresh_grid();
        }
        is_updated
    }

    /// Apply an HTTP ANSI capture snapshot cleanly into the embedded `RioTerminal`.
    pub fn apply_http_snapshot(&mut self, update: crate::tty::HttpSnapshotUpdate<'_>) {
        if let Some(terminal) = &mut self.terminal {
            let cols = update
                .columns
                .unwrap_or_else(|| terminal.columns())
                .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_COLUMNS);
            let rows = update
                .rows
                .unwrap_or_else(|| terminal.rows())
                .clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_ROWS);
            terminal.reset_and_feed_snapshot(update.text.as_bytes(), cols, rows);
        }
        self.refresh_grid();
        if update.osc_summary.is_some() {
            self.osc_summary = update.osc_summary;
        }
        self.http_truncated = update.is_truncated;
        self.http_format = Some(update.format);
        self.needs_http_fallback = false;
    }

    /// Resize the `RioTerminal` surface (and PTY in Interactive mode on native).
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_COLUMNS);
        let rows = rows.clamp(kiln_rio_terminal::MIN_SIDE, kiln_rio_terminal::MAX_ROWS);
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        if cols == terminal.columns() && rows == terminal.rows() {
            return;
        }
        terminal.resize(cols, rows);
        #[cfg(not(target_arch = "wasm32"))]
        if self.interactive
            && self.transport == crate::tty::model::HcTransportKind::LivePty
            && let Some(master) = &self.native.pty_master
            && master
                .resize(portable_pty::PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .is_err()
        {}
        self.refresh_grid();
    }

    /// Scroll display viewport relative to current offset (`delta > 0` scrolls up).
    pub fn scroll(&mut self, delta: i32) {
        if let Some(terminal) = &mut self.terminal {
            terminal.scroll_display(delta);
        }
        self.refresh_grid();
    }

    /// Jump display viewport back to bottom live output.
    pub fn scroll_to_bottom(&mut self) {
        if let Some(terminal) = &mut self.terminal {
            terminal.scroll_to_bottom();
        }
        self.refresh_grid();
    }

    /// Write raw VT bytes to the live PTY stdin (only in Interactive + LivePty mode).
    #[cfg(target_arch = "wasm32")]
    pub fn write_pty_bytes(&mut self, _bytes: &[u8]) -> Result<(), String> {
        Err("local PTY unavailable in browser; using coordinator HTTP window input".to_owned())
    }

    /// Write raw VT bytes to the live PTY stdin (only in Interactive + LivePty mode).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_pty_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        if !self.interactive {
            return Err("terminal is in OBSERVE mode; switch to INTERACTIVE to type".to_owned());
        }
        if self.display_offset > 0 {
            self.scroll_to_bottom();
        }
        let Some(writer) = self.native.pty_writer.as_mut() else {
            return Err("no active PTY writer".to_owned());
        };
        writer
            .write_all(bytes)
            .map_err(|err| format!("PTY write: {err}"))?;
        writer.flush().map_err(|err| format!("PTY flush: {err}"))?;
        Ok(())
    }
}
