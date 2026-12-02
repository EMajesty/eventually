CREATE TABLE missions(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 name TEXT NOT NULL,
 category TEXT,
 level INTEGER,
 briefing TEXT NOT NULL DEFAULT '',
 agent_id INTEGER,
 origin_system_id INTEGER,
 destination_system_id INTEGER,
 rewards TEXT,
 notes TEXT NOT NULL DEFAULT '',
 status TEXT NOT NULL,
 provenance TEXT NOT NULL,
 created_at INTEGER NOT NULL,
 completed_at INTEGER
);
CREATE INDEX missions_character_status ON missions(character_id,status,created_at DESC);
CREATE TABLE mission_objectives(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 mission_id INTEGER NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
 description TEXT NOT NULL,
 completed INTEGER NOT NULL DEFAULT 0,
 provenance TEXT NOT NULL
);
CREATE TABLE mission_sources(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 mission_id INTEGER NOT NULL REFERENCES missions(id) ON DELETE CASCADE,
 url TEXT NOT NULL,
 title TEXT NOT NULL,
 retrieved_at INTEGER NOT NULL,
 verified INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE mission_knowledge(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 canonical_name TEXT NOT NULL COLLATE NOCASE,
 aliases TEXT NOT NULL DEFAULT '',
 summary TEXT NOT NULL,
 mechanics TEXT NOT NULL DEFAULT '',
 hazards TEXT NOT NULL DEFAULT '',
 source_url TEXT NOT NULL,
 retrieved_at INTEGER NOT NULL,
 verification TEXT NOT NULL
);
CREATE INDEX mission_knowledge_name ON mission_knowledge(canonical_name COLLATE NOCASE);
CREATE TABLE personal_goals(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 character_id INTEGER NOT NULL,
 title TEXT NOT NULL,
 description TEXT NOT NULL DEFAULT '',
 priority INTEGER NOT NULL DEFAULT 3,
 target_json TEXT NOT NULL,
 progress REAL NOT NULL DEFAULT 0,
 status TEXT NOT NULL,
 notes TEXT NOT NULL DEFAULT '',
 created_at INTEGER NOT NULL
);
CREATE INDEX goals_character_status ON personal_goals(character_id,status,priority,id);
CREATE TABLE goal_dependencies(goal_id INTEGER NOT NULL REFERENCES personal_goals(id) ON DELETE CASCADE,depends_on_id INTEGER NOT NULL REFERENCES personal_goals(id) ON DELETE CASCADE,PRIMARY KEY(goal_id,depends_on_id));
CREATE TABLE agent_bookmarks(character_id INTEGER NOT NULL,agent_id INTEGER NOT NULL,name TEXT NOT NULL,added_at INTEGER NOT NULL,PRIMARY KEY(character_id,agent_id));
