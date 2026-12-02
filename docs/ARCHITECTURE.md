# Architecture

## M013 industry boundary

`eventually-industry` is a pure ordinary-manufacturing domain crate. It accepts
verified SDE recipes and explicit facility/financial inputs and performs no
HTTP, SQLite, TUI, or AI work. Universe owns recipes, ESI owns blueprint/job
transport, storage owns private persistence, and MCP is a bounded read-only
adapter.

## M012 fitting boundary

`eventually-fitting` owns stable-ID profiles, exact EFT interchange, structural
validation, simulation contracts, the bounded native baseline, and decimal
valuation. Storage persists character-partitioned revisions. ESI may import
saved fittings with explicit read scope; these are never the active ship.
TUI, CLI and MCP reuse the same domain/storage paths. Full Dogma remains
outside native coverage and the verified mining calculator owns Venture yield.

## M011 planner boundary

`eventually-planner` owns typed hard constraints, feasibility reasons,
missing-value-aware objective normalization, Pareto dominance and bounded
operation sequencing. It accepts candidate facts produced by mining, market,
navigation, mission/progression and history services; it contains no HTTP,
SQLite, Ratatui or engine-specific calculation. Character-partitioned saved
plans store a serialized proposal and timestamps separately from observations.

Unknown income is `None`, never zero. Scores divide by only the weights for
known comparable dimensions and expose that comparable weight. The scheduler
uses a stable greedy order, does not recycle capital or uncertain proceeds,
and does not claim global optimality. MCP uses this same service and cannot
save plans or start activities.

## M010 historical boundary

`eventually-history` owns pure UTC models, conservative change derivation,
session duration, daily buckets, and irregular-sample summaries. SQLite stores
raw observations, derived events, activity sessions, and manual notes in
separate tables. Private rows carry character identity; identical source
observations are ignored transactionally. Existing ESI responses feed history
after normal synchronization, so collection does not add polling.

MCP history and navigation tools use the same storage and deterministic graph
services as the application. They return bounded aggregates/samples with
coverage warnings and cannot mutate application or game state.

## M009 AI service boundary

`eventually-mcp` is a read-only stdio facade over existing storage and universe
queries. It owns protocol validation, capability gates, concurrency/call/time/
result budgets, and provenance envelopes; it does not reimplement domain math
or start an unbounded ESI scheduler. The CLI composes the same XDG databases
and active-character credential reference used by the TUI.

Codex receives the MCP subprocess definition through per-invocation config.
The subprocess has protocol-only stdout, while stderr carries diagnostics.
Private tools are opt-in and character-bound. Conversation metadata lives in
ordinary application SQLite, separate from credentials and HTTP cache payloads.

## Mission and progression boundary

`eventually-progression` contains deterministic mission validation, provenance, readiness, skill-point planning, and goal models. It has no HTTP, SQLite, AI, or Ratatui dependency. `eventually-storage` persists character-partitioned missions, objectives, sources, knowledge summaries, goals, dependencies, and agent bookmarks transactionally. The TUI owns editing and asynchronous orchestration; official facts are resolved through `eventually-universe` and existing market/navigation engines.

User briefing text crosses the AI boundary only after an explicit request and is delimited as untrusted quoted data. Generated interpretation never becomes a persistent objective without review. Ordinary mission state is never inferred from ESI.

EVENTUALLY uses a unidirectional design:

    Input → typed Action → AppState update → asynchronous Effect
                          ↑                    │
                          └──── typed Event ───┘

eventually-core owns domain state, modal input, commands, navigation history,
and validated configuration. It has no Ratatui dependency. eventually-ai owns
the tolerant external protocol boundary and interchangeable asynchronous
backends. eventually-tui coordinates effects and renders state without I/O.
eventually-cli composes the binary and implements headless commands.

eventually-navigation is a pure deterministic domain crate for graph
validation, hard constraints, shortest/weighted search, transparent relative
risk components, bounded traversal and multi-stop planning. It depends on
neither HTTP, SQLite, Ratatui nor AI. Universe supplies graph records, storage
persists observations and user state, ESI isolates waypoint effects, and the
TUI coordinates them through typed events.

Cross-view navigation uses stable `EntityRef` values and a shared operational
context. Semantic history snapshots page, focused panel, selection, scroll and
context; refresh and resize are not history events. Global finder queries local
SDE indexes asynchronously with bounded results and ignores obsolete query
generations. Character location and planning origin are separate fields.

eventually-universe owns current SDE manifest discovery, bounded streaming
JSONL import, schema-versioned static storage, local search, typed entity and
industry queries, skill traversal, and the stargate graph. Its replaceable
SQLite file is distinct from dynamic ESI cache and credentials. Imports build
and validate a temporary sibling before atomic activation, so readers keep the
last known-good release on cancellation or failure. It does not depend on
Ratatui or application state and never loads the full database into memory.

eventually-mining is a pure domain layer over typed SDE, ESI, character, and
manual inputs. Decimal money and explicit volume/time/percentage wrappers make
ore valuation, supported yield mechanics, session planning, processing
comparisons, ledger aggregation, and upgrade payback deterministic and usable
without the TUI, network, storage, or AI.

eventually-market is the pure trading domain layer. It reuses M005 decimal unit
types and owns quantity-aware two-sided execution, fee-aware finance, liquidity
statistics, snapshot coverage contracts, multi-location discovery, shared
acquisition quotes, and route-compatible basket heuristics. SQLite activates
one complete generation per region transactionally; ESI and TUI are adapters.
It has no HTTP, SQLite, application-state, AI, or Ratatui dependency.

eventually-auth owns discovery, PKCE/state generation, the one-shot loopback
callback, token exchange, cryptographic JWT verification, refresh
single-flight, and credential-store interfaces. Secrets never enter core
state. The explicit secure-file implementation is separate from the ordinary
SQLite cache. Private ESI responses are partitioned by character and granted
authorization context; redirects are disabled on authenticated transports.

eventually-esi owns typed external HTTP models and the public protocol
boundary. Its reusable client applies compatibility headers, timeouts,
bounded concurrency, per-key coalescing, cache-aware conditional requests,
pagination, throttling, and retry policy. Static universe/type records use
official SDE HTTP after retirement from current ESI. eventually-storage owns
embedded SQLx migrations and SQLite persistence. Core remains independent of
HTTP, SQL, and Ratatui.

Public effects run as Tokio tasks and report typed events through a bounded
channel. Rendering only reads `PublicDataState`, so resize events do not
restart requests. Per-resource locks plus fresh-cache checks prevent refresh
storms. The cache retains one current response per request, not history.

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

M003 adds asynchronous SSO and character effects. Shared titled panel blocks
integrate borders, padding, freshness/activity titles, and focus styling in all
layout classes. Resizing changes arrangement only; semantic panel focus and
authorization tasks remain intact. Private AI context is opt-in and excludes
credentials by construction. M004 adds an independent SDE effect/event path;
its progress updates do not reset page focus or block ESI and AI work. Static
context is bounded and explicitly labeled. M005 adds mining effects through a
bounded event channel; ranking and market requests never run in rendering and
resize does not restart them. M006 trading scans use explicit cancellation and
bounded type-filtered pagination; watchlists are ordinary persistent state and
contain no credentials. Game automation remains intentionally absent.
