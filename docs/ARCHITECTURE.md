# Architecture

EVENTUALLY uses a unidirectional design:

    Input → typed Action → AppState update → asynchronous Effect
                          ↑                    │
                          └──── typed Event ───┘

eventually-core owns domain state, modal input, commands, navigation history,
and validated configuration. It has no Ratatui dependency. eventually-ai owns
the tolerant external protocol boundary and interchangeable asynchronous
backends. eventually-tui coordinates effects and renders state without I/O.
eventually-cli composes the binary and implements headless commands.

## Adaptive layout contract

eventually-tui/src/layout.rs is the only source of global breakpoints.
LayoutClass classifies real terminal cell width and height independently of
application state:

- TooSmall: width below 32 or height below 20.
- Compact: width 32–59.
- Standard: width 60–99.
- Expanded: width 100 or greater.

TooSmall replaces normal rendering with a resize diagnostic, including
abbreviated variants for extremely small terminals. Rendering remains pure,
so repeated resizes preserve the current page, modal buffer, selection,
scroll, history, and active effects. Compact pages stack shared widgets.
Standard and Expanded pages may arrange those same widgets horizontally;
Expanded is also the future integration point for an optional advisor beside
the active workspace.

Channels, histories, JSONL lines, stderr, and retained assistant output are
bounded. Backends are injected behind AiBackend, making workflow tests
deterministic. Each AI request reports completion or an explicit cancellation,
timeout, subprocess, or protocol error.

The terminal guard restores raw mode and the alternate screen on ordinary
returns and unwinding. Codex children use kill-on-drop and are explicitly
killed and reaped for cancellation and timeout. Rendering happens only after
input, resize, or an active-request polling tick; the idle UI does not animate.

Configuration follows XDG config/cache/state locations. Configuration values
cover the theme, start page, leader, key overrides, backend and executable,
optional model/reasoning overrides, timeout, web-search preference, and output
limits. Normal-mode key overrides use textual sequences and a documented set
of typed actions; conflicts are rejected deterministically at startup.

Codex is the default backend for both TUI and headless commands. Composition
selects one injected backend before either path branches: --demo explicitly
overrides configuration with mock, otherwise ai.backend is authoritative.
The Nix package does not contain Codex and does not replace PATH; nix run
inherits the caller's runtime PATH. Missing executables are explicit failures,
never a reason to synthesize a mock answer. The advisor displays the selected
backend.

M001 contains placeholders for unimplemented pages and synthetic data only in
explicit demo mode. ESI, SSO, static universe data, market/mining engines, and
game automation are intentionally absent.
