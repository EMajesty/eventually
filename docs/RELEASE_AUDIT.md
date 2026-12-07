# v0.1.0-alpha release audit

This inventory records demonstrated entry points rather than counting a type,
schema, or command parser as a completed feature. `docs/release_inventory.toml`
is the maintainable machine-readable companion. The audit was started on
2026-12-03 against commit `a52df21` and updated for M016 through the current
worktree. No release or tag is published by this milestone.

## Severity summary

| Severity | Finding | Resolution / release disposition |
|---|---|---|
| P0 | Weighted navigation applied `maximum_jumps` only after unconstrained search, rejecting a valid constrained route | Fixed in M015A by making jump count part of Dijkstra state; exhaustive-shaped regression covers a safer long path and valid short path. |
| P0 | Basket candidates could reuse the same ESI order through overlapping location pairs | Fixed conservatively in M015A: candidates carry consumed order IDs and overlapping candidates are not combined. The basket remains a heuristic. |
| P0 | Discovery estimated the capital cap from the best ask but did not re-check actual multi-level acquisition cost | Fixed in M015A by rejecting any evaluated breakpoint whose executed acquisition exceeds spendable capital; exhaustive regression covers the price-level boundary. |
| P1 | MCP market discovery used only same-system routes while the TUI used the SDE graph | Resolved in M015B: both use the deterministic installed-SDE graph with identical hard jump/high-security constraints and bounded evaluation. |
| P1 | Private blueprint/job and several wallet/asset synchronization paths are typed but not complete ordinary TUI workflows | Alpha limitation; entry points must say partial until live sync and presentation are demonstrated. |
| P1 | Editors for profiles, plans, avoidance/stops, and conversations are inconsistent or command-only | M015B prioritizes executable command/editor workflows; remaining gaps will be explicitly labeled. |
| P2 | Finder lacks several persisted-object providers | Resolved for bookmarks, watchlists, fittings, operation plans and AI sessions in M015B; separate industry-plan persistence remains partial. |
| P2 | Background work has bounded tasks but no unified operation history/cancellation surface | Scheduled for M015B, with bounded completed history. |
| P2 | Clipboard action was advertised but disabled | Resolved in M015B with direct, non-shell `wl-copy`, selected bounded content and actionable fallback. |
| P3 | Advanced charts, Dogma effects, player-structure access, and exhaustive optimizers remain narrow | Acceptable alpha limitations when visibly labeled; no fabricated result is substituted. |
| P1 | `:ai resume <name>` stopped at a session-picker message | Resolved in M016 for persisted records: exact active-character selection, bounded transcript restoration, and native Codex thread resume are implemented. Local-only records, missing/ambiguous names, backend failure, cancellation, and live capability revocation remain explicit acceptance cases; owner-only live verification is pending. |

No unresolved P0 is permitted at the end of M015A. Live ESI, EVE client,
SSO, waypoint, and real Codex checks remain owner-required and are never marked
passed by offline CI.

## Executable surface inventory

