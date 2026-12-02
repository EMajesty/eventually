# Market intelligence

M014 replaces the selected-item same-station scanner with a shared cached market service used by trading, acquisition quotes, mining, industry, fitting valuation, operations inputs, and read-only MCP tools. Calculations live in `eventually-market`; SQLite and ESI are adapters, not alternate calculators.

## Snapshot and ESI contract

Regional orders use `GET /markets/{region_id}/orders` with `order_type=all`, numbered `page` requests, and the response `X-Pages` count. EVENTUALLY sends its reviewed `X-Compatibility-Date` and User-Agent, and respects `Expires`, `ETag`, `If-None-Match`, `Retry-After`, bounded exponential backoff, request deduplication, and the configured semaphore. Official X-Pages guidance warns that cache expiry during a scan can duplicate records; official best practices say pages in one resource generation should share `Last-Modified`. EVENTUALLY forces page one, bounds its authoritative page count, deduplicates order IDs, records failed pages, and marks differing cache generations inconsistent.

Sources: [ESI overview](https://developers.eveonline.com/docs/services/esi/overview/), [X-Pages pagination](https://developers.eveonline.com/docs/services/esi/pagination/x-pages/), and [ESI best practices](https://developers.eveonline.com/docs/services/esi/best-practices/).

Snapshots are explicit; startup never downloads a region. A refresh builds a SQLite generation and activates it transactionally. Queries join only the active generation, so pages from different generations are not mixed. A failed transaction leaves the previous generation active. Coverage records expected/received/failed pages, consistency, observation/expiry time, order count, and warnings. Bounded or inconsistent snapshots are partial and cannot produce executable recommendations when complete coverage is required.

Indexed order fields include generation, region, type, order ID, side, location, resolved system, decimal unit price, remaining/minimum quantity, range, access, SDE unit volume, and observation generation. Player structures remain inaccessible unless independently resolved and authorized; unresolved locations are excluded from executable discovery.

## Discovery and execution

Discovery groups active accessible orders by type and discards location pairs whose best bid does not exceed their best ask. It asks the local SDE graph for constrained routes only for surviving location pairs, subject to a route budget. Final profitability always uses full quantity-aware execution.

For each pair the optimizer evaluates cumulative order-depth, capital, and cargo breakpoints. It buys from eligible sell orders and sells into eligible buy orders in price order, enforcing remaining quantities and minimum volumes. Sell orders can only be collected at their location; their `range` never permits remote purchase. Buy-order station/system/jump/region reach applies to the seller location. Taxes and one configured hauling cost per route jump are deducted. The best supported breakpoint is exact for that location pair; candidate-pair and basket search remain bounded.

Hard route constraints are never relaxed. Static stargates do not model wormholes, filaments, or temporary links. An observed spread can disappear before gameplay execution.

Trade baskets use the existing deterministic profit-density heuristic, keep route keys compatible, and never consume one candidate twice. It does not claim global optimality. The acquisition planner can minimize observed cost across locations or find the cheapest single station able to fill every line. Missing quantities remain explicit; it never substitutes reference prices.

## Commands

- `:market coverage` — active generations and coverage.
- Select a region with `:region <name>`, then `:market refresh <region>` — explicit bounded refresh.
- `:trade discover [--budget 10m] [--cargo 400] [--jumps 8] [--highsec]` — multi-item discovery.
- `:trade basket`, `:trade inspect`, `:trade cancel` — basket, detail, and cancellation.
- Select an item, then `:acquire quote <quantity>` — cached multi-location purchase quote.

The legacy `:trade scan` remains the selected-item inspection workflow. MCP never creates an independent live scheduler.

## MCP

Executable cached/local tools are `market_coverage`, `market_quote`, `market_compare`, `market_discover`, `trade_scan`, `trade_basket`, `acquisition_quote`, `mining_rank`, and `manufacturing_candidates`. They inherit MCP call, concurrency, timeout, result-size, search-result, character, and capability budgets. The isolated MCP process does not refresh ESI. A missing snapshot returns an actionable refresh-required error. No market mutation tool exists.

## Performance and limits

Run the reproducible synthetic diagnostic:

```bash
cargo test -p eventually-storage benchmark_market_snapshot_10k -- --ignored --nocapture
```

It imports 10,000 orders into an in-memory SQLite generation and performs an indexed region/type query. Record actual output and hardware when comparing builds; CI does not enforce wall-clock thresholds. Current imports are transactional and row-bounded rather than bulk-loader optimized. Snapshot page/order count, retained generations, result count, route evaluations, and scan duration have conservative configuration bounds.

Measured on 2026-12-02 with an AMD Ryzen 7 7800X3D (8 cores/16 threads),
debug build and in-memory SQLite: 10,000-order import 236 ms; indexed query
2,358 µs returning 100 rows. This is a diagnostic sample, not a latency SLA.

Known limitations: authorized player-structure resolution is incomplete; basket optimization is heuristic; MCP route discovery is limited to already co-located systems while the TUI owns full local-graph route evaluation; regional history remains requested per selected item rather than stored as a generation; snapshot changes within one unchanged `Last-Modified` value cannot be proven absent.
