CREATE TABLE operation_plans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    character_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    plan_json TEXT NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    recalculated_at INTEGER,
    archived INTEGER NOT NULL DEFAULT 0,
    activity_session_id INTEGER,
    UNIQUE(character_id, name)
);
CREATE INDEX operation_plans_character ON operation_plans(character_id, archived, created_at DESC);
