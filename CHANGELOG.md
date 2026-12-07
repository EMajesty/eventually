# Changelog

## [0.1.0-alpha] - 2026-12-05

The first acceptance-testing release of EVENTUALLY. This is advisory software:
it does not automate gameplay, inspect the EVE client, or place market orders.

### Included

- Offline official SDE installation, search, skill traversal, routing, mining,
  fitting validation, and ordinary-manufacturing calculations.
- Character authorization with PKCE, bounded public/private ESI cache paths,
  character-partitioned persistence, history, and restart-safe local records.
- Explicit regional market snapshots, quantity-aware multi-item discovery,
  acquisition quotes, and a conservative route-compatible basket heuristic.
- Read-only local MCP tools with bounded calls and opt-in,
  character-bound private capabilities.
- Codex as the default AI backend, explicit demo/mock mode, bounded subprocess
  execution, and persistent conversation records.
- Adaptive terminal rendering, narrow-terminal recovery, actionable doctor
  diagnostics, and release acceptance documentation.

### Known alpha limitations

- Live SSO, production SDE download, market refresh, real Codex/MCP use, and
  waypoint writes require owner-run acceptance; CI uses deterministic fixtures.
- Player-structure markets, complete wallet/assets presentation, advanced Dogma
  simulation, and advanced mining mechanics are partial or unsupported.
- Basket selection and cross-activity planning are bounded heuristics.
- Advisor session selection now resumes persisted Codex threads by exact name,
  restores bounded local history, and reports local-only continuity explicitly.
