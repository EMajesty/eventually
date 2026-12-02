//! Deterministic market execution, trading finance, liquidity, and basket optimization.
use eventually_mining::{CubicMetres, Isk, Percent, Seconds};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashMap};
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
#[derive(Debug, Clone, PartialEq)]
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
            && match o.range {
                OrderRange::Station => o.location_id == ctx.station_id,
                OrderRange::System => o.system_id == Some(ctx.system_id),
                OrderRange::Jumps(n) => o
                    .system_id
                    .and_then(|id| ctx.distance.and_then(|f| f(id)))
                    .is_some_and(|d| d <= n),
                OrderRange::Region => true,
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

#[derive(Debug, Clone, PartialEq)]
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

#[derive(Debug, Clone, PartialEq)]
pub struct Basket {
    pub route_key: String,
    pub items: Vec<(i64, u64)>,
    pub capital: Isk,
    pub cargo: CubicMetres,
    pub profit: Isk,
    pub heuristic: &'static str,
}
/// Greedy density heuristic. Candidates from different routes are never mixed and liquidity is consumed once.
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
            for c in cs {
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

#[cfg(test)]
mod tests;
