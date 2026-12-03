//! Fleet decisions, the sealed decision-answer witness, and the urgency-sorted operator inbox.

/// Maximum operator answer size accepted by [`prove_decision_answer`].
pub const MAX_DECISION_ANSWER_BYTES: usize = 4_096;
const MAX_DECISION_ID_BYTES: usize = 128;
const MAX_PARSED_DECISIONS: usize = 512;
const MAX_DECISION_OPTIONS: usize = 16;

mod triage;

pub use triage::{InboxItem, InboxItemKind, InboxUrgency, build_inbox_items};

/// One fleet decision raised by an agent (`GET /v1/decisions`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FleetDecisionRow {
    pub id: String,
    pub attempt_id: Option<String>,
    pub machine: Option<String>,
    pub question: String,
    pub options: Vec<String>,
    pub status: String,
    pub created_ms: Option<u64>,
}

impl FleetDecisionRow {
    /// Neither answered nor closed.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.status.eq_ignore_ascii_case("open")
    }
}

/// Sealed witness that an operator answer passed [`prove_decision_answer`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedDecisionAnswer {
    decision_id: String,
    answer_text: String,
    actor: Option<String>,
}

impl VerifiedDecisionAnswer {
    #[must_use]
    pub fn decision_id(&self) -> &str {
        &self.decision_id
    }

    #[must_use]
    pub fn answer_text(&self) -> &str {
        &self.answer_text
    }

    #[must_use]
    pub fn actor(&self) -> Option<&str> {
        self.actor.as_deref()
    }
}

/// Prove an operator may answer `decision_id` with `text`: connected, non-read-only
/// caller; path-safe decision id; non-empty answer of at most
/// [`MAX_DECISION_ANSWER_BYTES`] bytes.
pub fn prove_decision_answer(
    auth: &crate::core::CallerAuthContext<'_>,
    decision_id: &str,
    text: &str,
) -> Result<VerifiedDecisionAnswer, String> {
    if !auth.connected {
        return Err("Not connected to the Kiln coordinator.".to_owned());
    }
    if auth.role == crate::core::TokenRole::ReadOnly {
        return Err("Read-only callers cannot answer decisions.".to_owned());
    }
    let id = decision_id.trim();
    let is_path_safe = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'));
    if id.is_empty() || id.len() > MAX_DECISION_ID_BYTES || !is_path_safe {
        return Err(format!(
            "Decision ID must be 1..={MAX_DECISION_ID_BYTES} URL-safe characters."
        ));
    }
    let answer = text.trim();
    if answer.is_empty() {
        return Err("Decision answer must not be empty.".to_owned());
    }
    if answer.len() > MAX_DECISION_ANSWER_BYTES {
        return Err(format!(
            "Decision answer exceeds {MAX_DECISION_ANSWER_BYTES} bytes."
        ));
    }
    let principal = auth.principal.trim();
    Ok(VerifiedDecisionAnswer {
        decision_id: id.to_owned(),
        answer_text: answer.to_owned(),
        actor: (!principal.is_empty()).then(|| principal.to_owned()),
    })
}

fn str_field(val: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| val.get(*key).and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn parse_decision(val: &serde_json::Value) -> Option<FleetDecisionRow> {
    let id = str_field(val, &["id", "identity", "decision_id"])?;
    let options = val
        .get("options")
        .and_then(serde_json::Value::as_array)
        .map(|opts| {
            opts.iter()
                .filter_map(serde_json::Value::as_str)
                .take(MAX_DECISION_OPTIONS)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let is_answered = val.get("answer").is_some_and(|a| !a.is_null());
    let is_closed = val.get("closed_ms").is_some_and(|c| !c.is_null());
    let status = str_field(val, &["status", "state"]).map_or_else(
        || match (is_answered, is_closed) {
            (true, _) => "answered".to_owned(),
            (false, true) => "closed".to_owned(),
            (false, false) => "open".to_owned(),
        },
        |s| s.to_ascii_lowercase(),
    );
    Some(FleetDecisionRow {
        id,
        attempt_id: str_field(val, &["attempt_id", "attempt"]),
        machine: str_field(val, &["machine", "host"]),
        question: str_field(val, &["question", "prompt"]).unwrap_or_default(),
        options,
        status,
        created_ms: ["created_ms", "raised_ms"]
            .iter()
            .find_map(|key| val.get(*key).and_then(serde_json::Value::as_u64)),
    })
}

/// Parse `{"decisions":[...]}` or a bare array; malformed rows are skipped.
#[must_use]
pub fn parse_decisions_json(val: &serde_json::Value) -> Vec<FleetDecisionRow> {
    let list = val
        .get("decisions")
        .unwrap_or(val)
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    list.iter()
        .take(MAX_PARSED_DECISIONS)
        .filter_map(parse_decision)
        .collect()
}

/// `("/v1/decisions/{id}/answer", {"text": ...})` for a verified answer.
#[must_use]
pub fn build_answer_decision_request(
    witness: &VerifiedDecisionAnswer,
) -> (String, serde_json::Value) {
    (
        format!("/v1/decisions/{}/answer", witness.decision_id),
        serde_json::json!({ "text": witness.answer_text }),
    )
}
