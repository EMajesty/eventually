CREATE TABLE ai_sessions(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 name TEXT NOT NULL,
 codex_thread_id TEXT,
 character_id INTEGER,
 created_at INTEGER NOT NULL,
 last_activity_at INTEGER NOT NULL,
 capabilities_json TEXT NOT NULL DEFAULT '[]',
 input_tokens INTEGER NOT NULL DEFAULT 0,
 output_tokens INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL DEFAULT 'active',
 last_error TEXT
);
CREATE INDEX ai_sessions_character_activity ON ai_sessions(character_id,state,last_activity_at DESC);
CREATE TABLE ai_messages(id INTEGER PRIMARY KEY AUTOINCREMENT,session_id INTEGER NOT NULL REFERENCES ai_sessions(id) ON DELETE CASCADE,role TEXT NOT NULL,content TEXT NOT NULL,created_at INTEGER NOT NULL);
CREATE TABLE ai_tool_activity(id INTEGER PRIMARY KEY AUTOINCREMENT,session_id INTEGER NOT NULL REFERENCES ai_sessions(id) ON DELETE CASCADE,tool_name TEXT NOT NULL,status TEXT NOT NULL,summary TEXT NOT NULL DEFAULT '',duration_ms INTEGER,freshness TEXT,warnings TEXT NOT NULL DEFAULT '',created_at INTEGER NOT NULL);
