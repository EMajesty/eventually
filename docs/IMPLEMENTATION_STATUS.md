# Implementation status audit

Release target: `v0.1.0-alpha` · acceptance baseline: `48552f0` · audited
2026-12-05. Live checks below remain owner-required; fixture and loopback tests
do not upgrade a live integration to passed.

## M014 market intelligence

| Area | Status | Evidence / limitation |
|---|---|---|
| Snapshot storage | Implemented | Atomic active generations, indexed orders, coverage/page/consistency metadata, previous generation retained on failure. |
| ESI snapshot acquisition | Implemented | Explicit bounded X-Pages retrieval, cache-generation consistency checks, existing expiry/validator/retry/dedup scheduler. |
| Multi-item discovery | Implemented | Cached multi-type books, depth-breakpoint quantity optimization, capital/cargo/tax/route constraints, cross-region domain coverage. |
| Location access | Partial | NPC stations resolve through SDE; unresolved/player structures are conservatively excluded. Authorized structure discovery is incomplete. |
| Basket optimization | Experimental | Route-compatible deterministic density heuristic; not globally optimal or a general multi-stop solver. |
| Shared acquisition | Implemented | Multi-location and cheapest complete single-station quotes with explicit missing quantities. |
| TUI / MCP | Implemented | Coverage/refresh/discovery/acquisition TUI paths and nine cached/local read-only tools. MCP intentionally performs no live refresh. |
| Cross-engine adapters | Partial | Shared quote/discovery contracts are executable for mining/industry/fitting/planner callers; not every legacy screen has replaced its presentation path. |

## M013 industry

| Area | Status | Evidence / limitation |
|---|---|---|
| Blueprint recipes | Implemented | Offline SDE search, reverse lookup, stable IDs, batches, materials and time. |
| Manufacturing math | Implemented | Whole-job rounding, ME/TE bounds, explicit modifiers, reference tests. |
| Finance/inventory | Implemented | Explicit fee terms, opportunity costs, reservation without reuse. |
| Dependencies/scheduling | Experimental | Bounded cycle-safe expansion, make/buy and earliest-finish heuristic; not globally optimal. |
| Private blueprints/jobs | Partial | Typed scoped ESI paths and private schema exist; full TUI synchronization is incomplete. |
| Industry workspace | Partial | Adaptive bordered inspection/command surface; full editor and charts are incomplete. |
| MCP | Implemented | Six executable read-only tools; no mutations. |
| Advanced activities | Planned | Research, copying, invention and reactions are intentionally unsupported. |

## M008 mission assistance and progression

| Area | Status | Evidence / limitation |
|---|---|---|
| Local mission records/objectives | Implemented | Transactional SQLite persistence, per-character isolation, manual completion/archive, confirmed deletion. |
| Multiline briefing paste/import | Implemented | Bracketed paste and bounded 1 MiB UTF-8 file import; current editor saves new records, while in-place structured editing is partial. |
| Mission knowledge | Partial | Provenance/source schema and explicit research exist; curated knowledge authoring and export UI are incomplete. |
| Agent browser | Partial | SDE search/detail and entity navigation work; nearby listing, division labels, bookmarks UI, and standings accessibility are incomplete. |
| Readiness and skill planning | Partial | Deterministic models, official SP formula, recursive SDE prerequisites, and trained-skill comparison exist; richer target-plan TUI and exact training time are intentionally unavailable without attributes. |
| Personal goals | Experimental | Persistent manual goals and completion work; typed automatic progress observers and dependency editor remain partial. |
| AI mission context | Implemented | Explicit-only, bounded, private-context gated, and briefing text delimited as untrusted data; extraction is not auto-persisted. |
| Cross-engine workflow | Partial | Stable entity references/finder and existing item/market/route commands provide navigation; mission-specific one-keystroke contextual actions are incomplete. |

Audited against the repository and automated tests on 2026-12-02. Labels mean:

