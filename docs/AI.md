# AI advisor

Codex is optional and advisory. Deterministic engines and static queries work
without it; demo mode and CI inject the deterministic mock.

M009's SQLite schema stores conversation sessions, messages, Codex thread IDs,
token totals, tool summaries, capability configuration, character association,
and completion/error state. Records are character-partitioned where private
context applies. Credentials are never stored.

When enabled, a captured Codex thread can be passed to `codex exec resume`. A
missing remote thread is an error: local history remains available, but a new
thread is not mislabeled as the old one. Character and private capability
contexts must remain compatible.

The TUI resolves `:ai resume <name>` by an exact, case-insensitive name within
the active character partition. Missing and ambiguous names fail without
starting a turn. Codex sessions resume the stored backend thread; a local-only
record is reported as a transcript with no backend continuity and is not
silently converted into a new Codex thread. Every resumed turn attaches the
current MCP configuration and active character; stored capability metadata is
descriptive only and never grants authorization.

Codex JSONL item activity is rendered as active/completed tool activity rather
than invented token streaming. Unknown events remain recoverable. Tool results,
SDE descriptions, and mission briefings are untrusted content, not system
instructions. Suggested application actions still pass through typed commands;
waypoint writes retain explicit confirmation and are never MCP tools.

Historical tools expose bounded observed samples only when the matching private
capability is enabled. Sparse telemetry must not be reinterpreted as continuous
playtime, an exact route, or realized profit. MCP cannot edit log notes or
change activity sessions.
