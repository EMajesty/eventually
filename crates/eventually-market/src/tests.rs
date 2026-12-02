use super::*;
use eventually_mining::decimal;
fn order(id: i64, side: Side, price: f64, qty: u64) -> Order {
    Order {
        id,
        side,
        price: Isk(decimal(price)),
        remaining: qty,
        minimum: 1,
        location_id: 600,
        system_id: Some(300),
        range: OrderRange::Station,
        accessible: true,
    }
}
fn ctx() -> ExecutionContext {
    ExecutionContext {
        station_id: 600,
        system_id: 300,
        distance: None,
    }
}
#[test]
fn multi_order_partial_and_slippage() {
    let x = execute(
        12,
        Side::Sell,
        &[order(1, Side::Sell, 10., 5), order(2, Side::Sell, 12., 5)],
        ctx(),
    );
    assert_eq!(x.filled, 10);
    assert_eq!(x.unfilled, 2);
    assert_eq!(x.gross.0, decimal(110));
    assert_eq!(x.weighted_price.unwrap().0, decimal(11));
    assert_eq!(x.slippage.0, decimal(10));
}
#[test]
fn minimum_access_and_location_are_conservative() {
    let mut x = order(1, Side::Buy, 10., 5);
    x.minimum = 4;
    assert_eq!(execute(3, Side::Buy, &[x.clone()], ctx()).filled, 0);
    x.accessible = false;
    assert_eq!(execute(5, Side::Buy, &[x], ctx()).filled, 0);
}
#[test]
fn financial_reference() {
    let b = execute(10, Side::Sell, &[order(1, Side::Sell, 100., 10)], ctx());
    let s = execute(10, Side::Buy, &[order(2, Side::Buy, 150., 10)], ctx());
    let f = finance(
        &b,
        &s,
        CubicMetres(decimal(5)),
        2,
        Seconds(1800),
        Fees {
            sales_tax: Percent(decimal(7.5)),
            broker_fee: Percent(decimal(3)),
            hauling_per_jump: Isk(decimal(10)),
        },
        false,
    )
    .unwrap();
    assert_eq!(f.net_profit.0, decimal(367.5));
    assert_eq!(f.broker_fee.0, Decimal::ZERO);
    assert_eq!(f.profit_per_hour.0, decimal(735));
}
fn candidate(id: i64, route: &str, profit: f64, cost: f64, volume: f64) -> Candidate {
    Candidate {
        type_id: id,
        name: id.to_string(),
        route_key: route.into(),
        quantity: 1,
        unit_volume: CubicMetres(decimal(volume)),
        buy_unit: Isk(decimal(cost)),
        sell_unit: Isk(decimal(cost + profit)),
        net_profit: Isk(decimal(profit)),
        required_capital: Isk(decimal(cost)),
        cargo: CubicMetres(decimal(volume)),
        jumps: 2,
        complete: true,
    }
}
#[test]
fn constraints_and_route_compatible_basket() {
    let cs = vec![
        candidate(1, "a", 20., 50., 2.),
        candidate(2, "a", 15., 30., 1.),
        candidate(3, "b", 100., 50., 2.),
    ];
    let b = optimize_basket(&cs, Isk(decimal(100)), CubicMetres(decimal(3))).unwrap();
    assert_eq!(b.route_key, "b");
    assert_eq!(b.items.len(), 1);
    let f = filter_opportunities(
        cs,
        Constraints {
            capital: Isk(decimal(100)),
            reserve: Isk(decimal(60)),
            cargo: CubicMetres(decimal(3)),
            min_profit: Isk(decimal(10)),
            min_return: Percent(decimal(20)),
        },
    );
    assert_eq!(f.len(), 1);
}
#[test]
fn history_handles_sparse_and_median() {
    let l = liquidity(
        &[
            HistoryDay {
                average: decimal(10),
                high: decimal(12),
                low: decimal(8),
                volume: 0,
            },
            HistoryDay {
                average: decimal(12),
                high: decimal(14),
                low: decimal(10),
                volume: 20,
            },
            HistoryDay {
                average: decimal(11),
                high: decimal(12),
                low: decimal(10),
                volume: 10,
            },
        ],
        2,
    );
    assert_eq!(l.average_daily_volume, decimal(10));
    assert_eq!(l.median_daily_volume, decimal(10));
    assert_eq!(l.active_days, 2);
}
#[test]
fn heuristic_matches_exhaustive_small_reference_case() {
    let cs = vec![
        candidate(1, "same", 30., 50., 1.),
        candidate(2, "same", 20., 30., 1.),
        candidate(3, "same", 8., 20., 1.),
    ];
    let heuristic = optimize_basket(&cs, Isk(decimal(80)), CubicMetres(decimal(2))).unwrap();
    let mut exhaustive = Decimal::ZERO;
    for mask in 0_u8..(1 << cs.len()) {
        let (mut cost, mut cargo, mut profit) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        for (i, c) in cs.iter().enumerate() {
            if mask & (1 << i) != 0 {
                cost += c.required_capital.0;
                cargo += c.cargo.0;
                profit += c.net_profit.0;
            }
        }
        if cost <= decimal(80) && cargo <= decimal(2) {
            exhaustive = exhaustive.max(profit)
        }
    }
    assert_eq!(heuristic.profit.0, exhaustive);
}
