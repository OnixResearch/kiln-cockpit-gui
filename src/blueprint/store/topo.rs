//! Internal graph adjacency map and Kahn cycle-detection topology queries.

impl super::GraphEditorState {
    pub(in crate::blueprint) fn node_adjacency(
        &self,
    ) -> (
        std::collections::BTreeMap<rat_nodegraph::model::NodeId, Vec<rat_nodegraph::model::NodeId>>,
        std::collections::BTreeMap<rat_nodegraph::model::NodeId, Vec<rat_nodegraph::model::NodeId>>,
    ) {
        let mut forward: std::collections::BTreeMap<
            rat_nodegraph::model::NodeId,
            Vec<rat_nodegraph::model::NodeId>,
        > = self.graph.nodes().map(|n| (n.id, Vec::new())).collect();
        let mut reverse: std::collections::BTreeMap<
            rat_nodegraph::model::NodeId,
            Vec<rat_nodegraph::model::NodeId>,
        > = self.graph.nodes().map(|n| (n.id, Vec::new())).collect();
        let cap = super::super::defs::limits::MAX_ADJACENCY_DEGREE;
        for edge in self.graph.edges() {
            if let (Some(src), Some(tgt)) = (
                self.graph.port_owner(edge.source),
                self.graph.port_owner(edge.target),
            ) {
                if let Some(list) = forward.get_mut(&src)
                    && list.len() < cap
                {
                    list.push(tgt);
                }
                if let Some(list) = reverse.get_mut(&tgt)
                    && list.len() < cap
                {
                    list.push(src);
                }
            }
        }
        (forward, reverse)
    }

    pub(in crate::blueprint) fn has_cycle(&self) -> bool {
        let (forward, _) = self.node_adjacency();
        let mut in_degree: std::collections::BTreeMap<rat_nodegraph::model::NodeId, usize> =
            forward.keys().map(|&nid| (nid, 0usize)).collect();
        for targets in forward.values() {
            for &tgt in targets {
                if let Some(deg) = in_degree.get_mut(&tgt) {
                    *deg = deg.saturating_add(1);
                }
            }
        }
        let mut queue: std::collections::VecDeque<rat_nodegraph::model::NodeId> = in_degree
            .iter()
            .filter_map(|(&nid, &deg)| (deg == 0).then_some(nid))
            .collect();
        let mut visited = 0usize;
        let max_steps = forward.len();
        for _ in 0..max_steps {
            let Some(curr) = queue.pop_front() else {
                break;
            };
            visited = visited.saturating_add(1);
            decrement_neighbor_degrees(&forward, curr, &mut in_degree, &mut queue);
        }
        visited < forward.len()
    }
}

fn decrement_neighbor_degrees(
    forward: &std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        Vec<rat_nodegraph::model::NodeId>,
    >,
    curr: rat_nodegraph::model::NodeId,
    in_degree: &mut std::collections::BTreeMap<rat_nodegraph::model::NodeId, usize>,
    queue: &mut std::collections::VecDeque<rat_nodegraph::model::NodeId>,
) {
    let Some(neighbors) = forward.get(&curr) else {
        return;
    };
    for &nxt in neighbors {
        let Some(deg) = in_degree.get_mut(&nxt) else {
            continue;
        };
        *deg = deg.saturating_sub(1);
        if *deg == 0 && queue.len() < forward.len() {
            queue.push_back(nxt);
        }
    }
}
