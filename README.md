# Kiln Factory Steering Cockpit (Native `iced` GUI)

Native Rust desktop GUI for monitoring and steering a live Kiln Factory fleet
(`http://127.0.0.1:8095` loopback or `https://kiln.blr.dev`).

## Features

- **Machines & Live Pressure**: Enrolled host census (`britton-desktop`, `aspen3`, …) with live CPU, RAM, and GPU progress gauges, overload indicators, and guarded **Drain / Undrain** controls.
- **Fleet Claims**: Live claim table with guarded **Renew (+30m)** and **Release** actions.
- **Work Queue**: Live ranked & blocked implementation queue from `/v1/work`.
- **Live Herdr Panes + OSC 7501**: Lists active panes across enrolled hosts, captures live pane text on demand, and parses embedded **Rex OSC 7501** (`ESC ] 7501 ; ... ST`) program status reports.
- **Egglog Formal Verifier**: Interactive JSON editor wired to `POST /api/verify/egglog` (workflow equivalence & 4-version semantic merge) with BLAKE3 proof digest display.
- **Safety Ladder**: Enforces Kiln's 30-second snapshot freshness window (`CONTROL_FRESHNESS_MS = 30_000`) and inline two-step confirmation for every state mutation.

## Run

```bash
# Headless smoke test (no display server required)
cargo run -- --once

# Launch native desktop window (Wayland / X11)
nix develop -c cargo run
```
