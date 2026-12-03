# Performance diagnostics

Performance checks are diagnostics, not contractual latency guarantees. Results depend on
hardware, SQLite, filesystem state, SDE size, and configured scan budgets. The application
always bounds market scans; it does not continuously download all regions.

## M015C reference run

Measured on 2026-12-03 on Linux 7.3.0, an AMD Ryzen 7 7800X3D (8 cores/16 threads),
30 GiB RAM. Rust release artifacts use the pinned workspace dependencies. Market rows are
synthetic and imported through the production transactional snapshot activation path into an
in-memory SQLite database.

| Workload | Result |
| --- | ---: |
| 10,000-order snapshot import | 336 ms |
| Indexed type query after 10,000-order import | 2.788 ms (100 rows) |
| 100,000-order snapshot import | 4.265 s |
| Indexed type query after 100,000-order import | 28.199 ms (1,000 rows) |
| Release CLI cold `--help` startup | 40 ms |
| Release CLI warm `--help` startup | 10 ms |
| Stripped status (unstripped workspace binary) | 21,709,768 bytes |

These are cold debug-test measurements and intentionally conservative. The 100,000-row
result shows that import cost is currently dominated by per-row SQLite insertion. It is
acceptable for an explicit bounded refresh, but remains a post-alpha optimization candidate.
No idle polling was added for M015; the TUI continues to redraw only for input, ticks, or
asynchronous events.

CLI startup was measured with zsh's built-in `time` and therefore has 10 ms resolution. A
repeatable non-interactive idle CPU/RSS measurement was not available because the TUI requires
a real terminal; no idle resource claim is made for this release candidate.

Reproduce the storage measurements:

```bash
cargo test -p eventually-storage benchmark_market_snapshot_ -- --ignored --nocapture
```

Measurements must not be extrapolated to a complete live ESI region without accounting for
network pagination, rate limiting, and snapshot consistency.
