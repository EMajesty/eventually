# Industry and manufacturing

M014 supplies shared quantity-aware material acquisition and product-sale
quotes from indexed snapshot generations. Owned materials retain opportunity
cost, and incomplete material/product coverage prevents a complete profit
claim.

M013 implements a deterministic **ordinary manufacturing** subset. Installed official SDE recipes can be searched with `Space y`, `:industry blueprint <name>`, or `eventually industry blueprint <name> --runs N`. Stable type IDs, output batch sizes, base materials, and base activity time are preserved. Reverse product lookup supports multiple recipes.

Research, copying, invention, reactions, and structure-specific effects remain unsupported rather than estimated.

## Verified calculations

Per material, the whole job uses:

`ceil(base quantity × runs × (1 − ME / 100) × facility × rig)`

The result is at least one; a one-unit-per-run component is never reduced below the run count. CCP's [Material Efficiency Research](https://support.eveonline.com/hc/en-us/articles/203210542-Material-Efficiency-Research) documentation specifies whole-job application, upward rounding, and preservation of whole single items. ME is bounded to 0–10.

Time uses `ceil(base time × runs × (1 − TE / 100) × skill × facility × rig)`, with TE bounded to 0–20. All non-blueprint modifiers are explicit; EVENTUALLY does not infer a player-structure bonus.

Installation estimates keep adjusted-price EIV, public system activity cost index, facility tax, and surcharge separate. No market price substitutes for adjusted price. Profit deducts sales costs, installation, acquisitions, and the opportunity cost of owned materials. Profit per slot-hour is passive occupancy, not active-play ISK/hour.

## Ownership and jobs

Optional read-only ESI routes/scopes are:

- `/characters/{character_id}/blueprints`: `esi-characters.read_blueprints.v1`;
- `/characters/{character_id}/industry/jobs`: `esi-industry.read_character_jobs.v1`;
- `/industry/systems`: public activity cost indices.

Blueprint quantity `-1` is an original and `-2` is a copy. Copy runs stay explicit. A passed end time is not treated as delivered. No industry write permission is requested.

## Planning semantics

Recursive expansion honors output batches, reports excess, aggregates shared leaves, detects cycles, and enforces a node limit. Inventory is reserved across jobs and owned materials remain economically valuable. Nested or remote assets are not assumed accessible. Make/buy is a bounded deterministic comparison, not a proof of global optimality.

Scheduling uses deterministic earliest-finish slot assignment after dependencies complete. It checks copy-run availability and deadlines, but does not assume facility access, immediate material delivery, or future sales funding later jobs.

Read-only MCP tools: `blueprint_search`, `blueprint_inspect`, `manufacturing_requirements`, `manufacturing_cost`, `manufacturing_profit`, and `manufacturing_schedule`. None can install/deliver jobs, buy materials, alter blueprints, or write waypoints.

## Manual testing

```bash
nix develop
cargo run -p eventually-cli -- industry blueprint "Rifter Blueprint" --runs 10
cargo run -p eventually-cli -- --demo
cargo run -p eventually-cli -- mcp tools
```

Known limitations: private sync orchestration and the TUI editor remain partial; facility fee policy requires explicit current inputs; market scanning, shopping-route presentation, multibuy export, research, invention, reactions, and exhaustive scheduling are not implemented.
