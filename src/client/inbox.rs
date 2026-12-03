//! Operator decision answers (`POST /v1/decisions/{id}/answer`).

/// Answer an open fleet decision using a sealed [`crate::core::upgrade::VerifiedDecisionAnswer`].
pub async fn answer_decision(
    base_url: &str,
    witness: &crate::core::upgrade::VerifiedDecisionAnswer,
) -> Result<crate::client::MutationOutcome, crate::client::MutationError> {
    let (path, body) = crate::core::upgrade::build_answer_decision_request(witness);
    let subpath = path.strip_prefix("/v1").unwrap_or(&path);
    let url = crate::client::base::endpoint_url(base_url, subpath);
    crate::client::wire::post_json(base_url, &url, &body).await?;
    let by = witness
        .actor()
        .map_or_else(String::new, |actor| format!(" as {actor}"));
    Ok(crate::client::MutationOutcome::text(format!(
        "Answered decision {}{by}.",
        crate::core::abbreviate_id(witness.decision_id(), 12),
    )))
}
