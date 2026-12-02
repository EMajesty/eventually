# Mission assistance

EVENTUALLY cannot access the ordinary EVE NPC mission journal or objective progress. Mission records, status, and checklists are local, user-owned records and are never presented as synchronized game state.

## Workflow

1. Run `:mission new`.
2. Paste a multiline briefing. Bracketed paste preserves Unicode and newlines; input is limited to 1 MiB.
3. Review it and run `:mission add <name>`.
4. Add checklist rows with `:mission objective add <description>` and complete one with `:mission objective done <number>`.
5. Use `:item`, `:agent`, `:market`, and `:route` for deterministic cross-checks.
6. Finish with `:mission complete`; archive with `:mission archive`. Deletion requires `:mission delete confirm`.

Briefings can instead be loaded with `:mission import <UTF-8-file>`. Pasted and imported text is untrusted data. AI context wraps it in an explicit untrusted-data boundary and is attached only when private context is enabled and the user invokes AI. `:mission research <name>` starts explicit source-seeking research; output is interpretation and is not saved as verified objectives automatically.

## Data, sources, and agents

Records retain manual, official-static, observed-character, or AI-interpretation provenance. Source references carry URL, retrieval time, and verification state. The schema supports concise attributed knowledge summaries; automated wiki scraping and redistributed wiki copies are intentionally absent. Prefer official CCP sources and attach concise, attributed community notes only through an explicit workflow.

Agent identity, level, corporation, faction, station, and system come from the installed official SDE. Nearby location or an SDE record does not establish accessibility. Character standings integration is not implemented, so accessibility is shown as unknown.

Mission and goal rows are partitioned by character ID. Records created with no active character use local owner ID `0`; switching characters cannot expose another character's records.

## Limitations

- Structured AI extraction is not persisted automatically; generated drafts require manual review and entry.
- Required-item and reward fields exist in the domain/schema, but the current TUI focuses on briefing and objectives.
- Agent division names, standings-based accessibility, nearby-agent routes, knowledge editing/export, and completed-archive browsing have incomplete UI.
