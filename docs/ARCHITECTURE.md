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

M001 contains placeholders for unimplemented pages and synthetic data only in
explicit demo mode. ESI, SSO, static universe data, market/mining engines, and
game automation are intentionally absent.
