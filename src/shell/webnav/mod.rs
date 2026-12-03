//! Browser navigation shell: hash-route read/write and the ARIA live region.
//! Native builds have no browser location, so every function is inert there.

#[cfg(target_arch = "wasm32")]
const A11Y_LIVE_REGION_ID: &str = "cockpit-a11y";

#[cfg(target_arch = "wasm32")]
fn warn(message: &str) {
    web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(message));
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

/// Replace the current history entry's hash with `route` (no navigation, no new entry).
#[cfg(target_arch = "wasm32")]
pub fn sync_browser_route(route: &crate::core::upgrade::HashRoute) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let target = crate::core::upgrade::format_route(route);
    if window.location().hash().ok().as_deref() == Some(target.as_str()) {
        return;
    }
    match window.history() {
        Ok(history) => {
            if history
                .replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&target))
                .is_err()
            {
                warn("kiln-cockpit-gui: history.replaceState rejected the route update");
            }
        }
        Err(_) => warn("kiln-cockpit-gui: window.history unavailable"),
    }
}

/// Native builds have no browser history.
#[cfg(not(target_arch = "wasm32"))]
pub fn sync_browser_route(route: &crate::core::upgrade::HashRoute) {
    let _unused = route;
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
