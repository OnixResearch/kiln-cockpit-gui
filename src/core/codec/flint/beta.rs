//! Offline workflow-equivalence canonicalizer and 4-version semantic-merge verifier.

const MAX_WORKFLOW_NODES: usize = 4_096;
const MAX_WORKFLOW_DEPTH: usize = 64;
const MAX_MERGE_COUNTEREXAMPLES: usize = 4_096;

fn canonicalize_depends_on_array(arr: &[serde_json::Value]) -> serde_json::Value {
    let mut set: Vec<String> = arr
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .collect();
    set.sort();
    set.dedup();
    serde_json::Value::Array(set.into_iter().map(serde_json::Value::String).collect())
}

fn canonicalize_workflow(val: &serde_json::Value) -> serde_json::Value {
    let mut root = val.clone();
    let mut stack: Vec<(&mut serde_json::Value, usize)> = Vec::with_capacity(MAX_WORKFLOW_DEPTH);
    stack.push((&mut root, 0));
    for _ in 0..MAX_WORKFLOW_NODES {
        let Some((node, depth)) = stack.pop() else {
            break;
        };
        if depth >= MAX_WORKFLOW_DEPTH {
            continue;
        }
        let next_depth = depth.saturating_add(1);
        match node {
            serde_json::Value::Object(map) => {
                for (key, child) in map.iter_mut() {
                    if key == "depends_on"
                        && let Some(arr) = child.as_array()
                    {
                        *child = canonicalize_depends_on_array(arr);
                    } else if stack.len() < MAX_WORKFLOW_NODES {
                        stack.push((child, next_depth));
                    }
                }
            }
            serde_json::Value::Array(arr) => {
                for child in arr.iter_mut() {
                    if stack.len() < MAX_WORKFLOW_NODES {
                        stack.push((child, next_depth));
                    }
                }
            }
            _ => {}
        }
    }
    root
}

fn verify_workflow_equivalence(parsed: &serde_json::Value) -> Result<String, String> {
    let old = parsed
        .get("old")
        .ok_or_else(|| "Missing `old` workflow object".to_owned())?;
    let new = parsed
        .get("new")
        .ok_or_else(|| "Missing `new` workflow object".to_owned())?;
    let c_old = canonicalize_workflow(old);
    let c_new = canonicalize_workflow(new);
    let is_equivalent = c_old == c_new;
    let verdict = if is_equivalent {
        "verified"
    } else {
        "counterexample"
    };
    let receipt = serde_json::json!({
        "engine": "local-offline-canonicalizer",
        "mode": "workflow_equivalence",
        "verdict": verdict,
        "equivalent": is_equivalent,
        "non_claim": "Local offline structural/set-invariant equivalence check; use remote POST /api/verify/egglog for full e-graph proof receipts."
    });
    serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
}

fn check_merge_key_conflict(
    key: &str,
    vo: Option<&serde_json::Value>,
    va: Option<&serde_json::Value>,
    vb: Option<&serde_json::Value>,
    vm: Option<&serde_json::Value>,
) -> Option<String> {
    if va != vo && vb != vo && va != vb {
        return Some(format!(
            "key `{key}`: conflicting edits in variant_a and variant_b"
        ));
    }
    if va != vo && vm != va {
        return Some(format!("key `{key}`: variant_a edit dropped in candidate"));
    }
    if vb != vo && vm != vb {
        return Some(format!("key `{key}`: variant_b edit dropped in candidate"));
    }
    if va == vo && vb == vo && vm != vo {
        return Some(format!(
            "key `{key}`: unrequested drift introduced in candidate"
        ));
    }
    None
}

fn verify_semantic_merge(parsed: &serde_json::Value) -> Result<String, String> {
    let base = parsed
        .get("base")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "Missing object `base`".to_owned())?;
    let var_a = parsed
        .get("variant_a")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "Missing object `variant_a`".to_owned())?;
    let var_b = parsed
        .get("variant_b")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "Missing object `variant_b`".to_owned())?;
    let cand = parsed
        .get("candidate")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "Missing object `candidate`".to_owned())?;
    let mut keys = std::collections::BTreeSet::new();
    for map in [base, var_a, var_b, cand] {
        for key in map.keys() {
            if keys.len() >= MAX_MERGE_COUNTEREXAMPLES {
                break;
            }
            keys.insert(key.as_str());
        }
    }
    let mut counterexamples = Vec::with_capacity(keys.len().min(MAX_MERGE_COUNTEREXAMPLES));
    for key in keys {
        if counterexamples.len() >= MAX_MERGE_COUNTEREXAMPLES {
            break;
        }
        if let Some(msg) = check_merge_key_conflict(
            key,
            base.get(key),
            var_a.get(key),
            var_b.get(key),
            cand.get(key),
        ) {
            counterexamples.push(msg);
        }
    }
    let verdict = if counterexamples.is_empty() {
        "verified"
    } else {
        "counterexample"
    };
    let receipt = serde_json::json!({
        "engine": "local-offline-4version-merge",
        "mode": "semantic_merge",
        "verdict": verdict,
        "counterexamples": counterexamples,
    });
    serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
}

/// Pure offline workflow-equivalence & 4-version `(O, A, B, M)` semantic-merge
/// checker so Egglog verification works even when disconnected from `kiln.blr.dev`.
pub fn verify_egglog_offline(payload_json: &str) -> Result<String, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(payload_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let mode = parsed
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            "Missing `mode` (expected workflow_equivalence or semantic_merge)".to_owned()
        })?;
    match mode {
        "workflow_equivalence" => verify_workflow_equivalence(&parsed),
        "semantic_merge" => verify_semantic_merge(&parsed),
        other => Err(format!("Unsupported mode `{other}`")),
    }
}