- **Implemented**: reachable behavior executes end to end with deterministic coverage.
- **Partial**: useful behavior exists, but an advertised workflow or data dimension is incomplete.
- **Experimental**: deterministic implementation exists but gameplay validation or breadth is deliberately narrow.
- **Unverified**: live service/game behavior has not been exercised by this audit.
- **Planned**: placeholder only; no fabricated data is displayed.

The presence of a command enum, domain type, or panel is not considered completion.

## Foundation and integration

| Area | Status | Evidence and limitations |
|---|---|---|
| Modal input, commands, adaptive layout, minimum-size recovery | Implemented | Tested input transitions and 1×1 through expanded rendering; Ctrl+i may arrive as Tab in some terminals, so Ctrl+o plus command/page navigation is the reliable alternative. |
| Semantic view history | Implemented | M007B snapshots page, panel, selection, scroll and operational context; refresh/resize does not add entries. Page-specific free-text sort/filter state is still owned by individual views. |
| Stable entity references and cross-view actions | Partial | Items, ships, skills, systems, regions, stations and agents have typed stable-ID references. Context actions cover the common system/item paths; market opportunities, profiles and saved-route references exist but not every list emits one yet. |
| Contextual menu (`Space Space`) | Implemented | Actions are derived from selected entity; copy uses Wayland `wl-copy` with an actionable fallback. Waypoints remain outside the menu and retain typed confirmation. |
| Global finder (`Space /`) | Implemented | Pages, indexed SDE entities, missions, goals, bookmarks, watchlists, fittings, operation plans and AI sessions are searched locally and asynchronously, bounded to 50. Obsolete generations are ignored. Separate industry-plan persistence remains partial. |
| Operational context | Partial | Separates character location, planning origin, selected entity/item, destination, budget and cargo. Visible dashboard labels distinguish actual location from planning location. Not all legacy subviews consume every field yet. |
| Background operations | Partial | Existing bounded channels keep AI, ESI, SDE, mining, trading and routing responsive; dashboard/doctor expose active requests and states. There is not yet a unified historical operations queue with per-operation cancellation. |
| First-run doctor | Implemented | `:doctor [auth|esi|sde|ai]` and `eventually doctor [scope]` provide redacted remediation. Live ESI reachability can degrade cleanly to cached/static workflows. |

## Data and feature milestones

| Area | Status | Evidence and limitations |
|---|---|---|
| Codex advisor and mock backend | Partial | Real Codex is default, mock is explicit, JSONL parsing/cancellation/timeout covered. TUI session selection/resume now restores bounded local history, passes the stored Codex thread when available, partitions by active character, and refuses ambiguity or missing backend identity. Rename/archive/delete controls and live owner verification remain incomplete. |
| Local MCP tools | Experimental | Stdio initialization/discovery/calls, schemas, budgets, deterministic engines, and cached M014 market discovery/acquisition tools work. MCP live market refresh remains intentionally unavailable; real Codex MCP use is opt-in and owner verification is pending. |
| Historical analytics and captain's log | Partial | Character-partitioned deduplicated observations, conservative derived events, manual notes, restart-safe activity sessions, adaptive history page, headless reads, and bounded history MCP tools work. Detailed journal classification, asset/cost-basis accounting, interactive charts, and rich note editing remain incomplete. |
| Operations planner | Experimental | Pure typed constraints, explicit feasibility, missing-value-aware scoring, Pareto marking, bounded sequencing, character-isolated saved-plan storage, adaptive workspace, headless analysis, and read-only MCP services work. Mining plans and supplied executable trades can be adapted without duplicating their math; automatic candidate assembly from every TUI workspace, full trade discovery, rich saved-plan management UI, and historically calibrated exploration income remain partial. |
| Public ESI cache/scheduler | Partial | Persistent cache, stale fallback, conditional validation, retries, pagination helpers and deduplication exist. Endpoint-group rate budgeting and a general priority queue are not complete. |
| EVE SSO and private telemetry | Partial | PKCE, verified JWTs, refresh, credential isolation and core character telemetry work. Keyring backend is explicitly unavailable; wallet journal/transaction/assets are modeled but detailed TUI browsing remains partial. Real SSO was previously owner-verified, not repeated in CI. |
| SDE lifecycle and static queries | Implemented | Explicit download/import, atomic replacement, offline search, graph, skills and industry records. Advanced item attribute curation and market-group browsing are partial. |
| Dashboard | Partial | Server, character, ship, actual/planning location, wallet, route, mining-plan, scan count and freshness appear. Recent activity aggregation and collapsible panels remain limited. |
| Mining | Experimental | Venture + Miner I/II deterministic baseline, ore ranking, session planning, processing comparison, ledger and upgrades exist. The model excludes mining critical successes, stochastic unit rounding, drones, implants, residue and unrestricted dogma effects; these exclusions are displayed. Candidate location text is not a live resource detector. |
| Trading | Experimental | Quantity-aware execution, indexed snapshot coverage, multi-item/cross-region domain discovery, SDE routes, and route-compatible heuristic baskets exist. Player structures and exhaustive basket optimality remain unsupported; broker/standing/facility values require explicit assumptions. |
| Navigation | Partial | Offline constrained routes, corrected security classes, activity history/risk, nearby discovery, multi-stop algorithms, bookmarks and confirmed waypoint writes exist. The TUI exposes route/nearby/bookmark workflows; avoidance-list and stop-list command UX is not fully exposed. Routes cover static stargates only. |
| Fittings | Experimental | Revisioned character-partitioned profiles, exact EFT parsing/export, structural validation, bounded native resource simulation, decimal valuation primitives, adaptive workspace, saved-fit ESI models, and private read-only MCP listing/inspection exist. Interactive editing, complete SDE Dogma adaptation, station acquisition orchestration, and advanced combat/capacitor simulation remain partial; no active fit is inferred. |
| Missions | Partial | M008 local records, briefings, objectives, SDE agents, readiness, and goals are functional and character-partitioned. Curated knowledge authoring, standings-aware eligibility, and richer editing remain incomplete. |

