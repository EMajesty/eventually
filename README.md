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

The default AI backend is the deterministic mock. Copy
[docs/config.example.toml](docs/config.example.toml) to the XDG configuration
location (normally ~/.config/eventually/config.toml) and select backend =
"codex" to use the installed Codex CLI. No model is hardcoded; the user's
Codex configuration remains the default.

## Development

    cargo test --workspace
    cargo build --workspace --release
    nix flake check

See [architecture](docs/ARCHITECTURE.md), [keybindings](docs/KEYBINDINGS.md),
[Codex protocol](docs/CODEX_PROTOCOL.md), and [roadmap](docs/ROADMAP.md).

Licensed under MIT.
