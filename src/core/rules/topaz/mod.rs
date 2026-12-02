//! Claim metadata, TTL urgency badges, and claim/session renewal rules.

pub(crate) mod alpha;
pub(crate) mod beta;

pub use alpha::{classify_claim_ttl_badge, parse_claim_meta_json};
pub use beta::{
    build_renew_session_request, format_renew_claim_notice, format_renew_session_notice,
    parse_renew_claim_bumped_fence, parse_renew_session_response_json,
};
