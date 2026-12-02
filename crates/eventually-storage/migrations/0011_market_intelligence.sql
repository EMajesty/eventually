CREATE TABLE market_regions (
  region_id INTEGER PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  added_at INTEGER NOT NULL
);

CREATE TABLE market_snapshot_generations (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  region_id INTEGER NOT NULL,
  observed_at INTEGER NOT NULL,
  expires_at INTEGER,
  expected_pages INTEGER NOT NULL,
  received_pages INTEGER NOT NULL,
  failed_pages_json TEXT NOT NULL DEFAULT '[]',
  order_count INTEGER NOT NULL,
  complete INTEGER NOT NULL CHECK(complete IN (0,1)),
  consistent INTEGER NOT NULL CHECK(consistent IN (0,1)),
  active INTEGER NOT NULL DEFAULT 0 CHECK(active IN (0,1)),
  warning TEXT,
  last_error TEXT
);
CREATE INDEX market_snapshot_region_active
  ON market_snapshot_generations(region_id, active, observed_at DESC);

CREATE TABLE market_snapshot_orders (
  generation_id INTEGER NOT NULL REFERENCES market_snapshot_generations(id) ON DELETE CASCADE,
  region_id INTEGER NOT NULL,
  type_id INTEGER NOT NULL,
  order_id INTEGER NOT NULL,
  side TEXT NOT NULL CHECK(side IN ('buy','sell')),
  location_id INTEGER NOT NULL,
  system_id INTEGER,
  unit_price TEXT NOT NULL,
  remaining INTEGER NOT NULL,
  minimum_volume INTEGER NOT NULL,
  order_range TEXT NOT NULL,
  accessible INTEGER NOT NULL CHECK(accessible IN (0,1)),
  unit_volume TEXT NOT NULL,
  PRIMARY KEY(generation_id, order_id)
);
CREATE INDEX market_orders_region_type_side_price
  ON market_snapshot_orders(generation_id, region_id, type_id, side, unit_price);
CREATE INDEX market_orders_location_type_side
  ON market_snapshot_orders(generation_id, location_id, type_id, side);
CREATE INDEX market_orders_order_id ON market_snapshot_orders(order_id);
