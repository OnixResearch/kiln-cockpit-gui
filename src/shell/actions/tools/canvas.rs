//! Visual node-graph editor interaction, metadata, export, and JSON import handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_editor_add_node(
        &mut self,
        kind: crate::blueprint::EditorNodeKind,
    ) -> iced::Task<crate::shell::Message> {
        let title = format!(
            "{} {}",
            kind.label(),
            self.graph_editor.graph().node_count() + 1
        );
        self.graph_editor
            .add_node(kind, title, kind.default_detail());
        iced::Task::none()
    }

    pub(crate) fn on_editor_focus_diagnostic(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
    ) -> iced::Task<crate::shell::Message> {
        self.graph_editor.focus_and_center_node(
            node_id,
            crate::views::editor::DEFAULT_FIT_WIDTH,
            crate::views::editor::DEFAULT_FIT_HEIGHT,
        );
        iced::Task::none()
    }

    pub(crate) fn on_editor_begin_drag(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        x: i32,
        y: i32,
    ) -> iced::Task<crate::shell::Message> {
        self.graph_editor.select_node(node_id, false);
        self.graph_editor.push_undo_checkpoint();
        let _ok = self.graph_editor.move_node_live(node_id, x, y).is_ok();
        iced::Task::none()
    }

    pub(crate) fn on_editor_drag(
        &mut self,
        node_id: rat_nodegraph::model::NodeId,
        x: i32,
        y: i32,
    ) -> iced::Task<crate::shell::Message> {
        let _ok = self.graph_editor.move_node_live(node_id, x, y).is_ok();
        iced::Task::none()
    }

    pub(crate) fn on_editor_start_wiring(
        &mut self,
        port_id: rat_nodegraph::model::PortId,
    ) -> iced::Task<crate::shell::Message> {
        let _ok = self.graph_editor.start_wiring(port_id).is_ok();
        iced::Task::none()
    }

    pub(crate) fn on_editor_commit_wiring(
        &mut self,
        port_id: rat_nodegraph::model::PortId,
    ) -> iced::Task<crate::shell::Message> {
        let _ok = self.graph_editor.commit_wiring(port_id).is_ok();
        iced::Task::none()
    }

    pub(crate) fn on_editor_disconnect_edge(
        &mut self,
        edge_id: crate::blueprint::EdgeId,
    ) -> iced::Task<crate::shell::Message> {
        let _ok = self.graph_editor.disconnect_edge(edge_id).is_ok();
        iced::Task::none()
    }

    pub(crate) fn on_editor_snap_selected(&mut self) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node()
            && self.graph_editor.snap_node_to_grid(nid).is_err()
        {}
        iced::Task::none()
    }

    pub(crate) fn on_editor_title_changed(
        &mut self,
        title: String,
    ) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node() {
            let detail = self
                .graph_editor
                .meta(nid)
                .map_or_else(String::new, |m| m.detail.clone());
            if self
                .graph_editor
                .update_node_properties(nid, title, detail)
                .is_err()
            {}
        }
        iced::Task::none()
    }

    pub(crate) fn on_editor_detail_changed(
        &mut self,
        detail: String,
    ) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node() {
            let label = self
                .graph_editor
                .graph()
                .node(nid)
                .map_or_else(String::new, |n| n.label.clone());
            if self
                .graph_editor
                .update_node_properties(nid, label, detail)
                .is_err()
            {}
        }
        iced::Task::none()
    }

    pub(crate) fn on_editor_slug_changed(
        &mut self,
        slug: String,
    ) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node()
            && let Some(meta) = self.graph_editor.meta(nid).cloned()
            && self
                .graph_editor
                .update_node_metadata(nid, slug, meta.profile, meta.timeout_ms)
                .is_err()
        {}
        iced::Task::none()
    }

    pub(crate) fn on_editor_profile_changed(
        &mut self,
        profile: String,
    ) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node()
            && let Some(meta) = self.graph_editor.meta(nid).cloned()
            && self
                .graph_editor
                .update_node_metadata(nid, meta.slug, profile, meta.timeout_ms)
                .is_err()
        {}
        iced::Task::none()
    }

    pub(crate) fn on_editor_timeout_changed(
        &mut self,
        raw: String,
    ) -> iced::Task<crate::shell::Message> {
        if let Some(nid) = self.graph_editor.selected_node()
            && let Some(meta) = self.graph_editor.meta(nid).cloned()
        {
            let trimmed = raw.trim();
            let parsed = if trimmed.is_empty() {
                Some(0u64)
            } else {
                trimmed.parse::<u64>().ok()
            };
            if let Some(ms) = parsed
                && self
                    .graph_editor
                    .update_node_metadata(nid, meta.slug, meta.profile, ms)
                    .is_err()
            {}
        }
        iced::Task::none()
    }

    pub(crate) fn on_editor_load_cairn_project(
        &mut self,
        repo: String,
    ) -> iced::Task<crate::shell::Message> {
        let summary = crate::blueprint::CairnProjectSummary::from_cockpit_snapshot(
            &repo,
            &self.snapshot.projects,
            &self.snapshot.cairn_changes,
            self.cairn_detail.as_ref(),
        );
        self.graph_editor.load_cairn_project_into(&summary);
        self.graph_editor.fit_to_viewport(
            crate::views::editor::DEFAULT_FIT_WIDTH,
            crate::views::editor::DEFAULT_FIT_HEIGHT,
        );
        iced::Task::none()
    }

    pub(crate) fn on_editor_copy_export(&mut self) -> iced::Task<crate::shell::Message> {
        let active_fmt = self
            .graph_editor
            .export_format
            .normalize_for_domain(self.graph_editor.domain);
        self.graph_editor.export_format = active_fmt;
        let content = self.graph_editor.render_export_preview();
        let msg = format!(
            "Copied {} export ({} bytes) to clipboard.",
            active_fmt.label(),
            content.len()
        );
        self.graph_editor.last_status = Some(msg.clone());
        self.notice = Some(msg);
        iced::clipboard::write(content)
    }

    pub(crate) fn on_editor_save_export(&mut self) -> iced::Task<crate::shell::Message> {
        let active_fmt = self
            .graph_editor
            .export_format
            .normalize_for_domain(self.graph_editor.domain);
        self.graph_editor.export_format = active_fmt;
        let content = self.graph_editor.render_export_preview();
        #[cfg(target_arch = "wasm32")]
        {
            let msg = format!(
                "Browser mode: local file export is unavailable; use Copy Export ({} bytes ready).",
                content.len()
            );
            self.graph_editor.last_status = Some(msg.clone());
            self.notice = Some(msg);
            iced::Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let env = crate::boot::current_env();
            let xdg = env.and_then(|e| e.xdg_state_home.as_deref());
            let home = env.and_then(|e| e.home.as_deref());
            let Some(path) = crate::blueprint::resolve_export_file_path(
                xdg,
                home,
                &self.graph_editor.workflow_name,
                active_fmt,
            ) else {
                self.notice = Some("Cannot resolve export directory ($HOME unset).".to_owned());
                return iced::Task::none();
            };
            if let Some(parent) = path.parent()
                && let Err(err) = std::fs::create_dir_all(parent)
            {
                self.notice = Some(format!("Failed to create export dir: {err}"));
                return iced::Task::none();
            }
            match std::fs::write(&path, &content) {
                Ok(()) => {
                    let msg = format!("Saved export to {}", path.display());
                    self.graph_editor.last_status = Some(msg.clone());
                    self.notice = Some(msg);
                }
                Err(err) => {
                    self.notice = Some(format!("Failed to write export: {err}"));
                }
            }
            iced::Task::none()
        }
    }

    pub(crate) fn on_editor_apply_import_json(&mut self) -> iced::Task<crate::shell::Message> {
        let raw = self.editor_import_draft.trim();
        let imported = match self.graph_editor.domain {
            crate::blueprint::EditorDomain::Lattice => {
                crate::blueprint::GraphEditorState::import_lattice_json(raw)
            }
            crate::blueprint::EditorDomain::Cairn => {
                crate::blueprint::GraphEditorState::import_cairn_json(raw)
            }
        };
        match imported {
            Ok(next) => {
                self.graph_editor.replace_from_imported(next);
                self.graph_editor.fit_to_viewport(
                    crate::views::editor::DEFAULT_FIT_WIDTH,
                    crate::views::editor::DEFAULT_FIT_HEIGHT,
                );
                self.editor_import_open = false;
                self.editor_import_draft.clear();
                self.notice = Some("Imported graph JSON successfully.".to_owned());
            }
            Err(err) => {
                self.graph_editor.last_error = Some(err.clone());
                self.notice = Some(format!("Import failed: {err}"));
            }
        }
        iced::Task::none()
    }
}
