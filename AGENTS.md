# Contributor instructions

EVENTUALLY is advisory software. Never add gameplay automation, client memory
inspection, automated game input, credential capture, or secret logging.

## Architecture

- eventually-core: domain state, modal input, commands, and configuration.
  It must not depend on Ratatui.
- eventually-ai: backend interface, protocol boundary, and subprocesses.
- eventually-tui: state orchestration and pure rendering.
- eventually-cli: binary composition and headless commands.
- Keep the flow unidirectional: input → action → state/effect → event.
- Rendering performs no I/O. Every async operation reports completion or error.
- Use bounded channels/buffers and make dependencies injectable.
- Keep terminal restoration and child-process cleanup correct on every exit.
- Do not add a future-feature crate until it has implemented functionality.
- Keep breakpoints in eventually-tui/src/layout.rs. Rendering must classify
  actual terminal cells and remain safe for every nonzero width and height.
- TooSmall rendering is presentation-only: never reset state, modes, scroll,
  history, or asynchronous work in response to a resize.
- Codex is the normal default. Mock output requires demo mode, explicit
  configuration, or test injection; never silently fall back to it.

## Required checks

Run before committing:

    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo build --workspace --release
    nix flake check

Live Codex tests are opt-in only. Automated tests use deterministic mocks or a
fake executable and must work without credentials or network access.

## Development

    nix develop
    cargo run -p eventually-cli -- --demo
    cargo test --workspace
    nix run . -- --demo

Keep protocol fixtures raw, including duplicate JSON keys. Parse external data
tolerantly, then convert it to typed events. Do not log prompts, secrets,
environment contents, or authentication material.
