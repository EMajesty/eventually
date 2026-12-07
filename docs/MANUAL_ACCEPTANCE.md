# v0.1.0-alpha manual acceptance

This is the owner-run live matrix. Automated tests prove deterministic domain,
storage, protocol, rendering, and loopback behavior; they do not prove EVE SSO,
production SDE delivery, live prices, real Codex, or an in-game waypoint.
Record command output, date, platform, and whether the result is live or demo.
Do not record tokens, callback codes, prompts containing private data, or full
credential paths.

## Automated gate

Run from the repository root:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
nix flake check
```

Expected: all commands exit zero. The Nix check must build the default package
and expose it as the default app. CI performs the same Rust and Nix gates.

## Fresh install and demo

```bash
nix run . -- --demo
cargo run -p eventually-cli -- --demo ask "Explain mining"
```

Expected: the TUI starts without credentials or network; the headless command
prints a clearly labeled deterministic response; `:q` exits cleanly.

## Live setup and synchronization (owner required)

1. Copy `docs/config.example.toml`, set a real User-Agent and client ID, and
   run `eventually doctor auth`, `eventually doctor esi`, and `eventually doctor sde`.
2. Run `:login`, complete SSO, select the character with `Space c`, and run
   `:refresh`. Expected: character/location/ship data is visibly separate from
   the manually selected planning system; failures preserve cached data.
3. Run `eventually sde install`, `eventually sde status`, then offline
   `eventually item "Rifter"` and `eventually route Jita Tungna`. Expected:
   immutable release activation and offline results.
4. In the TUI run `:region The Forge`, `:market refresh The Forge`,
   `:market coverage`, and `:trade discover --budget 10m --cargo 400 --jumps 8
   --highsec`. Expected: coverage reports completeness; opportunities include
   provenance/assumptions and never claim guaranteed profit.

## Gameplay workflow checks (owner required)

Run and inspect the limitations shown by each workflow:

```text
:mine plan --duration 60m
:fit import <fixture-or-owner EFT file>
:fit validate <fixture-or-owner EFT file>
eventually industry blueprint "<blueprint name>" --runs 1
:route Jita Tungna
:system Jita
:nearby --jumps 3
```

Expected: mining uses explicit assumptions; EFT validation does not infer an
active fit; manufacturing reports materials, fees, and time; routes obey the
configured hard constraints; no workflow sends a gameplay command.

For a waypoint write, first enable the setting and reauthorize the character.
Then use exactly `:waypoint set <system> confirm` or
`:waypoint append <system> confirm`. Expected: a confirmation is required,
the request is recorded, and an uncertain HTTP result is not retried. Verify
the result in the EVE client; EVENTUALLY has no client-route readback.

## Codex, MCP, persistence, and narrow terminal (owner required)

```bash
eventually doctor ai
eventually doctor mcp
eventually mcp tools
```

Expected: Codex is found; MCP lists only bounded read-only tools. With
`mcp.enabled = true`, run a real Codex request that invokes a public tool and
verify the response identifies local/cached provenance. Enable one private
group only after character authorization; verify the tool is unavailable both
before authorization and for a different active character. Never treat a tool
list alone as proof of private access.

Create an advisor session with `:ask`, quit, restart, and use the finder or
`:ai sessions` to locate the persisted session. Run `:ai resume <name>`.
Expected: the exact session is selected for the active character, its local
transcript is restored, and Codex receives `exec resume <stored-thread>` when
the backend thread is available. A missing/ambiguous name, deleted backend
thread, unavailable backend, cancellation, or capability revocation must leave
the stored transcript intact and must not claim continuity. Stored capability
metadata must not restore authorization; verify a revoked private capability
is absent on the resumed turn. Live owner-only verification remains pending.

Resize the terminal below 32×20, then back above 100×20 while an operation is
running. Expected: the TooSmall view is safe, and state, scroll, history, and
async work survive the resize.

## Sign-off

Mark each owner-required item separately as pass, fail, or blocked with a short
redacted observation. A live result must never be inferred from a fixture,
cache, or automated test.
