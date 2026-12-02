//! Live topology, slug hygiene, and Lattice/Cairn traceability validation.

impl super::store::GraphEditorState {
    /// Compute live topology, completeness, and domain traceability diagnostics.
    #[must_use]
    pub fn validate(&self) -> Vec<super::defs::records::GraphDiagnostic> {
        let cap = self
            .graph
            .node_count()
            .saturating_mul(2)
            .clamp(4, super::defs::limits::MAX_DIAGNOSTICS);
        let mut diags = Vec::with_capacity(cap);
        let node_ids = self.graph.node_ids();

        if node_ids.is_empty() {
            diags.push(super::defs::records::GraphDiagnostic {
                severity: super::defs::records::DiagnosticSeverity::Warning,
                code: "graph.empty",
                node_id: None,
                message: "Graph has no nodes yet.".to_owned(),
            });
            return diags;
        }

        if self.has_cycle() {
            diags.push(super::defs::records::GraphDiagnostic {
                severity: super::defs::records::DiagnosticSeverity::Error,
                code: "graph.cycle",
                node_id: None,
                message: "Graph contains a directed cycle (DAG invariant violated).".to_owned(),
            });
        }

        let domain_diags = match self.domain {
            super::defs::modes::EditorDomain::Lattice => self.validate_lattice(),
            super::defs::modes::EditorDomain::Cairn => self.validate_cairn_traceability(),
        };
        for diag in self
            .check_slug_diagnostics()
            .into_iter()
            .chain(self.check_disconnected_nodes(&node_ids))
            .chain(domain_diags)
        {
            if diags.len() >= super::defs::limits::MAX_DIAGNOSTICS {
                break;
            }
            diags.push(diag);
        }
        diags
    }

    fn check_slug_diagnostics(&self) -> Vec<super::defs::records::GraphDiagnostic> {
        let cap = self
            .meta
            .len()
            .saturating_mul(2)
            .min(super::defs::limits::MAX_DIAGNOSTICS);
        let mut diags = Vec::with_capacity(cap);
        let mut slug_owners: std::collections::BTreeMap<&str, Vec<rat_nodegraph::model::NodeId>> =
            std::collections::BTreeMap::new();

        for (&nid, meta) in &self.meta {
            let trimmed = meta.slug.trim();
            if trimmed.is_empty() {
                if diags.len() < cap {
                    diags.push(super::defs::records::GraphDiagnostic {
                        severity: super::defs::records::DiagnosticSeverity::Error,
                        code: "node.empty_id",
                        node_id: Some(nid),
                        message: format!("Node {nid} has an empty deterministic ID."),
                    });
                }
                continue;
            }
            if !super::geom::is_valid_node_slug(trimmed) && diags.len() < cap {
                diags.push(super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Error,
                    code: "node.invalid_id",
                    node_id: Some(nid),
                    message: format!(
                        "Node ID '{trimmed}' must contain only ASCII letters, digits, '-', '_', or '.'."
                    ),
                });
            }
            if slug_owners.len() < self.meta.len() || slug_owners.contains_key(trimmed) {
                let entry = slug_owners
                    .entry(trimmed)
                    .or_insert_with(|| Vec::with_capacity(2));
                if entry.len() < self.meta.len() {
                    entry.push(nid);
                }
            }
        }

