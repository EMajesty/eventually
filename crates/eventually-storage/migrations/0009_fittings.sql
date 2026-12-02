CREATE TABLE fitting_profiles (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  character_id INTEGER,
  name TEXT NOT NULL,
  source TEXT NOT NULL,
  eve_fitting_id INTEGER,
  fitting_json TEXT NOT NULL,
  assumptions_json TEXT NOT NULL DEFAULT '{}',
  notes TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  modified_at INTEGER NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX fitting_profiles_character ON fitting_profiles(character_id, archived, modified_at DESC);
CREATE TABLE fitting_revisions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  fitting_id INTEGER NOT NULL REFERENCES fitting_profiles(id) ON DELETE CASCADE,
  revision INTEGER NOT NULL,
  fitting_json TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(fitting_id, revision)
);
