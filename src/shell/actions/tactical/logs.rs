//! Structured Slurm log viewer model and handlers: search, section collapse, line-range
//! selection, virtualized windowing, and range / permalink copy.

/// Parsed log of the inspected Slurm job for the active stdout/stderr stream.
pub struct LogDocument {
    pub(crate) job_id: String,
    pub(crate) sections: Vec<crate::core::upgrade::LogSection>,
    pub(crate) lines: Vec<crate::core::upgrade::LogLineView>,
}

impl LogDocument {
    /// Half-open `[start, end)` slice of `visible` filtered lines for window `offset`
    /// (`LOG_TAIL_OFFSET` pins the last window).
    #[must_use]
    pub(crate) fn window_bounds(visible: usize, offset: usize) -> (usize, usize) {
        let window = super::panel::LOG_WINDOW_LINES;
        let last_start = visible.saturating_sub(window);
        let start = offset.min(last_start);
        (start, start.saturating_add(window).min(visible))
    }
}

impl crate::shell::CockpitApp {
    /// Parse the inspected job's log (bounded to `MAX_LOG_LINES` most recent lines).
    #[must_use]
    pub(crate) fn log_document(&self) -> Option<LogDocument> {
        let detail = self.slurm_job_detail.as_ref()?;
        let raw = crate::core::format_slurm_job_log_text(detail, self.slurm_log_stream);
        let (sections, lines) =
            crate::core::upgrade::parse_structured_log(&raw, super::panel::MAX_LOG_LINES);
        let job_id = self
            .slurm_selected_job_id
            .clone()
            .unwrap_or_else(|| detail.job.external_ref.clone());
        Some(LogDocument {
            job_id,
            sections,
            lines,
        })
    }

    fn visible_log_count(&self) -> usize {
        self.log_document().map_or(0, |doc| {
            crate::core::upgrade::filter_log_lines(
                &doc.lines,
                &self.hud.log_collapsed,
                &self.hud.log_search,
            )
            .len()
        })
    }

    pub(super) fn on_log_search(&mut self, query: String) -> iced::Task<crate::shell::Message> {
        self.hud.log_search = query;
        self.hud.log_page_offset = 0;
        iced::Task::none()
    }

    pub(super) fn on_log_toggle_section(&mut self, id: u32) -> iced::Task<crate::shell::Message> {
        if !self.hud.log_collapsed.remove(&id) {
            let _inserted = self.hud.log_collapsed.insert(id);
        }
        iced::Task::none()
    }

    /// First click selects one line and arms a range anchor; a second click on another
    /// line extends to `Lstart-end`; clicking the lone selected line again clears it.
    pub(super) fn on_log_select_line(&mut self, line: u32) -> iced::Task<crate::shell::Message> {
        match (self.hud.log_anchor, self.hud.log_range) {
            (Some(anchor), _) if anchor == line => {
                self.hud.log_anchor = None;
                self.hud.log_range = None;
            }
            (Some(anchor), _) => {
                self.hud.log_anchor = None;
                self.hud.log_range = Some((anchor.min(line), anchor.max(line)));
            }
            (None, _) => {
                self.hud.log_anchor = Some(line);
                self.hud.log_range = Some((line, line));
            }
        }
        iced::Task::none()
    }

    pub(super) fn on_log_copy_range(&mut self) -> iced::Task<crate::shell::Message> {
        let (Some(doc), Some((start, end))) = (self.log_document(), self.hud.log_range) else {
            self.notice = Some("Select log lines (click a line number) to copy a range.".to_owned());
            return iced::Task::none();
        };
        let body = crate::core::upgrade::extract_line_range(&doc.lines, start, end);
        let label = if start == end {
            format!("L{start}")
        } else {
            format!("L{start}-{end}")
        };
        self.copy_to_clipboard(&label, body)
    }

    pub(super) fn on_log_copy_permalink(&mut self) -> iced::Task<crate::shell::Message> {
        let Some(job) = self.slurm_selected_job_id.clone() else {
            self.notice = Some("Select a Slurm job first to copy a log permalink.".to_owned());
            return iced::Task::none();
        };
        let hash = crate::core::upgrade::format_log_permalink(&job, self.hud.log_range);
        let link = format!("{}/{hash}", self.url);
        self.copy_to_clipboard(&hash, link)
    }

    pub(super) fn on_log_scroll(&mut self, step: i32) -> iced::Task<crate::shell::Message> {
        let window = super::panel::LOG_WINDOW_LINES;
        let visible = self.visible_log_count();
        let (current, _) = LogDocument::window_bounds(visible, self.hud.log_page_offset);
        self.hud.log_page_offset = match step {
            i32::MIN => 0,
            i32::MAX => super::panel::LOG_TAIL_OFFSET,
            delta if delta < 0 => current.saturating_sub(window),
            _ => current.saturating_add(window),
        };
        iced::Task::none()
    }
}
