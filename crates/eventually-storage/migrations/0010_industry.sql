CREATE TABLE industry_plans(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 name TEXT NOT NULL,
 target_type_id INTEGER NOT NULL,
 plan_json TEXT NOT NULL,
 created_at INTEGER NOT NULL,
 updated_at INTEGER NOT NULL,
 archived INTEGER NOT NULL DEFAULT 0,
 UNIQUE(character_id,name)
);
CREATE INDEX industry_plans_character ON industry_plans(character_id,archived,name);

CREATE TABLE industry_job_observations(
 character_id INTEGER NOT NULL,
 job_id INTEGER NOT NULL,
 status TEXT NOT NULL,
 source_timestamp INTEGER NOT NULL,
 payload_json TEXT NOT NULL,
 observed_at INTEGER NOT NULL,
 PRIMARY KEY(character_id,job_id,status,source_timestamp)
);
CREATE INDEX industry_jobs_character ON industry_job_observations(character_id,observed_at DESC);

CREATE TABLE manual_blueprints(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 blueprint_type_id INTEGER NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('original','copy','hypothetical')),
 material_efficiency INTEGER NOT NULL,
 time_efficiency INTEGER NOT NULL,
 remaining_runs INTEGER,
 location_id INTEGER,
 note TEXT NOT NULL DEFAULT '',
 UNIQUE(character_id,id)
);
