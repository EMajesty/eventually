# Troubleshooting

Start with redacted readiness output:

```bash
eventually doctor
eventually doctor auth
eventually doctor esi
eventually doctor sde
eventually doctor ai
eventually doctor mcp
```

## Common failures

- **Codex not found** — install Codex or set `ai.codex_executable` to its
  absolute path. `--demo` uses the deterministic mock and does not need it.
- **SSO says `set auth.client_id`** — register your own native/desktop EVE app,
  configure the exact callback in [AUTH](AUTH.md), and retry `:login`.
- **Callback cannot bind** — stop the process using port 8765 or register and
  configure another loopback port consistently.
- **Missing scopes** — run `:auth scopes`, then `:auth renew`; waypoint writes
  additionally require `navigation.waypoint_enabled = true`.
- **SDE not installed** — run `eventually sde check` and
  `eventually sde install`. A failed update preserves the previous database.
- **Market discovery says no complete snapshot** — select each required region,
  run `:market refresh <region>`, then verify `:market coverage`. MCP never
  refreshes ESI itself.
- **MCP is not discoverable** — set `mcp.enabled = true`, ensure
  `mcp.executable` points to the same EVENTUALLY binary, and run
  `eventually mcp tools`. Stdout from `eventually mcp serve` must remain JSONL.
- **Private MCP tools are absent** — configure the private capability name and
  authorize/select a character. A capability setting never grants access by
  itself.
- **Conversation resume does not start** — the conversation is persisted and
  searchable, but the current `:ai resume` command requires the advisor session
  picker; use a new `:ask` while this alpha limitation is being accepted.
- **Terminal is too small** — enlarge to at least 32×20. EVENTUALLY preserves
  state, scroll, and background work while showing the recovery view.

## Data safety

Exit EVENTUALLY before manual recovery. Copy the relevant XDG state/data files,
including SQLite `-wal` and `-shm` files. Do not delete the database or
credential directory to “fix” a migration or auth error; report the diagnostic
with the original files retained. Tokens and prompts should never be pasted
into bug reports.
