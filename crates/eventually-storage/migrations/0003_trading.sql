CREATE TABLE trade_watchlist (
  type_id INTEGER PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  added_at INTEGER NOT NULL
);
CREATE TABLE trade_checklist (
  type_id INTEGER NOT NULL,
  route_key TEXT NOT NULL,
  quantity INTEGER NOT NULL CHECK(quantity > 0),
  acquired INTEGER NOT NULL DEFAULT 0 CHECK(acquired IN (0,1)),
  delivered INTEGER NOT NULL DEFAULT 0 CHECK(delivered IN (0,1)),
  PRIMARY KEY(type_id, route_key)
);
