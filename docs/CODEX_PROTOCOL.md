# Codex CLI protocol boundary

M009 re-verified the installed codex-cli 0.146.0. The backend launches the
executable directly, never through a shell, with JSONL output, a read-only
sandbox, no approvals, ephemeral session storage, and a fresh temporary
working directory outside the source repository and user data:

    codex exec --json --skip-git-repo-check --sandbox read-only --ephemeral \
      --color never --config 'approval_policy="never"' --cd TEMP -

The prompt is written to stdin and stdin is closed. Stdout is decoded
incrementally across arbitrary read boundaries while stderr is drained
concurrently. The parser tolerates duplicate object keys (serde_json keeps the
last value), unknown events/items, malformed lines, and multiple assistant
messages. Lines and retained output are bounded. Thread IDs and token usage
including cached and uncached input are retained.

The raw observed fixture is
[observed-0.146.0.jsonl](../fixtures/codex/observed-0.146.0.jsonl). Do not
normalize its duplicate id keys.

Cancellation and timeout kill and reap the child. Nonzero status and EOF
before `turn.completed` are errors. Installed help verifies resume as
`codex exec resume [OPTIONS] [SESSION_ID] [PROMPT]`. The resume parser accepts
JSON and configuration overrides but not the top-level `--sandbox`, `--cd`, or
`--color` flags. EVENTUALLY therefore passes
`-c sandbox_mode=\"read-only\"` and `-c approval_policy=\"never\"` on resume.
A missing remote thread is reported; it is not silently replaced.

Codex 0.146.0 accepts repeated per-invocation `-c` overrides. MCP is supplied
without changing global configuration:

    -c 'mcp_servers.eventually.command="/path/to/eventually"'
    -c 'mcp_servers.eventually.args=["mcp","serve"]'
    -c 'mcp_servers.eventually.startup_timeout_sec=10'

Installed `codex mcp add --help` independently confirms stdio registration as
`codex mcp add NAME -- COMMAND...`. Non-message JSONL item types are retained
as active/completed tool activity, so unknown future MCP items remain safe.

Codex sandboxing is defense in depth, not a security boundary equivalent to a
VM. The child still uses the user's Codex authentication/configuration and may
have network access according to Codex policy. EVENTUALLY does not put tokens,
environment contents, or unrelated files into prompts or diagnostics.
Optional web search is a prompt policy; when configured, M001 passes the
version-supported features.web_search setting, but tool use remains a model
and Codex policy decision.
