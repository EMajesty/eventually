//! Deterministic market execution, trading finance, liquidity, and basket optimization.
use eventually_mining::{CubicMetres, Isk, Percent, Seconds};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap},
};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum MarketError {
    #[error("invalid market input: {0}")]
    Invalid(String),
}
pub type Result<T> = std::result::Result<T, MarketError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Buy,
    Sell,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderRange {
    Station,
    System,
    Jumps(u16),
    Region,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub side: Side,
    pub price: Isk,
    pub remaining: u64,
    pub minimum: u64,
    pub location_id: i64,
    pub system_id: Option<i64>,
    pub range: OrderRange,
    pub accessible: bool,
}
#[derive(Debug, Clone, Copy)]
pub struct ExecutionContext {
    pub station_id: i64,
    pub system_id: i64,
    /// Distance from the seller to each buy order's solar system.
    pub distance: Option<fn(i64) -> Option<u16>>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Execution {
    pub requested: u64,
    pub filled: u64,
    pub unfilled: u64,
    pub gross: Isk,
    pub weighted_price: Option<Isk>,
    pub best_price: Option<Isk>,
    pub slippage: Isk,
    pub consumed: Vec<(i64, u64)>,
}

/// Simulates an immediate buy (`Side::Sell` orders) or immediate sale (`Side::Buy`).
pub fn execute(quantity: u64, taking: Side, orders: &[Order], ctx: ExecutionContext) -> Execution {
    let eligible = |o: &&Order| {
        o.side == taking
            && o.accessible
            && match taking {
                // Sell orders are collected at their listed location. `range` is a
                // buy-order property and must never make a sell order remote.
                Side::Sell => o.location_id == ctx.station_id,
                Side::Buy => match o.range {
                    OrderRange::Station => o.location_id == ctx.station_id,
                    OrderRange::System => o.system_id == Some(ctx.system_id),
                    OrderRange::Jumps(n) => {
                        o.location_id == ctx.station_id
                            || o.system_id
                                .and_then(|id| ctx.distance.and_then(|f| f(id)))
                                .is_some_and(|d| d <= n)
                    }
                    OrderRange::Region => true,
                },
            }
    };
    let mut book: Vec<_> = orders.iter().filter(eligible).collect();
    match taking {
        Side::Sell => book.sort_by_key(|o| o.price.0),
        Side::Buy => book.sort_by_key(|o| Reverse(o.price.0)),
    }
    let best = book.first().map(|o| o.price);
    let mut left = quantity;
    let mut gross = Decimal::ZERO;
    let mut consumed = Vec::new();
    for order in book {
        if left == 0 {
            break;
        }
        let take = left.min(order.remaining);
        if take < order.minimum {
            continue;
        }
        gross += order.price.0 * Decimal::from(take);
        consumed.push((order.id, take));
        left -= take;
    }
    let filled = quantity - left;
    let weighted = (filled > 0).then(|| Isk(gross / Decimal::from(filled)));
    let slippage = match (best, weighted) {
        (Some(b), Some(w)) => Isk((w.0 - b.0).abs() * Decimal::from(filled)),
        _ => Isk(Decimal::ZERO),
    };
    Execution {
        requested: quantity,
        filled,
        unfilled: left,
        gross: Isk(gross),
        weighted_price: weighted,
        best_price: best,
        slippage,
        consumed,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fees {
    pub sales_tax: Percent,
    pub broker_fee: Percent,
    pub hauling_per_jump: Isk,
}
#[derive(Debug, Clone, PartialEq)]
pub struct TradeFinance {
    pub acquisition: Isk,
    pub gross_sale: Isk,
    pub sales_tax: Isk,
    pub broker_fee: Isk,
    pub hauling: Isk,
    pub net_profit: Isk,
    pub return_percent: Percent,
    pub profit_per_m3: Isk,
    pub profit_per_jump: Isk,
    pub profit_per_hour: Isk,
}
pub fn finance(
    buy: &Execution,
    sell: &Execution,
    volume: CubicMetres,
    jumps: u16,
    duration: Seconds,
    fees: Fees,
    creates_sell_order: bool,
) -> Result<TradeFinance> {
    if buy.filled == 0 || buy.filled != sell.filled {
        return Err(MarketError::Invalid(
            "buy and sell executions must fill the same nonzero quantity".into(),
        ));
    }
    let tax = sell.gross.0 * fees.sales_tax.0 / Decimal::ONE_HUNDRED;
    let broker = if creates_sell_order {
        sell.gross.0 * fees.broker_fee.0 / Decimal::ONE_HUNDRED
    } else {
        Decimal::ZERO
    };
    let hauling = fees.hauling_per_jump.0 * Decimal::from(jumps);
    let net = sell.gross.0 - buy.gross.0 - tax - broker - hauling;
    let roi = net / buy.gross.0 * Decimal::ONE_HUNDRED;
    Ok(TradeFinance {
        acquisition: buy.gross,
        gross_sale: sell.gross,
        sales_tax: Isk(tax),
        broker_fee: Isk(broker),
        hauling: Isk(hauling),
        net_profit: Isk(net),
        return_percent: Percent(roi),
        profit_per_m3: Isk(if volume.0 > Decimal::ZERO {
            net / volume.0
        } else {
            Decimal::ZERO
        }),
        profit_per_jump: Isk(if jumps > 0 {
            net / Decimal::from(jumps)
        } else {
            net
        }),
        profit_per_hour: Isk(if duration.0 > 0 {
            net * Decimal::from(3600) / Decimal::from(duration.0)
        } else {
            Decimal::ZERO
        }),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub type_id: i64,
    pub name: String,
    pub route_key: String,
    pub quantity: u64,
    pub unit_volume: CubicMetres,
    pub buy_unit: Isk,
    pub sell_unit: Isk,
    pub net_profit: Isk,
    pub required_capital: Isk,
    pub cargo: CubicMetres,
    pub jumps: u16,
    pub complete: bool,
    /// Underlying order quantities consumed by this candidate. Order IDs are
    /// globally unique in ESI; basket selection uses these to prevent reusing
    /// the same observed liquidity through overlapping opportunities.
    #[serde(default)]
    pub consumed_orders: Vec<(i64, u64)>,
}
#[derive(Debug, Clone, Copy)]
pub struct Constraints {
    pub capital: Isk,
    pub reserve: Isk,
    pub cargo: CubicMetres,
    pub min_profit: Isk,
    pub min_return: Percent,
}
pub fn filter_opportunities(items: Vec<Candidate>, c: Constraints) -> Vec<Candidate> {
    let spendable = (c.capital.0 - c.reserve.0).max(Decimal::ZERO);
    let mut out: Vec<_> = items
        .into_iter()
        .filter(|x| {
            x.complete
                && x.required_capital.0 <= spendable
                && x.cargo.0 <= c.cargo.0
                && x.net_profit.0 >= c.min_profit.0
                && x.net_profit.0 / x.required_capital.0 * Decimal::ONE_HUNDRED >= c.min_return.0
        })
        .collect();
    out.sort_by_key(|x| Reverse(x.net_profit.0));
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Basket {
    pub route_key: String,
    pub items: Vec<(i64, u64)>,
    pub capital: Isk,
    pub cargo: CubicMetres,
    pub profit: Isk,
    pub heuristic: &'static str,
}
/// Greedy density heuristic. Candidates from different routes are never mixed.
/// Overlapping candidates that consume an already selected order are skipped
/// conservatively so observed liquidity is never counted twice.
pub fn optimize_basket(
    candidates: &[Candidate],
    capital: Isk,
    cargo: CubicMetres,
) -> Option<Basket> {
    let mut routes: HashMap<&str, Vec<&Candidate>> = HashMap::new();
    for c in candidates {
        routes.entry(&c.route_key).or_default().push(c);
    }
    routes
        .into_iter()
        .filter_map(|(route, mut cs)| {
            cs.sort_by_key(|c| {
                Reverse(if c.cargo.0 > Decimal::ZERO {
                    (c.net_profit.0 / c.cargo.0 * Decimal::from(1_000))
                        .to_i64()
                        .unwrap_or(0)
                } else {
                    0
                })
            });
            let (mut cash, mut space, mut profit) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
            let mut items = Vec::new();
            let mut consumed_orders = BTreeSet::new();
            for c in cs {
                if c.consumed_orders
                    .iter()
                    .any(|(order_id, _)| consumed_orders.contains(order_id))
                {
                    continue;
                }
                let per_cost = c.required_capital.0 / Decimal::from(c.quantity);
                let per_vol = c.unit_volume.0;
                let per_profit = c.net_profit.0 / Decimal::from(c.quantity);
                let by_cash = ((capital.0 - cash) / per_cost)
                    .floor()
                    .to_u64()
                    .unwrap_or(0);
                let by_cargo = if per_vol > Decimal::ZERO {
                    ((cargo.0 - space) / per_vol).floor().to_u64().unwrap_or(0)
                } else {
                    c.quantity
                };
                let q = c.quantity.min(by_cash).min(by_cargo);
                if q > 0 {
                    cash += per_cost * Decimal::from(q);
                    space += per_vol * Decimal::from(q);
                    profit += per_profit * Decimal::from(q);
                    items.push((c.type_id, q));
                    consumed_orders.extend(c.consumed_orders.iter().map(|(id, _)| *id));
                }
            }
            (!items.is_empty()).then(|| Basket {
                route_key: route.into(),
                items,
                capital: Isk(cash),
                cargo: CubicMetres(space),
                profit: Isk(profit),
                heuristic: "greedy profit density; not globally optimal",
            })
        })
        .max_by_key(|b| b.profit.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HistoryDay {
    pub average: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub volume: u64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Liquidity {
    pub average_daily_volume: Decimal,
    pub median_daily_volume: Decimal,
    pub moving_average: Option<Decimal>,
    pub price_change_percent: Option<Decimal>,
    pub volatility_percent: Option<Decimal>,
    pub active_days: usize,
}
pub fn liquidity(days: &[HistoryDay], window: usize) -> Liquidity {
    if days.is_empty() {
        return Liquidity {
            average_daily_volume: Decimal::ZERO,
            median_daily_volume: Decimal::ZERO,
            moving_average: None,
            price_change_percent: None,
            volatility_percent: None,
            active_days: 0,
        };
    }
    let mut vols: Vec<_> = days.iter().map(|d| d.volume).collect();
    vols.sort_unstable();
    let avg = Decimal::from(vols.iter().sum::<u64>()) / Decimal::from(vols.len());
    let median = if vols.len() % 2 == 1 {
        Decimal::from(vols[vols.len() / 2])
    } else {
        (Decimal::from(vols[vols.len() / 2 - 1]) + Decimal::from(vols[vols.len() / 2]))
            / Decimal::TWO
    };
    let recent = &days[days.len().saturating_sub(window.max(1))..];
    let ma = recent.iter().map(|d| d.average).sum::<Decimal>() / Decimal::from(recent.len());
    let first = days.first().unwrap().average;
    let last = days.last().unwrap().average;
    let trend =
        (first > Decimal::ZERO).then(|| (last / first - Decimal::ONE) * Decimal::ONE_HUNDRED);
    let mean = days.iter().map(|d| d.average).sum::<Decimal>() / Decimal::from(days.len());
    let range = days.iter().map(|d| d.high - d.low).sum::<Decimal>() / Decimal::from(days.len());
    Liquidity {
        average_daily_volume: avg,
        median_daily_volume: median,
        moving_average: Some(ma),
        price_change_percent: trend,
        volatility_percent: (mean > Decimal::ZERO).then(|| range / mean * Decimal::ONE_HUNDRED),
        active_days: days.iter().filter(|d| d.volume > 0).count(),
    }
}

/// Metadata for one atomically activated regional order-book generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotCoverage {
    pub generation: i64,
    pub region_id: i64,
    pub observed_at: i64,
    pub expires_at: Option<i64>,
    pub expected_pages: u32,
    pub received_pages: u32,
    pub failed_pages: Vec<u32>,
    pub order_count: usize,
    pub complete: bool,
    pub consistent: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotOrder {
    pub region_id: i64,
    pub type_id: i64,
    pub unit_volume: CubicMetres,
    pub order: Order,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteMetric {
    pub jumps: u16,
    pub seconds: u64,
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoveryConstraints {
    pub capital: Isk,
    pub reserve: Isk,
    pub cargo: CubicMetres,
    pub sales_tax: Percent,
    pub hauling_per_jump: Isk,
    pub minimum_profit: Isk,
    pub max_candidates: usize,
    pub require_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opportunity {
    pub type_id: i64,
    pub acquisition_region_id: i64,
    pub acquisition_location_id: i64,
    pub sale_region_id: i64,
    pub sale_location_id: i64,
    pub quantity: u64,
    pub acquisition: Execution,
    pub sale: Execution,
    pub cargo: CubicMetres,
    pub route: RouteMetric,
    pub net_profit: Isk,
    pub return_percent: Percent,
    pub complete: bool,
    pub warnings: Vec<String>,
}

/// Discovers immediate, quantity-aware opportunities from activated snapshots.
///
/// Candidate pairs are pruned by positive top-of-book spread before execution.
/// Quantity evaluation is exact at every order-depth/capital/cargo breakpoint for
/// the supplied pair. Route lookup is bounded by the caller and missing routes
/// are rejected rather than replaced with straight-line distance.
pub fn discover<F>(
    orders: &[SnapshotOrder],
    coverage: &[SnapshotCoverage],
    constraints: &DiscoveryConstraints,
    mut route: F,
) -> Vec<Opportunity>
where
    F: FnMut(i64, i64) -> Option<RouteMetric>,
{
    let complete_regions: BTreeSet<_> = coverage
        .iter()
        .filter(|x| x.complete && x.consistent)
        .map(|x| x.region_id)
        .collect();
    let mut by_type: BTreeMap<i64, Vec<&SnapshotOrder>> = BTreeMap::new();
    for order in orders.iter().filter(|x| x.order.accessible) {
        by_type.entry(order.type_id).or_default().push(order);
    }
    let spendable = (constraints.capital.0 - constraints.reserve.0).max(Decimal::ZERO);
    let mut found = Vec::new();
    for (type_id, book) in by_type {
        let mut sells: BTreeMap<(i64, i64), Vec<Order>> = BTreeMap::new();
        let mut buys: BTreeMap<(i64, i64), Vec<Order>> = BTreeMap::new();
        let unit_volume = book.first().map_or(Decimal::ZERO, |x| x.unit_volume.0);
        for item in book {
            let key = (item.region_id, item.order.location_id);
            match item.order.side {
                Side::Sell => sells.entry(key).or_default().push(item.order.clone()),
                Side::Buy => buys.entry(key).or_default().push(item.order.clone()),
            }
        }
        for (&(buy_region, buy_location), asks) in &sells {
            let Some(best_ask) = asks.iter().map(|x| x.price.0).min() else {
                continue;
            };
            for (&(sell_region, sell_location), bids) in &buys {
                let Some(best_bid) = bids.iter().map(|x| x.price.0).max() else {
                    continue;
                };
                if best_bid <= best_ask {
                    continue;
                }
                let Some(route_metric) = route(buy_location, sell_location) else {
                    continue;
                };
                if !route_metric.allowed {
                    continue;
                }
                let buy_ctx = context_for(asks, buy_location);
                let sale_ctx = context_for(bids, sell_location);
                let by_capital = (spendable / best_ask).floor().to_u64().unwrap_or(0);
                let by_cargo = if unit_volume > Decimal::ZERO {
                    (constraints.cargo.0 / unit_volume)
                        .floor()
                        .to_u64()
                        .unwrap_or(0)
                } else {
                    u64::MAX
                };
                let available = asks
                    .iter()
                    .map(|x| x.remaining)
                    .sum::<u64>()
                    .min(bids.iter().map(|x| x.remaining).sum::<u64>());
                let max_quantity = available.min(by_capital).min(by_cargo);
                if max_quantity == 0 {
                    continue;
                }
                let mut breakpoints = BTreeSet::from([max_quantity]);
                depth_breakpoints(asks, Side::Sell, max_quantity, &mut breakpoints);
                depth_breakpoints(bids, Side::Buy, max_quantity, &mut breakpoints);
                let mut best: Option<Opportunity> = None;
                for quantity in breakpoints {
                    let acquisition = execute(quantity, Side::Sell, asks, buy_ctx);
                    let sale = execute(quantity, Side::Buy, bids, sale_ctx);
                    if acquisition.filled != quantity
                        || sale.filled != quantity
                        || acquisition.gross.0 > spendable
                    {
                        continue;
                    }
                    let tax = sale.gross.0 * constraints.sales_tax.0 / Decimal::ONE_HUNDRED;
                    let hauling =
                        constraints.hauling_per_jump.0 * Decimal::from(route_metric.jumps);
                    let profit = sale.gross.0 - acquisition.gross.0 - tax - hauling;
                    if profit < constraints.minimum_profit.0 {
                        continue;
                    }
                    let complete = complete_regions.contains(&buy_region)
                        && complete_regions.contains(&sell_region);
                    if constraints.require_complete && !complete {
                        continue;
                    }
                    let candidate = Opportunity {
                        type_id,
                        acquisition_region_id: buy_region,
                        acquisition_location_id: buy_location,
                        sale_region_id: sell_region,
                        sale_location_id: sell_location,
                        quantity,
                        acquisition,
                        sale,
                        cargo: CubicMetres(unit_volume * Decimal::from(quantity)),
                        route: route_metric,
                        net_profit: Isk(profit),
                        return_percent: Percent(
                            profit / (best_ask * Decimal::from(quantity)) * Decimal::ONE_HUNDRED,
                        ),
                        complete,
                        warnings: if complete {
                            vec!["observed orders may change before execution".into()]
                        } else {
                            vec!["partial snapshot: opportunity is indicative only".into()]
                        },
                    };
                    if best
                        .as_ref()
                        .is_none_or(|old| candidate.net_profit.0 > old.net_profit.0)
                    {
                        best = Some(candidate);
                    }
                }
                if let Some(best) = best {
                    found.push(best);
                }
            }
        }
    }
    found.sort_by_key(|x| Reverse(x.net_profit.0));
    found.truncate(constraints.max_candidates.max(1));
    found
}

fn context_for(orders: &[Order], station_id: i64) -> ExecutionContext {
    ExecutionContext {
        station_id,
        system_id: orders.iter().find_map(|x| x.system_id).unwrap_or_default(),
        distance: None,
    }
}

fn depth_breakpoints(orders: &[Order], taking: Side, maximum: u64, out: &mut BTreeSet<u64>) {
    let mut sorted: Vec<_> = orders.iter().collect();
    match taking {
        Side::Sell => sorted.sort_by_key(|x| x.price.0),
        Side::Buy => sorted.sort_by_key(|x| Reverse(x.price.0)),
    }
    let mut total = 0_u64;
    for order in sorted {
        total = total.saturating_add(order.remaining).min(maximum);
        if total > 0 {
            out.insert(total);
        }
        if total == maximum {
            break;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcquisitionLine {
    pub type_id: i64,
    pub requested: u64,
    pub filled: u64,
    pub cost: Isk,
    pub locations: Vec<(i64, u64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcquisitionQuote {
    pub lines: Vec<AcquisitionLine>,
    pub total_cost: Isk,
    pub cargo: CubicMetres,
    pub complete: bool,
    pub single_station: Option<i64>,
    pub missing: Vec<(i64, u64)>,
}

/// Quotes a list from cached sell orders. Multi-location mode minimizes observed
/// acquisition cost; single-station mode chooses the cheapest station that can
/// fill every line and explicitly reports when none can.
pub fn acquisition_quote(
    requests: &[(i64, u64)],
    orders: &[SnapshotOrder],
    single_station: bool,
) -> AcquisitionQuote {
    let stations: BTreeSet<_> = orders
        .iter()
        .filter(|x| x.order.side == Side::Sell && x.order.accessible)
        .map(|x| x.order.location_id)
        .collect();
    if single_station {
        return stations
            .into_iter()
            .filter_map(|station| quote_at(requests, orders, Some(station)))
            .min_by_key(|x| x.total_cost.0)
            .unwrap_or_else(|| quote_at(requests, orders, None).expect("quote always exists"));
    }
    quote_at(requests, orders, None).expect("quote always exists")
}

fn quote_at(
    requests: &[(i64, u64)],
    orders: &[SnapshotOrder],
    station: Option<i64>,
) -> Option<AcquisitionQuote> {
    let mut lines = Vec::new();
    let mut total = Decimal::ZERO;
    let mut cargo = Decimal::ZERO;
    let mut missing = Vec::new();
    for &(type_id, quantity) in requests {
        let mut book: Vec<_> = orders
            .iter()
            .filter(|x| {
                x.type_id == type_id
                    && x.order.side == Side::Sell
                    && x.order.accessible
                    && station.is_none_or(|s| x.order.location_id == s)
            })
            .collect();
        book.sort_by_key(|x| x.order.price.0);
        let mut left = quantity;
        let mut cost = Decimal::ZERO;
        let mut locations: BTreeMap<i64, u64> = BTreeMap::new();
        let volume = book.first().map_or(Decimal::ZERO, |x| x.unit_volume.0);
        for x in book {
            let take = left.min(x.order.remaining);
            if take < x.order.minimum {
                continue;
            }
            cost += x.order.price.0 * Decimal::from(take);
            *locations.entry(x.order.location_id).or_default() += take;
            left -= take;
            if left == 0 {
                break;
            }
        }
        if station.is_some() && left > 0 {
            return None;
        }
        if left > 0 {
            missing.push((type_id, left));
        }
        total += cost;
        cargo += volume * Decimal::from(quantity - left);
        lines.push(AcquisitionLine {
            type_id,
            requested: quantity,
            filled: quantity - left,
            cost: Isk(cost),
            locations: locations.into_iter().collect(),
        });
    }
    Some(AcquisitionQuote {
        lines,
        total_cost: Isk(total),
        cargo: CubicMetres(cargo),
        complete: missing.is_empty(),
        single_station: station,
        missing,
    })
}

#[cfg(test)]
mod tests;
