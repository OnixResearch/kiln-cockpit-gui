//! ETag cache, whoami RBAC permissions, bulk windows decoding, and SSE stream parsing.

pub(crate) mod alpha;
pub(crate) mod beta;
pub(crate) mod gamma;

#[cfg(test)]
pub use alpha::MAX_ETAG_CACHE_ENTRIES;
pub use alpha::{
    CallerPermissions, DEFAULT_STREAM_HISTORY_LINES, EtagCache, FetchOutcome, format_whoami_badge,
    parse_whoami_json,
};
#[cfg(test)]
pub use beta::build_pane_stream_subpath;
pub use beta::parse_bulk_windows_json;
#[cfg(test)]
pub use gamma::decode_base64_standard;
pub use gamma::{CoordinatorStreamEvent, parse_coordinator_stream_event};
