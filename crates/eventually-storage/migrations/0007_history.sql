CREATE TABLE historical_observations(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER,
 kind TEXT NOT NULL,
 entity_id INTEGER,
 source_key TEXT NOT NULL,
 source_timestamp INTEGER NOT NULL,
 retrieved_at INTEGER NOT NULL,
 completeness TEXT NOT NULL,
 value TEXT NOT NULL,
 UNIQUE(character_id,kind,entity_id,source_key,source_timestamp,value)
);
CREATE INDEX history_observation_lookup ON historical_observations(character_id,kind,source_timestamp DESC);
CREATE UNIQUE INDEX history_observation_dedupe ON historical_observations(COALESCE(character_id,-1),kind,COALESCE(entity_id,-1),source_key,source_timestamp,value);

CREATE TABLE career_events(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER,
 dedupe_key TEXT NOT NULL UNIQUE,
 category TEXT NOT NULL,
 occurred_at INTEGER NOT NULL,
 title TEXT NOT NULL,
 detail TEXT NOT NULL,
 entity_id INTEGER,
 observed INTEGER NOT NULL,
 source_observation_id INTEGER REFERENCES historical_observations(id) ON DELETE SET NULL
);
CREATE INDEX career_event_timeline ON career_events(character_id,occurred_at DESC);

CREATE TABLE captain_log_entries(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 created_at INTEGER NOT NULL,
 updated_at INTEGER NOT NULL,
 category TEXT NOT NULL,
 title TEXT NOT NULL,
 body TEXT NOT NULL,
 entity_kind TEXT,
 entity_id INTEGER
);
CREATE INDEX captain_log_timeline ON captain_log_entries(character_id,created_at DESC);

CREATE TABLE activity_sessions(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 kind TEXT NOT NULL,
 label TEXT NOT NULL,
 started_at INTEGER NOT NULL,
 ended_at INTEGER,
 paused_at INTEGER,
 paused_seconds INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL,
 start_system_id INTEGER,
 end_system_id INTEGER,
 start_wallet TEXT,
 end_wallet TEXT,
 attributed_revenue TEXT,
 attributed_cost TEXT,
 notes TEXT NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX one_active_session_per_character ON activity_sessions(character_id) WHERE state IN ('running','paused');
CREATE INDEX activity_session_history ON activity_sessions(character_id,started_at DESC);
