# Trading and economic intelligence

M014 supersedes the selected-item-only discovery limitation with explicit,
indexed regional generations and bounded multi-item discovery. See
[MARKET_INTELLIGENCE.md](MARKET_INTELLIGENCE.md) for coverage, pruning,
quantity breakpoints, routing, acquisition quotes, and MCP behavior.

M006 provides deterministic immediate-execution, liquidity, opportunity, and
trade-basket calculations. The engine is advisory: it never creates, modifies,
or cancels an EVE market order and never automates hauling or waypoints.

## Data and execution semantics

Market orders and regional history come from cached ESI. Type-filtered scans
are explicit and bounded; each result records whether pagination completed.
Partial books are never promoted to complete books. Structures whose access or
location cannot be established are excluded conservatively. ESI market orders
are cached for five minutes and an observed order may disappear before action.

An immediate buy consumes eligible sell orders from lowest price upward. An
immediate sale consumes eligible buy orders from highest price downward. The
simulator enforces quantities, minimum volume, station/system/range reach,
accessibility, partial fills, weighted execution price, unfilled quantity and
slippage. A station spread is a candidate, not guaranteed profit.

## Finance

    net = sale proceeds - acquisition - sales tax - broker fee - hauling
    return = net / acquisition
    profit per m³ = net / cargo volume
    profit per jump = net / route jumps
    profit per hour = net / estimated elapsed hours

Immediate executions do not pay an order-creation broker fee. Speculative
orders do. Defaults follow the current official base values: 7.5% sales tax and
3% NPC-station broker fee. Accounting can reduce sales tax; Broker Relations
and unmodified NPC standings affect broker fees. Structure fees and standings
are not inferred, so manual overrides remain authoritative.

## Scans, baskets, and liquidity

Scans require an installed SDE, selected region, and item. Budget, reserve,
manual general cargo, profit/return thresholds, scan cap, security preference,
travel time and hauling cost are configuration inputs. Mining and specialized
holds are never treated as cargo. Full cross-region discovery remains bounded
to configured selections rather than continuously downloading regions.

The basket optimizer greedily ranks profit density, consumes each candidate's
liquidity once, and never mixes route keys. It compares route baskets and
returns the best heuristic result; it does not claim global optimality.
Small deterministic fixtures test the heuristic against constraints.

History reports mean and median volume, moving average, price change, trading
days, and a transparent high-low range indicator. Regional historical volume
does not predict station demand or time to sale. Sparse history remains valid.

## Commands

    :trade
    :trade scan [--budget 5m] [--cargo 400] [--jumps 5] [--highsec]
    :trade station
    :trade basket
    :trade inspect
    :trade history <item>
    :trade orders
    :trade watch [add|remove <item>]
    :trade refresh
    :trade cancel
    :trade config

`Space m` opens the market workspace. Existing modal list, panel, scrolling,
focus, and resize behavior applies. Personal orders are read-only. Acquisition
cost and realized profit remain incomplete where transaction history cannot
establish a defensible cost basis.

Official references:

M007 supplies deterministic local routes for security/avoidance enforcement
and complete hauling-path inspection. Route duration and order persistence
remain assumptions, not guaranteed profit.

- <https://developers.eveonline.com/api-explorer>
- <https://developers.eveonline.com/blog/market-orders-rate-limit-rolls-out-on-february-24-2026>
- <https://support.eveonline.com/hc/en-us/articles/203218962-Broker-Fee-and-Sales-Tax>
- <https://support.eveonline.com/hc/en-us/articles/203218932-Buy-and-Sell-Orders>
