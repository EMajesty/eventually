CREATE TABLE IF NOT EXISTS mining_ledger (
 character_id INTEGER NOT NULL, date TEXT NOT NULL, system_id INTEGER NOT NULL,
 type_id INTEGER NOT NULL, quantity INTEGER NOT NULL,
 PRIMARY KEY(character_id,date,system_id,type_id)
);
CREATE TABLE IF NOT EXISTS mining_sessions (
 id INTEGER PRIMARY KEY AUTOINCREMENT, character_id INTEGER NOT NULL,
 started_at INTEGER NOT NULL, stopped_at INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS one_active_mining_session
 ON mining_sessions(character_id) WHERE stopped_at IS NULL;
CREATE TABLE IF NOT EXISTS mining_notes (
 system_id INTEGER PRIMARY KEY, note TEXT NOT NULL, available_type_ids TEXT NOT NULL,
 updated_at INTEGER NOT NULL
);
