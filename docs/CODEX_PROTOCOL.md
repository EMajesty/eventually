# Codex CLI protocol boundary

M001 was verified against codex-cli 0.146.0. The backend launches the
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
before turn.completed are errors. Session resume is deliberately not
implemented: although 0.146.0 exposes codex exec resume, its lifecycle and
isolation semantics need separate verification.

Codex sandboxing is defense in depth, not a security boundary equivalent to a
VM. The child still uses the user's Codex authentication/configuration and may
have network access according to Codex policy. EVENTUALLY does not put tokens,
environment contents, or unrelated files into prompts or diagnostics.
Optional web search is a prompt policy; when configured, M001 passes the
version-supported features.web_search setting, but tool use remains a model
and Codex policy decision.
