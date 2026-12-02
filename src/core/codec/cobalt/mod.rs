//! Claim and work JSON decoding and metadata enrichment.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod gamma;

pub use alpha::{enrich_claim_scopes, parse_claims_json, parse_work_json};
pub use beta::parse_work_meta_and_summary;
pub use gamma::enrich_work_meta_with_fallbacks;