## Correctness review

- **Corrected in M007B:** high security begins at raw SDE security `0.45`, because normal one-decimal gameplay rounding displays it as `0.5`. The former `0.5` raw cutoff incorrectly rejected some high-security systems. Regression tests cover `0.449999`, `0.45`, tiny positive values and zero. Source: [official system-security guide](https://developers.eveonline.com/docs/guides/system-security/).
- Mining lasers were changed to four-times-faster cycles with proportionally adjusted cycle yield, retaining yield over time. The current supported baseline uses 15-second Miner cycles and explicitly excludes expected critical-success yield and stochastic rounding. Source: [Catalyst expansion notes](https://www.eveonline.com/news/view/catalyst-expansion-notes). The Venture role bonus (100%) and Mining Frigate bonus (5% per level) multiply once; the Mining skill bonus multiplies once. Module amounts remain a narrow verified fixture and must be checked against the installed SDE before broadening support.
- Mining hold is a dedicated profile field and is never substituted for general trade cargo. Trade cargo remains a manual general-purpose assumption.
- Ore valuation uses per-unit SDE volume. Reprocessing truncates to whole official portions; compression comparisons require an explicit SDE relationship and facility access.
- Market execution consumes multiple orders in price order, enforces remaining quantity/minimum volume/range/accessibility, reports partial fills and weighted price, and records consumed order IDs. Basket selection never mixes route keys. It is a greedy heuristic and does not claim global optimality.
- Sales tax is charged on gross sale proceeds. Broker fees apply only when the scenario creates a sell order; immediate execution does not silently add one. Current skill/standing/facility-specific fees are manual when unavailable.
- Route hauling is charged once per configured jump. Travel time is an explicit seconds-per-jump estimate, not exact flight time. Missing intelligence adds a visible configurable penalty; stale data adds a separate penalty and zero activity is not labeled safe.

## Known command and UI gaps

The following documented ambitions remain partial: authorized structure market access, exhaustive multi-stop baskets, saved fitting/profile editors, detailed asset and wallet-history browsers, rich market-group navigation, navigation avoidance/stop editors, and a unified cancellable operations history. Clipboard integration is Wayland-first and intentionally falls back to terminal selection rather than assuming OSC 52 support.
