# EVENTUALLY — v0.1.0-alpha

EVENTUALLY is ready for owner-led alpha acceptance testing. Start with the
[quickstart](docs/QUICKSTART.md), use the [manual acceptance matrix](docs/MANUAL_ACCEPTANCE.md)
for live integrations, and check [known limitations](docs/IMPLEMENTATION_STATUS.md)
before treating a workflow as production-ready. This is advisory software: it
does not automate gameplay, inspect the EVE client, or place market orders.

M014 adds explicit indexed regional market snapshots, multi-item discovery,
quantity-aware cross-location arbitrage, shared acquisition quotes, and cached
read-only market MCP tools. See [market intelligence](docs/MARKET_INTELLIGENCE.md).

M013 adds offline ordinary-manufacturing intelligence: SDE blueprint lookup,
multi-run requirements, explicit costs, inventory reservation, recursive
dependencies, make/buy choices, and bounded scheduling. Open it with `Space y`
or `:industry`; see [industry documentation](docs/INDUSTRY.md).

M008 adds local mission assistance and character progression without pretending ESI exposes the NPC mission journal. Use `:mission new`, paste a briefing, then `:mission add <name>`; track objectives manually and use local SDE item, agent, skill, market, and route facts. `:skill plan <target>` and persistent `:goal add <title>` support progression. See [missions](docs/MISSIONS.md), [progression](docs/PROGRESSION.md), and the honest [implementation status](docs/IMPLEMENTATION_STATUS.md).

M010 adds a character-partitioned captain's log, deduplicated historical
observations, conservative career events, and restart-safe activity sessions.
Open it with `Space g` or `:log`; see [history](docs/HISTORY.md) and the
[captain's log guide](docs/CAPTAINS_LOG.md).

EVENTUALLY is a keyboard-driven, advisory EVE Online operations and
intelligence terminal. M007 adds offline SDE-backed constrained routing,
transparent relative-risk comparison, nearby and multi-stop planning, and
optional explicitly confirmed in-game waypoint writes. It never automates
gameplay or inspects the game client.

See [docs/NAVIGATION.md](docs/NAVIGATION.md) for algorithms, risk limitations,
waypoint authorization, and commands.

Start with the [quickstart](docs/QUICKSTART.md) or the [workflow-oriented user guide](docs/USER_GUIDE.md). The
[implementation status audit](docs/IMPLEMENTATION_STATUS.md) distinguishes
working, partial, experimental, unverified and planned behavior.

M011 adds deterministic cross-activity planning. Open Operations with
`Space o`, run `:plan`, or use `eventually plan --duration 90m --priority
profit`. The planner preserves unknown economics and never executes gameplay;
see [operations](docs/OPERATIONS.md).

M012 replaces the fittings placeholder with revisioned fitting profiles,
exact EFT interchange, bounded structural/resource simulation, saved-fitting
ESI models, and read-only fitting MCP services. Open it with `Space f`; see
[fittings](docs/FITTINGS.md) and [simulation coverage](docs/FITTING_SIMULATION.md).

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
    cargo run -p eventually-cli -- doctor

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

Without `--demo`, the dashboard fetches public Tranquility status in the
background. Public requests use a persistent XDG SQLite cache and never block
input or rendering. Useful commands include `:system Jita`, `:intel`,
`:region The Forge`, `:market Tritanium`, `:route Tungna`, `:refresh status`,
and `:cache status`. The system is a manually selected planning context, not
character location. An authenticated location is shown separately.

To enable character data, register your own desktop/native EVE application
with the exact callback `http://localhost:8765/callback`, then set
`auth.client_id` in the configuration. Run `:login`, use `Space c` for
characters, and `:logout confirm` to remove the active credential. See
[authentication](docs/AUTH.md) for scopes and security details. No client
secret is used, real authorization is never required by tests, and private AI
context remains disabled by default.

Headless public checks:

    cargo run -p eventually-cli -- status
    cargo run -p eventually-cli -- system Jita
    cargo run -p eventually-cli -- route Jita Tungna

Static data is an explicit, potentially large download and is never fetched at
startup:

    cargo run -p eventually-cli -- sde check
    cargo run -p eventually-cli -- sde install
    cargo run -p eventually-cli -- item "Rifter"
    cargo run -p eventually-cli -- ship "Venture"
    cargo run -p eventually-cli -- mine ores
    cargo run -p eventually-cli -- mine plan --duration 60m
    cargo run -p eventually-cli -- fit import venture.eft
    cargo run -p eventually-cli -- fit validate venture.eft

In the TUI use `Space u` for SDE management, `Space e` for item intelligence,
and `:item`, `:ship`, `:skill`, or `:agent` to inspect installed data. Static
queries work offline after import. See [SDE](docs/SDE.md) for details.
Mining assumptions, supported mechanics, and limitations are documented in
[Mining intelligence](docs/MINING.md).
Trading formulas, execution semantics, fees, and optimizer limitations are in
[Trading intelligence](docs/TRADING.md).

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
[Codex protocol](docs/CODEX_PROTOCOL.md), [AI sessions](docs/AI.md),
[local MCP tools](docs/MCP.md), and [roadmap](docs/ROADMAP.md).
Public API and freshness behavior is documented in [ESI](docs/ESI.md).
SSO registration and credential handling are documented in [AUTH](docs/AUTH.md).
Static data handling is documented in [SDE](docs/SDE.md).
Troubleshooting and recovery guidance is in [TROUBLESHOOTING](docs/TROUBLESHOOTING.md).

Licensed under MIT.
