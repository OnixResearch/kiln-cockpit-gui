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

## Engineering & Code-Quality Invariants

- **Move bug classes to compile-time errors**: Whenever fixing a runtime bug caused by a silent fallback (`sentinel_fallback`), wildcard catch-all (`_ =>`), implicit placeholder default (`explicit_defaults`), ignored `Result` / `#[must_use]` return value (`ignored_result`), unbounded buffer/collection growth (`unbounded_collection_growth`), stringly-typed dispatch, or swapped primitive arguments (`ambiguous_params`, `numeric_units`), encode the invariant in the type system so the bug class cannot compile again (exhaustive `match` over typed enums without silent wildcards, `const` invariant assertions, `#[must_use]` on fallible APIs, domain newtypes, explicit constructors, and bounded capacities).
- **Never paper over safety lints with suppressions**: Do not add new `#[allow(...)]` suppressions for bug-class lints (`catch_all_on_enum`, `foreign_enum_catch_all`, `state_machine_exhaustiveness`, `sentinel_fallback`, `ignored_result`, `unbounded_collection_growth`, `explicit_defaults`, `no_unwrap`, `no_panic`, `unchecked_narrowing`, `raw_arithmetic_overflow`). When touching a file with legacy suppressions, burn them down by fixing the root cause; once a lint reaches zero across a workspace, add it to the repo's CI / Octet forbidden-suppression ban list with a negative self-test.
- **Extract toward hexagonal / FCIS & share pure cores**: Whenever fixing a bug or editing a file, look for pure domain logic, state transitions, wire/data facts, or policies that can be extracted into a framework-free Functional Core behind explicit hexagonal ports/adapters (checked with Vein structural seams and Octet `core_source_scopes`). Share pure cores across components (e.g., server & client) instead of duplicating wire constants or rules, and keep the base runtime a composable engine with domain features built as plugins over engine ports.
- **Ratchet structural & concurrency bounds downward**: Treat schedule/concurrency ceilings (exclusive systems, sync barriers), structural seam ceilings (Vein), and file-size god-module boundaries as one-way ratchets — never raise a ceiling to work around a feature; instead convert to typed/parallel boundaries or decompose into cohesive submodules and tighten the ceiling constant when lowered.
- **Determinism at the core, effects at the shell**: Keep wall-clock time (`ambient_clock`), randomness (`ambient_random`), environment variables (`ambient_env`), and I/O at the imperative shell behind explicit ports/resources so pure cores remain deterministic and unit-testable without mocks, sockets, or GPUs.