| Feature | User entry point | Actual service | Data / authorization | Automated evidence | Live status | Limitation |
|---|---|---|---|---|---|---|
| Modal TUI | `eventually`, Vim keys, leaders | core input → TUI app events | none | core and TUI workflow/render tests | offline verified | `Ctrl+i` can be indistinguishable from Tab |
| Demo | `eventually --demo` | deterministic mock backend and synthetic state | none | TUI/CLI tests | offline verified | always labeled synthetic |
| Doctor | `:doctor`, `eventually doctor` | CLI/TUI readiness checks | local config; optional services | CLI/TUI tests | offline verified | service reachability is point-in-time |
| Public ESI | dashboard, `status`, `:refresh` | bounded ESI client/cache | network | loopback transport tests | live pending | cached ESI is not telemetry |
| SSO/characters | `:login`, `:characters`, `:auth` | auth client + credential abstraction | client ID, explicit scopes | mock callback/JWT/store tests | owner previously verified | secure-file fallback, no keyring backend |
| SDE | `:sde`, `eventually sde` | universe lifecycle/import/query | network for install only | fixture import/recovery tests | live install pending | no bundled full SDE |
| Items/ships/skills/agents | pages, `:item`, `:ship`, `:skill`, `:agent` | offline UniverseDb | installed SDE | universe and TUI tests | offline fixture verified | advanced attribute curation partial |
| Market coverage | `:market coverage/refresh` | ESI paging → atomic SQLite snapshots | public network | ESI/storage/market tests | live pending | player structures excluded unless resolved/access verified |
| Market discovery | `:trade discover`, market page | market execution + SDE route graph | complete cached snapshots | domain/TUI tests | synthetic verified | observed orders can change; basket heuristic |
| Mining | mining page, `:mine` | deterministic mining crate | SDE, cached market, optional character | fixture/reference tests | synthetic verified | narrow Venture/Miner baseline |
| Navigation | navigation page, `:route`, `:nearby` | offline constrained graph | installed SDE; optional cached intel | graph/regression tests | synthetic verified | static stargates only |
| Waypoint | `:waypoint set/append ... confirm` | authenticated ESI write effect | explicit optional waypoint scope | mock request/confirmation tests | live pending | no readback of client route |
| Fittings | fitting page, `:fit`, headless `fit` | EFT parser, persistence, native baseline | SDE; optional fitting scope | parser/validation/storage tests | synthetic verified | no complete Dogma simulator |
| Missions/goals | mission/skills pages, `:mission`, `:goal` | local progression models/storage | per-character local data | persistence/workflow tests | offline verified | user-maintained, not ESI mission state |
| Industry | industry page, `:industry`, headless `industry` | SDE recipe + deterministic industry crate | SDE/market; optional scopes | formula/schedule/storage tests | synthetic verified | ordinary manufacturing only; private sync partial |
| History/log | history page, `:history`, `:log`, `:session` | observations/events/session storage | optional private data | history/storage tests | offline fixture verified | attribution is conservative; unknown cost basis remains unknown |
| Operations | operations page, `:plan`, headless `plan` | planner adapters/scoring/sequencing | supported cached/local engines | planner/storage/TUI tests | synthetic verified | bounded heuristic and partial provider assembly |
| Advisor | advisor, `:ask`, `eventually ask` | Codex subprocess or explicit mock | Codex installation/auth for real backend | fake subprocess/protocol tests | real Codex pending | subprocess sandbox is not a full OS security boundary |
| MCP | `eventually mcp serve/tools` | bounded read-only ToolServer | local data and explicit capabilities | MCP protocol/permission tests | real Codex MCP pending | cached/local by default; no mutation tools |

## Correctness evidence and mechanics

- Security classification uses raw SDE security `>= 0.45` for high security,
  matching CCP's [system-security guide](https://developers.eveonline.com/docs/guides/system-security/).
- ESI requests send a compatibility date. Cache expiry, validators, and
  pagination consistency follow CCP's
  [ESI best practices](https://developers.eveonline.com/docs/services/esi/best-practices/).
  In particular, pages from one snapshot must share cache metadata.
- The regional order endpoint is cached for five minutes and moved to a
  12,000-token endpoint bucket in February 2026; EVENTUALLY uses explicit,
  bounded refreshes rather than continuous all-region polling. See CCP's
  [market-order rate-limit announcement](https://developers.eveonline.com/blog/market-orders-rate-limit-rolls-out-on-february-24-2026).
- Quantity optimization is exact for one supplied acquisition/sale location
  pair under the implemented piecewise-linear immediate-execution model. A
  regression compares the chosen depth breakpoint with every integer quantity
  under minimum volumes, depth, capital, cargo, tax, and fixed hauling cost.
  Basket selection is not exact and is documented as a conservative heuristic.
- Market completeness is a prerequisite for executable discovery. Missing
  pages, stale snapshots, inaccessible structures, missing prices, and unknown
  cost basis are not converted to zero or complete profit.

## Persistence and recovery contract

SQLite migrations run before services are exposed. File databases enable WAL,
foreign keys, a five-second busy timeout, and transactional snapshot activation.
An incomplete market generation never replaces the previous active generation;
SDE activation likewise replaces only a validated temporary database. Migration
or integrity errors are returned to the user: EVENTUALLY does not delete or
recreate a failed database automatically.

Before manual recovery, exit EVENTUALLY and copy the affected files from the
XDG state/data directories, including SQLite `-wal` and `-shm` companions when
present. Run `eventually doctor`, retain the originals, and restore from backup
or report the diagnostic. Credential records are separate, mode `0600` inside a
`0700` directory, and corrupt records now fail visibly instead of disappearing
from the character list.

## Security boundaries

MCP has no arbitrary SQL, filesystem, shell, credential, mutation, market-order,
mission-completion, goal-completion, or waypoint tools. Private tools require an
explicit capability and a character binding. New calls and resumed Codex turns
receive the current capability configuration; persisted messages do not grant
permissions. Tool count, concurrency, duration, and output size are bounded.
Codex receives a minimal invocation configuration, read-only sandbox request,
noninteractive approvals, an isolated working directory, and bounded output.
These are defense-in-depth controls, not a claim that the external process is
fully isolated from the host.
