# Historical analytics

EVENTUALLY records snapshots only when existing synchronization returns data;
it does not poll ESI more frequently for charts. Records retain source and
retrieval timestamps, completeness, stable entity IDs, and character identity.
A uniqueness key prevents the same cached response from creating duplicates.

Observation kinds cover wallet balance, location, ship, online state, skill
points/levels/queue, mining ledger, wallet journal/transactions, market orders
and prices, system activity, and asset valuations. Collection breadth follows
implemented synchronization paths. An absent row means unobserved, not zero.

Derived events describe changes conservatively. Ship changes do not imply
purchases, sparse locations do not reveal intermediate travel, and skill events
represent observed time ranges. UTC is stored internally; daily buckets apply
the configured display offset. Missing intervals are never interpolated.

Financial history distinguishes cash flow from revenue, realized profit,
inventory estimates, and transfers. Unknown journal references and cost basis
stay unknown. Asset valuation is optional and is never labeled exact net worth.

Retention is configured under `[history]`. Automatic pruning affects source
observations, never user-authored captain's log entries.

    eventually history summary --period 30d
    eventually history wallet --period 30d
    eventually history mining --period 7d
    eventually history sessions

Detailed journal/transaction classification, asset lot matching, and defensible
cost-basis accounting remain partial.
