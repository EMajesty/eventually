use super::*;

fn ore() -> Ore {
    Ore {
        type_id: 1230,
        name: "Veldspar".into(),
        category: ResourceCategory::AsteroidOre,
        unit_volume: CubicMetres(decimal(0.1)),
        portion_size: 100,
        compressed: Some(CompressedOre {
            type_id: 62516,
            unit_volume: CubicMetres(decimal(0.01)),
            units_per_raw: 1,
        }),
        reprocessing: vec![MaterialYield {
            type_id: 34,
            quantity: 400,
        }],
    }
}
fn profile() -> VesselProfile {
    VesselProfile {
        name: "Venture".into(),
        ship_type_id: VENTURE_TYPE_ID,
        modules: vec![MiningModule {
            type_id: MINER_I_TYPE_ID,
            quantity: 2,
        }],
        mining_hold: CubicMetres(decimal(5000.0)),
        mining_skill: 5,
        mining_frigate_skill: 5,
        upgrade_type_id: None,
        fleet_yield_bonus: Percent::ZERO,
        manual_yield_m3_per_minute: None,
        source: ValueSource::Static,
    }
}

#[test]
fn unit_value_per_volume() {
    let value = OreValuation {
        ore: ore(),
        quote: PriceQuote {
            type_id: 1230,
            unit_price: Isk(decimal(20.0)),
            location_id: None,
            freshness: Freshness::Fresh,
            completeness: Completeness::Complete,
            kind: ValuationKind::Reference,
        },
        available_units: None,
        confirmed_available: false,
    };
    assert_eq!(value.isk_per_m3(), Some(decimal(200.0)));
}
#[test]
fn executable_orders_respect_quantity_minimum_and_location() {
    let orders = vec![
        BuyOrder {
            price: Isk(decimal(10.0)),
            remaining: 50,
            minimum: 100,
            location_id: 1,
            range: OrderRange::Station,
        },
        BuyOrder {
            price: Isk(decimal(9.0)),
            remaining: 80,
            minimum: 10,
            location_id: 2,
            range: OrderRange::Station,
        },
        BuyOrder {
            price: Isk(decimal(8.0)),
            remaining: 100,
            minimum: 1,
            location_id: 3,
            range: OrderRange::Jumps(2),
        },
    ];
    let value = executable_buy_value(
        120,
        &orders,
        SaleContext {
            station_id: 2,
            system_id: 10,
            order_system_id: 11,
            jumps_to_order: 2,
        },
    );
    assert_eq!(value.units_executed, 120);
    assert_eq!(value.gross.0, decimal(1040.0));
    assert!(value.complete);
}
#[test]
fn incomplete_orders_are_not_reference_fallback() {
    let value = executable_buy_value(
        100,
        &[],
        SaleContext {
            station_id: 1,
            system_id: 1,
            order_system_id: 1,
            jumps_to_order: 0,
        },
    );
    assert_eq!(value.units_executed, 0);
    assert!(!value.complete);
    assert_eq!(value.average_unit_price, None);
}
#[test]
fn venture_miner_one_reference_yield() {
    let value = venture_yield(&profile()).unwrap();
    assert_eq!(value.per_cycle.0, decimal(62.5));
    assert_eq!(value.per_minute.0, decimal(250.0));
    assert_eq!(value.per_hour.0, decimal(15000.0));
    assert_eq!(value.fill_time, Seconds(1200));
}
#[test]
fn miner_two_and_upgrade_are_multiplicative_once() {
    let mut p = profile();
    p.modules = vec![MiningModule {
        type_id: MINER_II_TYPE_ID,
        quantity: 2,
    }];
    p.upgrade_type_id = Some(MINING_LASER_UPGRADE_I);
    assert_eq!(venture_yield(&p).unwrap().per_cycle.0, decimal(103.125));
}
#[test]
fn unsupported_hull_and_module_are_explicit() {
    let mut p = profile();
    p.ship_type_id = 1;
    assert!(matches!(
        venture_yield(&p),
        Err(MiningError::Unsupported(_))
    ));
    let mut p = profile();
    p.modules[0].type_id = 999;
    assert!(matches!(
        venture_yield(&p),
        Err(MiningError::Unsupported(_))
    ));
}
#[test]
fn manual_override_is_supported() {
    let mut p = profile();
    p.manual_yield_m3_per_minute = Some(CubicMetres(decimal(300.0)));
    assert_eq!(venture_yield(&p).unwrap().per_hour.0, decimal(18000.0));
}
#[test]
fn session_accounts_travel_unloading_and_partial_hold() {
    let input = PlanInput {
        duration: Seconds(3600),
        travel: Seconds(600),
        unload: Seconds(60),
        uptime: Percent(decimal(100.0)),
        hold: CubicMetres(decimal(1000.0)),
        yield_per_minute: CubicMetres(decimal(100.0)),
        ores: vec![OreMix {
            ore: ore(),
            fraction: Percent(decimal(100.0)),
            unit_price: Isk(decimal(20.0)),
        }],
        sales_tax: Percent(decimal(5.0)),
        facility_fee: Percent::ZERO,
    };
    let plan = plan_session(&input).unwrap();
    assert_eq!(plan.unloading_trips, 4);
    assert_eq!(plan.mining_time, Seconds(2760));
    assert_eq!(plan.mined_volume.0, decimal(4600.0));
    assert_eq!(plan.ores[0].quantity, 46000);
    assert_eq!(plan.net.0, decimal(874000.0));
}
#[test]
fn short_session_keeps_partial_hold() {
    let mut input = PlanInput {
        duration: Seconds(300),
        travel: Seconds(60),
        unload: Seconds(60),
        uptime: Percent(decimal(50.0)),
        hold: CubicMetres(decimal(1000.0)),
        yield_per_minute: CubicMetres(decimal(120.0)),
        ores: vec![OreMix {
            ore: ore(),
            fraction: Percent(decimal(100.0)),
            unit_price: Isk(decimal(1.0)),
        }],
        sales_tax: Percent::ZERO,
        facility_fee: Percent::ZERO,
    };
    let p = plan_session(&input).unwrap();
    assert_eq!(p.mined_volume.0, decimal(240.0));
    assert_eq!(p.unloading_trips, 0);
    input.duration = Seconds(0);
    assert_eq!(plan_session(&input).unwrap().mined_volume.0, Decimal::ZERO);
}
#[test]
fn raw_compressed_refined_respect_portions_efficiency_and_access() {
    let prices = HashMap::from([(34, Isk(decimal(5.0)))]);
    let ore = ore();
    let result = compare_processing(ProcessingInput {
        ore: &ore,
        quantity: 250,
        raw_price: Some(Isk(decimal(10.0))),
        compressed_price: Some(Isk(decimal(12.0))),
        material_prices: &prices,
        reprocessing_efficiency: Percent(decimal(50.0)),
        has_compression: true,
        has_reprocessing: true,
        fee: Percent::ZERO,
    });
    assert!(matches!(result.raw,ProcessingValue::Available{gross:Isk(x),..} if x==decimal(2500.0)));
    assert!(
        matches!(result.refined,ProcessingValue::Available{gross:Isk(x),..} if x==decimal(2000.0))
    );
    let result = compare_processing(ProcessingInput {
        ore: &ore,
        quantity: 50,
        raw_price: None,
        compressed_price: None,
        material_prices: &prices,
        reprocessing_efficiency: Percent(decimal(50.0)),
        has_compression: false,
        has_reprocessing: false,
        fee: Percent::ZERO,
    });
    assert!(matches!(result.compressed, ProcessingValue::Unavailable(_)));
    assert!(matches!(result.refined, ProcessingValue::Unavailable(_)));
}
#[test]
fn upgrade_payback_uses_explicit_value() {
    let u = compare_upgrade(
        CubicMetres(decimal(1000.0)),
        Decimal::ONE,
        decimal(1.1),
        decimal(100.0),
        Isk(decimal(100000.0)),
        true,
        None,
    )
    .unwrap();
    assert_eq!(u.additional_revenue_per_hour.0, decimal(10000.0));
    assert_eq!(u.payback, Some(Seconds(36000)));
    assert_eq!(u.fitting_feasibility, None);
}
#[test]
fn ledger_sync_is_idempotent_and_aggregates() {
    let key = LedgerKey {
        character_id: 1,
        date: "2026-12-01".into(),
        system_id: 30000142,
        type_id: 1230,
    };
    let mut book = LedgerBook::default();
    book.synchronize([LedgerEntry {
        key: key.clone(),
        quantity: 100,
    }]);
    book.synchronize([LedgerEntry { key, quantity: 120 }]);
    assert_eq!(book.len(), 1);
    let summary = book.aggregate(
        &HashMap::from([(1230, CubicMetres(decimal(0.1)))]),
        &HashMap::from([(1230, Isk(decimal(20.0)))]),
    );
    assert_eq!(summary.total_volume.0, decimal(12.0));
    assert_eq!(summary.current_reference_value.0, decimal(2400.0));
}
#[test]
fn session_tracking_rejects_duplicates() {
    let mut tracker = SessionTracker::default();
    tracker.start(100).unwrap();
    assert!(tracker.start(101).is_err());
    let done = tracker.stop(200).unwrap();
    assert_eq!(done.stopped_at, Some(200));
    assert!(tracker.stop(300).is_err());
}
#[test]
fn ore_ranking_supports_net() {
    let make = |name: &str, price: f64| OreValuation {
        ore: Ore {
            name: name.into(),
            ..ore()
        },
        quote: PriceQuote {
            type_id: 1,
            unit_price: Isk(decimal(price)),
            location_id: None,
            freshness: Freshness::Cached,
            completeness: Completeness::Partial,
            kind: ValuationKind::RegionalIndicative,
        },
        available_units: None,
        confirmed_available: false,
    };
    let ranked = rank_ores(
        vec![make("A", 10.0), make("B", 20.0)],
        RankBy::Net,
        Percent(decimal(10.0)),
    );
    assert_eq!(ranked[0].ore.name, "B");
}
