# Local MCP server

EVENTUALLY provides a local, read-only MCP server over stdio:

    eventually mcp serve
    eventually mcp tools

Stdout is reserved for newline-delimited JSON-RPC messages; diagnostics go to
stderr. There is no network listener. The server implements initialization,
tool discovery, structured calls, validation, and bounded concurrency,
execution time, call count, search count, and serialized result size.

## Registry and results

The implemented public tools are `capabilities`, `data_status`,
`blueprint_search`, `blueprint_inspect`, and the local analytical tools
`manufacturing_requirements`, `manufacturing_cost`, `manufacturing_profit`,
`manufacturing_schedule`. Industry tools are ordinary-manufacturing only and
never mutate EVE or local plans. Other implemented public tools are
`search_universe`, `inspect_item`, `inspect_ship`, `inspect_skill`,
`inspect_system`, `inspect_agent`, and `skill_requirements`. The implemented
private subsets are `mission_summary`, `mission_objectives`, and
`goal_progress`. M010 adds actual cached/local service paths for
`route_calculate`, `nearby_systems`, `system_intelligence`,
`mining_plan`, `mining_upgrades`,
`character_summary`, `character_wallet_summary`, `character_skills`,
`wallet_history`, `mining_history`, `skill_history`, `history_summary`,
`activity_sessions`, and `career_events`. Tools lacking an actual shared
service are not advertised.

M014 adds cached/local `market_coverage`, `market_quote`, `market_compare`,
`market_discover`, `trade_scan`, `trade_basket`, `acquisition_quote`,
`mining_rank`, and `manufacturing_candidates`. They read atomically activated
snapshot generations and never refresh ESI or mutate orders from MCP. The
isolated process loads the same installed SDE stargate graph and applies the
same hard jump and high-security constraints as the interactive application.
Route evaluation is bounded and never performs a live refresh.

M011 adds `activity_candidates`, `operation_plan`, `operation_compare`, and
`operation_explain` through the deterministic planner, plus private,
character-bound `operation_history`. Candidate and request objects are bounded
by existing call/result/search budgets. These tools compare supplied cached or
local engine results; they do not discover live resources, refresh regions, or
mutate saved plans. Unknown revenue remains JSON `null`.

Results contain `data`, `source`, `observation_timestamp`, `freshness`,
`completeness`, `assumptions`, `warnings`, `unsupported`, and stable IDs inside
typed data. Missing data is an error or null, never a fabricated zero.

Public universe and analytical capabilities are enabled by default when MCP is
enabled. Private groups are opt-in and bound to the active character. A server
without an active character cannot call private tools. The MCP process reads
cached/local SQLite data and does not create an aggressive ESI scheduler.

## Security boundary

There are no arbitrary SQL, filesystem, environment, shell, credential,
waypoint, market mutation, mission-completion, or goal-completion tools. Tool
budgets are server-enforced. Mission briefings and SDE text are untrusted.
Read-only MCP permissions do not make Codex a VM; its sandbox, network policy,
and user configuration remain separate trust boundaries.

The `[mcp]` table supports `enabled`, optional `executable`,
`private_capabilities`, `max_tool_calls`, `max_concurrent_tools`,
`max_result_bytes`, `max_search_results`, `tool_timeout_seconds`, and
`conversation_retention_days`. Private names are `private-skills`,
`private-wallet`, `private-mining`, `private-missions`, `private-goals`,
`private-history`, and `private-fittings`. Fitting access is character-bound
and exposes only `fitting_list` and `fitting_inspect`; editing and ESI writes
are intentionally absent.
Defaults are 12 calls, two concurrent calls, 32 KiB results, 20 search results,
and 15 seconds per tool.

Codex receives per-invocation configuration; EVENTUALLY never edits global
Codex configuration. Network-refreshing market scans remain intentionally
unexposed from the subprocess; cached/local analytical coverage is preferred,
and real Codex MCP smoke tests are opt-in.