        for (slug, owners) in slug_owners {
            if owners.len() <= 1 {
                continue;
            }
            for &nid in &owners {
                if diags.len() < cap {
                    diags.push(super::defs::records::GraphDiagnostic {
                        severity: super::defs::records::DiagnosticSeverity::Error,
                        code: "node.duplicate_id",
                        node_id: Some(nid),
                        message: format!("Duplicate node ID '{slug}'."),
                    });
                }
            }
        }
        diags
    }

    fn check_disconnected_nodes(
        &self,
        node_ids: &[rat_nodegraph::model::NodeId],
    ) -> Vec<super::defs::records::GraphDiagnostic> {
        if node_ids.len() <= 1 {
            return Vec::new();
        }
        let cap = node_ids.len().min(super::defs::limits::MAX_DIAGNOSTICS);
        let mut diags = Vec::with_capacity(cap);
        for &nid in node_ids {
            if !self.graph.edges_for_node(nid).is_empty() {
                continue;
            }
            let label = self.graph.node(nid).map_or("node", |n| n.label.as_str());
            if diags.len() < cap {
                diags.push(super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Warning,
                    code: "node.disconnected",
                    node_id: Some(nid),
                    message: format!("'{label}' has no incoming or outgoing edges."),
                });
            }
        }
        diags
    }

    fn validate_lattice(&self) -> Vec<super::defs::records::GraphDiagnostic> {
        let cap = self
            .graph
            .node_count()
            .saturating_mul(2)
            .min(super::defs::limits::MAX_DIAGNOSTICS);
        let mut diags = Vec::with_capacity(cap);
        for node in self.graph.nodes() {
            let Some(meta) = self.meta.get(&node.id) else {
                continue;
            };
            let super::defs::pkg::EditorNodeKind::Lattice(kind) = meta.kind else {
                continue;
            };
            if kind.requires_command() && meta.detail.trim().is_empty() && diags.len() < cap {
                diags.push(super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Error,
                    code: "lattice.missing_command",
                    node_id: Some(node.id),
                    message: format!(
                        "{} step '{}' is missing a command/spec.",
                        kind.label(),
                        node.label
                    ),
                });
            }
            if kind.requires_command() && meta.timeout_ms == 0 && diags.len() < cap {
                diags.push(super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Warning,
                    code: "lattice.zero_timeout",
                    node_id: Some(node.id),
                    message: format!("Step '{}' has timeout_ms = 0.", node.label),
                });
            }
        }
        diags
    }

    fn validate_cairn_traceability(&self) -> Vec<super::defs::records::GraphDiagnostic> {
        let (forward, reverse) = self.node_adjacency();
        let cap = self
            .graph
            .node_count()
            .saturating_mul(2)
            .min(super::defs::limits::MAX_DIAGNOSTICS);
        let mut diags = Vec::with_capacity(cap);

        for node in self.graph.nodes() {
            let Some(meta) = self.meta.get(&node.id) else {
                continue;
            };
            if meta.detail.trim().is_empty() && diags.len() < cap {
                diags.push(super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Warning,
                    code: "cairn.empty_detail",
                    node_id: Some(node.id),
                    message: format!("'{}' has an empty specification body.", node.label),
                });
            }
            if let Some(trace_diag) =
                self.check_cairn_node_traceability(node, meta, &forward, &reverse)
                && diags.len() < cap
            {
                diags.push(trace_diag);
            }
        }
        diags
    }

    fn check_cairn_node_traceability(
        &self,
        node: &rat_nodegraph::model::Node,
        meta: &super::defs::records::NodeMeta,
        forward: &std::collections::BTreeMap<
            rat_nodegraph::model::NodeId,
            Vec<rat_nodegraph::model::NodeId>,
        >,
        reverse: &std::collections::BTreeMap<
            rat_nodegraph::model::NodeId,
            Vec<rat_nodegraph::model::NodeId>,
        >,
    ) -> Option<super::defs::records::GraphDiagnostic> {
        let super::defs::pkg::EditorNodeKind::Cairn(kind) = meta.kind else {
            return None;
        };
        match kind {
            super::defs::pkg::CairnNodeKind::Task => {
                let ancestors = super::geom::reachable_from(node.id, reverse);
                let has_upstream_spec = ancestors.iter().any(|aid| {
                    matches!(
                        self.meta.get(aid).map(|m| m.kind),
                        Some(super::defs::pkg::EditorNodeKind::Cairn(
                            super::defs::pkg::CairnNodeKind::SpecReq
                        ))
                    )
                });
                (!has_upstream_spec).then(|| super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Error,
                    code: "cairn.orphan_task",
                    node_id: Some(node.id),
                    message: format!("Orphan task '{}' has no upstream SpecReq.", node.label),
                })
            }
            super::defs::pkg::CairnNodeKind::SpecReq => {
                let descendants = super::geom::reachable_from(node.id, forward);
                let has_verify_gate = descendants.iter().any(|did| {
                    matches!(
                        self.meta.get(did).map(|m| m.kind),
                        Some(super::defs::pkg::EditorNodeKind::Cairn(
                            super::defs::pkg::CairnNodeKind::VerifyGate
                        ))
                    )
                });
                (!has_verify_gate).then(|| super::defs::records::GraphDiagnostic {
                    severity: super::defs::records::DiagnosticSeverity::Error,
                    code: "cairn.unverified_spec",
                    node_id: Some(node.id),
                    message: format!("SpecReq '{}' has no downstream VerifyGate.", node.label),
                })
            }
            super::defs::pkg::CairnNodeKind::Proposal
            | super::defs::pkg::CairnNodeKind::Design
            | super::defs::pkg::CairnNodeKind::VerifyGate
            | super::defs::pkg::CairnNodeKind::Evidence => None,
        }
    }
}
