CREATE TABLE system_activity_observations (
  system_id INTEGER NOT NULL,
  source_timestamp INTEGER NOT NULL,
  fetched_at INTEGER NOT NULL,
  ship_kills INTEGER,
  pod_kills INTEGER,
  npc_kills INTEGER,
  jumps INTEGER,
  PRIMARY KEY(system_id, source_timestamp)
);
CREATE INDEX system_activity_recent ON system_activity_observations(system_id, source_timestamp DESC);
CREATE TABLE navigation_bookmarks (
  system_id INTEGER PRIMARY KEY NOT NULL,
  name TEXT NOT NULL,
  added_at INTEGER NOT NULL
);
CREATE TABLE waypoint_requests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  character_id INTEGER NOT NULL,
  destination_id INTEGER NOT NULL,
  destination_name TEXT NOT NULL,
  mode TEXT NOT NULL CHECK(mode IN ('replace','append','prepend')),
  status TEXT NOT NULL CHECK(status IN ('accepted','failed','uncertain','cancelled')),
  requested_at INTEGER NOT NULL,
  diagnostic TEXT
);
