# Quickstart

This guide gets a new installation to a useful offline or live state. EVENTUALLY
stores configuration under `$XDG_CONFIG_HOME/eventually` and mutable state under
`$XDG_STATE_HOME/eventually` (normally `~/.config` and `~/.local/state`). Copy
these files before attempting recovery; SQLite `-wal` and `-shm` companions are
part of the state.

## Install and verify

From a checkout, use Nix:

```bash
nix run . -- --demo
```

From a checkout:

```bash
nix develop
nix run . -- --demo
```

The demo is offline, needs no EVE or Codex credentials, and labels synthetic
telemetry. Press `Space`, then `a`; enter `:ask Explain mining`; press Enter;
exit with `:q`. Verify the headless path with:

```bash
cargo run -p eventually-cli -- --demo ask "Explain mining"
```

## Configure a live installation

```bash
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/eventually"
cp docs/config.example.toml "${XDG_CONFIG_HOME:-$HOME/.config}/eventually/config.toml"
eventually doctor
```

The default AI backend is Codex. Install and authenticate Codex separately;
EVENTUALLY never changes the global Codex configuration. `eventually doctor ai`
must report the executable as ready. For a live EVE character, register a
native/desktop application with the exact loopback callback
`http://localhost:8765/callback`, set `auth.client_id`, then run `:login`.
Only enable waypoint or private industry scopes when they are needed, and run
`:auth renew` after changing scopes.

Install the official SDE explicitly; it is not downloaded at startup:

```bash
eventually sde check
eventually sde install
eventually sde status
eventually item "Rifter"
eventually route Jita Tungna
```

Select a region and refresh its market snapshot from the TUI with
`:region The Forge`, then `:market refresh The Forge`. Inspect coverage with
`:market coverage` and run bounded discovery with
`:trade discover --budget 10m --cargo 400 --jumps 8 --highsec`.

## Codex MCP

Set `mcp.enabled = true` and, when needed, set `mcp.executable` to the
installed binary. Check the registry before launching Codex:

```bash
eventually doctor mcp
eventually mcp tools
```

MCP is local stdio and read-only. Private groups require both explicit config
and an active authorized character. See [MCP](MCP.md), [AUTH](AUTH.md), and the
[manual acceptance matrix](MANUAL_ACCEPTANCE.md) for owner-run live checks.
