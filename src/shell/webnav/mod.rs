//! Browser navigation shell: hash-route read/write and the ARIA live region.
//! Native builds have no browser location, so every function is inert there.

#[cfg(target_arch = "wasm32")]
const A11Y_LIVE_REGION_ID: &str = "cockpit-a11y";

#[cfg(target_arch = "wasm32")]
fn warn(message: &str) {
    web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(message));
}

/// Parse a browser hash string into a [`crate::core::upgrade::HashRoute`].
/// An empty hash (`""`, `"#"`) resolves to the default Factory view so browser Back
/// to the bare origin restores the root tab cleanly.
#[must_use]
pub fn resolve_browser_hash_route(raw: &str) -> Option<crate::core::upgrade::HashRoute> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "#" {
        return Some(crate::core::upgrade::HashRoute::for_tab(
            crate::core::CockpitTab::Factory,
        ));
    }
    crate::core::upgrade::parse_route(trimmed)
}

/// Parse `window.location.hash` into the initial [`crate::core::upgrade::HashRoute`].
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn read_initial_browser_route() -> Option<crate::core::upgrade::HashRoute> {
    let hash = web_sys::window()?.location().hash().ok()?;
    crate::core::upgrade::parse_route(&hash)
}

/// Native builds have no browser location.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn read_initial_browser_route() -> Option<crate::core::upgrade::HashRoute> {
    None
}

/// Update the browser hash to `route`. When `push_entry` is `true`, appends a history
/// entry (`history.pushState`) so browser Back/Forward navigates between tabs; otherwise
/// replaces the current entry (`history.replaceState`). No-op if the hash already matches.
#[cfg(target_arch = "wasm32")]
pub fn sync_browser_route_with_mode(route: &crate::core::upgrade::HashRoute, push_entry: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let target = crate::core::upgrade::format_route(route);
    if window.location().hash().ok().as_deref() == Some(target.as_str()) {
        return;
    }
    match window.history() {
        Ok(history) => {
            let result = if push_entry {
                history
                    .push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&target))
                    .or_else(|_| {
                        history.replace_state_with_url(
                            &wasm_bindgen::JsValue::NULL,
                            "",
                            Some(&target),
                        )
                    })
            } else {
                history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&target))
            };
            if result.is_err() {
                warn("kiln-cockpit-gui: history state update rejected the route update");
            }
        }
        Err(_) => warn("kiln-cockpit-gui: window.history unavailable"),
    }
}

/// Native builds have no browser history.
#[cfg(not(target_arch = "wasm32"))]
pub fn sync_browser_route_with_mode(route: &crate::core::upgrade::HashRoute, push_entry: bool) {
    let _unused = (route, push_entry);
}

/// Replace the current history entry's hash with `route` (no navigation, no new entry).
pub fn sync_browser_route(route: &crate::core::upgrade::HashRoute) {
    sync_browser_route_with_mode(route, false);
}

/// Subscribe to browser `"hashchange"` and `"popstate"` events so external hash edits
/// (`window.location.hash = "#/claims"`) and Back/Forward buttons switch tabs cleanly.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn browser_route_subscription() -> iced::Subscription<crate::shell::Message> {
    iced::Subscription::run(browser_hash_stream)
}

/// Native builds have no browser location events.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn browser_route_subscription() -> iced::Subscription<crate::shell::Message> {
    iced::Subscription::none()
}

#[cfg(target_arch = "wasm32")]
fn browser_hash_stream() -> impl iced::futures::Stream<Item = crate::shell::Message> {
    iced::stream::channel(16, |output| async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let mut tx = output;
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            let Some(win) = web_sys::window() else {
                return;
            };
            let Ok(hash) = win.location().hash() else {
                return;
            };
            if let Some(route) = resolve_browser_hash_route(&hash) {
                let _ = tx.try_send(crate::shell::Message::Ui(
                    crate::shell::UiMsg::ApplyRoute(route),
                ));
            }
        });
        let listener: &js_sys::Function = wasm_bindgen::JsCast::unchecked_ref(cb.as_ref());
        if window
            .add_event_listener_with_callback("hashchange", listener)
            .is_err()
        {
            warn("kiln-cockpit-gui: failed to attach hashchange listener");
        }
        if window
            .add_event_listener_with_callback("popstate", listener)
            .is_err()
        {
            warn("kiln-cockpit-gui: failed to attach popstate listener");
        }
        std::future::pending::<()>().await;
        let _keep_alive = cb;
    })
}

/// Announce `summary` through the visually hidden `#cockpit-a11y` polite live region.
#[cfg(target_arch = "wasm32")]
pub fn update_a11y_live_region(summary: &str) {
    let Some(region) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(A11Y_LIVE_REGION_ID))
    else {
        return;
    };
    if region.text_content().as_deref() != Some(summary) {
        region.set_text_content(Some(summary));
    }
}

/// Native builds expose accessibility through the platform toolkit instead.
#[cfg(not(target_arch = "wasm32"))]
pub fn update_a11y_live_region(summary: &str) {
    let _unused = summary;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_browser_hash_route_parses_tabs_and_bare_origin() {
        assert_eq!(
            resolve_browser_hash_route("#/claims").map(|r| r.tab),
            Some(crate::core::CockpitTab::Claims)
        );
        assert_eq!(
            resolve_browser_hash_route("#/cairn").map(|r| r.tab),
            Some(crate::core::CockpitTab::Cairn)
        );
        assert_eq!(
            resolve_browser_hash_route("").map(|r| r.tab),
            Some(crate::core::CockpitTab::Factory)
        );
        assert_eq!(
            resolve_browser_hash_route("#").map(|r| r.tab),
            Some(crate::core::CockpitTab::Factory)
        );
        assert_eq!(resolve_browser_hash_route("#/nonexistent-route-xyz"), None);
    }
}
