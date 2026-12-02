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
fn sell_order_range_never_allows_remote_purchase() {
    let mut x = order(1, Side::Sell, 10., 5);
    x.location_id = 999;
    x.range = OrderRange::Region;
    assert_eq!(execute(5, Side::Sell, &[x], ctx()).filled, 0);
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

fn snapshot_order(
    id: i64,
    region: i64,
    type_id: i64,
    location: i64,
    side: Side,
    price: f64,
    quantity: u64,
) -> SnapshotOrder {
    SnapshotOrder {
        region_id: region,
        type_id,
        unit_volume: CubicMetres(decimal(1)),
        order: Order {
            id,
            side,
            price: Isk(decimal(price)),
            remaining: quantity,
            minimum: 1,
            location_id: location,
            system_id: Some(location + 1000),
            range: OrderRange::Station,
            accessible: true,
        },
    }
}
fn coverage(region: i64) -> SnapshotCoverage {
    SnapshotCoverage {
        generation: region,
        region_id: region,
        observed_at: 1,
        expires_at: Some(2),
        expected_pages: 1,
        received_pages: 1,
        failed_pages: vec![],
        order_count: 2,
        complete: true,
        consistent: true,
        warning: None,
    }
}
#[test]
fn cross_region_discovery_optimizes_at_depth_breakpoints() {
    let orders = vec![
        snapshot_order(1, 10, 34, 100, Side::Sell, 10., 5),
        snapshot_order(2, 10, 34, 100, Side::Sell, 18., 5),
        snapshot_order(3, 20, 34, 200, Side::Buy, 20., 6),
        snapshot_order(4, 20, 34, 200, Side::Buy, 12., 10),
    ];
    let result = discover(
        &orders,
        &[coverage(10), coverage(20)],
        &DiscoveryConstraints {
            capital: Isk(decimal(1_000)),
            reserve: Isk(decimal(0)),
            cargo: CubicMetres(decimal(100)),
            sales_tax: Percent(decimal(0)),
            hauling_per_jump: Isk(decimal(0)),
            minimum_profit: Isk(decimal(0)),
            max_candidates: 10,
            require_complete: true,
        },
        |from, to| {
            (from == 100 && to == 200).then_some(RouteMetric {
                jumps: 4,
                seconds: 240,
                allowed: true,
            })
        },
    );
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].quantity, 6);
    assert_eq!(result[0].net_profit.0, decimal(52));
    assert_eq!(result[0].acquisition_region_id, 10);
    assert_eq!(result[0].sale_region_id, 20);
}
#[test]
fn discovery_rejects_hard_route_and_partial_coverage() {
    let orders = vec![
        snapshot_order(1, 10, 34, 100, Side::Sell, 10., 5),
        snapshot_order(2, 20, 34, 200, Side::Buy, 20., 5),
    ];
    let mut partial = coverage(20);
    partial.complete = false;
    let constraints = DiscoveryConstraints {
        capital: Isk(decimal(100)),
        reserve: Isk(decimal(0)),
        cargo: CubicMetres(decimal(10)),
        sales_tax: Percent(decimal(0)),
        hauling_per_jump: Isk(decimal(0)),
        minimum_profit: Isk(decimal(1)),
        max_candidates: 10,
        require_complete: true,
    };
    assert!(
        discover(
            &orders,
            &[coverage(10), partial.clone()],
            &constraints,
            |_, _| {
                Some(RouteMetric {
                    jumps: 1,
                    seconds: 60,
                    allowed: true,
                })
            }
        )
        .is_empty()
    );
    let mut permissive = constraints;
    permissive.require_complete = false;
    assert!(
        discover(&orders, &[coverage(10), partial], &permissive, |_, _| {
            Some(RouteMetric {
                jumps: 1,
                seconds: 60,
                allowed: false,
            })
        })
        .is_empty()
    );
}
#[test]
fn acquisition_quotes_multi_location_and_single_station() {
    let orders = vec![
        snapshot_order(1, 10, 34, 100, Side::Sell, 10., 4),
        snapshot_order(2, 10, 34, 200, Side::Sell, 12., 10),
        snapshot_order(3, 10, 35, 100, Side::Sell, 5., 10),
        snapshot_order(4, 10, 35, 200, Side::Sell, 4., 10),
    ];
    let multi = acquisition_quote(&[(34, 6), (35, 2)], &orders, false);
    assert!(multi.complete);
    assert_eq!(multi.single_station, None);
    assert_eq!(multi.total_cost.0, decimal(72));
    let single = acquisition_quote(&[(34, 6), (35, 2)], &orders, true);
    assert_eq!(single.single_station, Some(200));
    assert_eq!(single.total_cost.0, decimal(80));
}
#[test]
fn acquisition_reports_missing_without_fabricated_zero() {
    let orders = vec![snapshot_order(1, 10, 34, 100, Side::Sell, 10., 2)];
    let quote = acquisition_quote(&[(34, 5)], &orders, false);
    assert!(!quote.complete);
    assert_eq!(quote.missing, vec![(34, 3)]);
    assert_eq!(quote.total_cost.0, decimal(20));
}
