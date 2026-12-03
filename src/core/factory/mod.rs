//! Pure functional core for the multi-pane Tactical Command Deck (`01 COMMAND`).
//!
//! Zero `iced`, I/O, or ambient clocks live here.

mod state;

#[cfg(test)]
mod suite;

pub use state::{
    DECK_CLAIM_LIMIT, DECK_EVENT_LIMIT, DECK_PANE_LIMIT, DECK_WORK_LIMIT, DeckFocus, DeckSummary,
    DeckWorkFilter, EventFeedRow, EventTone, build_event_feed, filter_deck_work,
    resolve_default_focus, summarize_deck, trim_ansi_tail,
};
