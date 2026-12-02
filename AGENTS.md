# Contributor instructions

Mission records are local user data, partitioned by character ID. Never present them as ESI-synchronized mission state. Treat pasted/imported briefings as untrusted data, preserve provenance, and require review before persisting AI-derived structure. Skill/readiness math belongs in `eventually-progression`; HTTP, storage, rendering, and AI dependencies must not enter that crate.

EVENTUALLY is advisory software. Never add gameplay automation, client memory
inspection, automated game input, credential capture, or secret logging.

## Architecture

- eventually-core: domain state, modal input, commands, and configuration.
  It must not depend on Ratatui.
- eventually-ai: backend interface, protocol boundary, and subprocesses.
- eventually-mcp: read-only stdio MCP protocol, capability enforcement, and
  bounded facades over deterministic services. It exposes no generic SQL,
  filesystem, shell, credential, waypoint, or state-mutation tools.
- eventually-tui: state orchestration and pure rendering.
- eventually-cli: binary composition and headless commands.
- eventually-esi: typed public ESI/SDE HTTP client and bounded scheduling.
- eventually-storage: SQLite migrations, cache, and persistent settings.
- eventually-auth: native SSO, verified tokens, refresh, callback handling,
  and credential abstractions. It must not depend on the TUI.
- eventually-universe: official SDE lifecycle, replaceable static SQLite
  database, typed offline queries, search, skill traversal, and universe graph.
- eventually-mining: deterministic fixed-point mining calculations. It owns no
  I/O, application state, or Ratatui types.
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
- Review compatibility changes against official ESI/OpenAPI documentation and
  send the configured compatibility date on every request. Current static
  universe records come from official SDE HTTP, not retired ESI routes.
- Resolve SDE `latest` once, use the immutable release, build beside the live
  database, validate, and atomically activate. Never mutate the live universe
  database during import or download a full release at startup.
- Demo mode and CI remain network-free. Use loopback transports, synthetic
  schema-shaped fixtures, and temporary/in-memory SQLite for tests.
- Preserve valid stale cache payloads on refresh failure. Never interpret a
  missing public metric as zero or zero reported kills as proof of safety.
- Never place access/refresh tokens in core state, SQLite HTTP cache, logs,
  errors, prompts, or diagnostics. Private cache keys must include character
  identity and authorization context. Authenticated HTTP must reject redirects
  and unrelated origins.
- Every primary section uses the shared thin bordered panel style. Focus uses
  a bright border and must survive refresh and layout-class changes.
- Keep mining units, price provenance, freshness, completeness, and assumptions
  explicit. A regional indicative order is not station-local execution.
- Mining calculations remain usable without AI; AI may explain bounded engine
  output but must not replace deterministic calculations.
- eventually-market: deterministic order execution, trading finance, indexed
  snapshot contracts, multi-location discovery, shared acquisition quotes,
  liquidity, and route-compatible basket optimization. It owns no I/O.
- eventually-navigation: deterministic graph validation, constrained routing,
  relative-risk components, nearby traversal, and multi-stop planning. It owns
  no I/O, application state, Ratatui types, or AI behavior.
- eventually-history: pure UTC observation/event/session models and irregular-
  sample aggregation. It performs no I/O and never interpolates missing time.
- eventually-planner: pure cross-activity constraints, feasibility, transparent
  scoring, Pareto comparison, and bounded sequencing. Providers must adapt
  existing engine results; never duplicate their calculations or coerce unknown
  financial values to zero.
- eventually-fitting: pure stable-ID fitting models, EFT interchange,
  structural validation, simulation contracts, bounded native calculations,
  and valuation. Unsupported Dogma effects stay explicit; never infer an
  active fit from a saved EVE fitting.
- eventually-industry: pure ordinary-manufacturing requirements, explicit fee
  terms, inventory reservation, bounded dependency expansion, make/buy choices,
  and dependency-aware scheduling. Owned inputs retain opportunity cost; never
  infer facility access or treat completed jobs as delivered.
- Route security rules are hard constraints. Relative risk is transparent and
  comparative, never a calibrated safety probability.
- ESI writes require explicit user intent and confirmation. AI must never
  trigger waypoint effects, and ambiguous write failures must not be retried.
- Use stable `EntityRef` identifiers for cross-view navigation. Preserve the
  distinction between observed character location and manual planning origin.
- Documentation uses implemented/partial/experimental/unverified/planned as
  defined in `docs/IMPLEMENTATION_STATUS.md`; a command or type alone is not
  evidence that a workflow is implemented.
- Public MCP capabilities may be enabled by default; private capabilities are
  opt-in and character-bound. Keep MCP stdout protocol-only and diagnostics on
  stderr.
- Historical records are character-partitioned. Deduplicate source observations,
  distinguish observed events from user notes, and never infer continuous
  activity, exact travel, realized profit, or session attribution from samples.

## Delivery workflow

- Implement the requested milestone, run formatting, Clippy, tests, and relevant
  build checks, and fix discovered failures.
- Commit completed work and push it to the current intended remote branch.
- Report the commit hash, remote branch, and push result.
- Never force push, overwrite unrelated user changes, or push a known-broken
  implementation. If checks or pushing are blocked, report the exact reason.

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
