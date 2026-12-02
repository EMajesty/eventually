# Roadmap

M008 adds character-partitioned local mission records, multiline briefings, manual objectives, SDE agent inspection, deterministic readiness/SP planning, and persistent goals. Knowledge authoring/export, standings-aware agent eligibility, richer structured editors, and automatic goal observation remain incremental work; see `IMPLEMENTATION_STATUS.md`.

- M001: application foundation and Codex advisor.
- M002: public ESI HTTP, persistent caching, scheduling, public data pages,
  routes, and bounded AI context.
- M003: EVE SSO, character telemetry, and bordered focus UI.
- M004: official SDE lifecycle, replaceable static SQLite storage, offline
  entity intelligence, skills, industry data, and universe graph.
- M005: mining intelligence, operational planning, ledger analysis, and
  deterministic upgrade economics.
- M006: market execution, liquidity, bounded trading scans, station analysis,
  watchlists, and heuristic trade baskets (current).
- M007: navigation and geographical intelligence: local constrained routes,
  transparent relative-risk comparisons, multi-stop planning and explicit
  waypoint integration.
- M007B: integration and workflow hardening: truthful implementation audit,
  stable entity navigation, contextual actions, global finder, semantic
  history, operational context and readiness diagnostics.
- M008: mission and progression assistance.
- M009: bounded read-only AI tools, optional local stdio MCP, and persistent
  character-partitioned conversation records.
- M010: historical observations, captain's log, career analytics and expanded
  read-only analytical MCP coverage (current).

M001 through M008 are implemented. Later milestones must preserve the advisory-only
boundary and must not automate gameplay or inspect client memory.
