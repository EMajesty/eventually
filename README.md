# EVENTUALLY

EVENTUALLY is a keyboard-driven, advisory EVE Online operations and
intelligence terminal. M001 provides the standalone Rust TUI foundation,
modal navigation, typed commands, offline demo telemetry, and mock/Codex CLI
advisor backends. It never automates gameplay or inspects the game client.

## Quick start

    nix develop
    cargo run -p eventually-cli -- --demo

Or build and run entirely through Nix:

    nix run . -- --demo

Press Space then a for the advisor, enter :ask Explain mining, and press Enter.
Use :q to exit. Demo mode is offline and labels every synthetic value.

Headless commands do not start the TUI:

    cargo run -p eventually-cli -- ask "Explain mining"
    cargo run -p eventually-cli -- research "Explain current mining mechanics"

The default AI backend is the installed Codex CLI. Copy
[docs/config.example.toml](docs/config.example.toml) to the XDG configuration
location (normally ~/.config/eventually/config.toml) to customize it. No model
is hardcoded; the user's Codex configuration remains the default. EVENTUALLY
does not bundle Codex: the configured executable (codex by default) must be on
the caller's PATH. A missing executable is reported as an error and never
falls back to synthetic output.

Use --demo for offline synthetic telemetry and the deterministic mock advisor,
or explicitly set ai.backend = "mock". Demo mode has precedence over the
configured backend and is always visibly labeled.

## Adaptive terminal layout

The UI classifies actual terminal cells centrally: below 32×20 is TooSmall,
widths 32–59 are Compact, 60–99 Standard, and 100+ Expanded. Height below 20
is always TooSmall. Compact layouts stack essential content; wider layouts
may place compatible panels side by side. The minimum-size screen preserves
all state and active AI requests while waiting for a resize.

## Development

    cargo test --workspace
    cargo build --workspace --release
    nix flake check

See [architecture](docs/ARCHITECTURE.md), [keybindings](docs/KEYBINDINGS.md),
[Codex protocol](docs/CODEX_PROTOCOL.md), and [roadmap](docs/ROADMAP.md).

Licensed under MIT.
