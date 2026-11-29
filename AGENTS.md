# Agent Notes — kiln-cockpit-gui

Standalone native Rust `iced` desktop GUI Steering Cockpit for Kiln Factory.

## Architecture

- **Pure functional core** (`src/core.rs`): snapshot parsing (`/v1/*` and `/api/fleet/*`),
  `CONTROL_FRESHNESS_MS` (30s) fail-closed mutation safety guard, live filtering,
  pending confirmation state transitions, and pure **Rex OSC 7501** parser &
  `ProgramStatusStore` for extracting agent status from captured Herdr panes.
  Zero I/O, zero `iced` coupling; fully unit-tested without starting external services.
- **Thin HTTP client shell** (`src/client.rs`): bounded `ureq` calls against local
  `http://127.0.0.1:8095` or `https://kiln.blr.dev` (plus `POST /api/verify/egglog`).
- **Thin `iced` GUI shell** (`src/main.rs`): Elm-style `update`/`view`/`subscription`
  with NASA-1975 Instrument Light & Mission Control Dark themes, `tiny-skia` software
  rendering (works on Wayland & X11 with zero GPU driver fragility), and `--once`
  headless smoke mode.

## Rules

- `#![forbid(unsafe_code)]`; deny `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`.
- Use `jj` for VCS. Do not push without an explicit request.
