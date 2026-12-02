# Public ESI and SDE integration

M002 uses public data only. It sends no character token and implements no SSO.
Official references are the [ESI overview](https://developers.eveonline.com/docs/services/esi/overview/),
[API Explorer](https://developers.eveonline.com/api-explorer), and the
[SDE HTTP announcement](https://developers.eveonline.com/blog/the-sde-over-http-static-data-dynamically).

## Compatibility policy

Every ESI request sends `X-Compatibility-Date`. M002 was reviewed against
`2026-11-19`; change this value only after reviewing models and tests against
the current OpenAPI specification. ESI uses its oldest behavior when the
header is absent, so EVENTUALLY never omits it.

At this date static universe routes moved from ESI to the official
`https://sde.evetech.net/tranquility/latest` HTTP service. EVENTUALLY uses ESI
for live public data and name/ID resolution, and SDE HTTP for individual static
system, constellation, region, and type records. It never ingests full tables.

## Supported operations

Live ESI: `GET /status`, system jumps/kills, global market prices, regional
orders and history, public name/ID resolution, and `POST /route`. Regional
orders support caller-bounded pagination. M006 type-filtered scans report page
completeness, can be cancelled, and never continuously mirror whole regions.

Static SDE HTTP: individual `mapRegions`, `mapConstellations`,
`mapSolarSystems`, and `types` JSON records.

## Scheduling, caching, and failures

The client uses a bounded semaphore, per-resource in-flight serialization,
connection/request timeouts, conditional `If-None-Match`, and bounded
exponential backoff with jitter. `429` and legacy `420` responses are retried
within budget; numeric `Retry-After` takes precedence. Successful `Expires`
headers determine cache lifetime. Refresh revalidates rather than aggressively
polling.

SQLite stores one current response per request identity: payload, fetch and
expiry timestamps, last validation, ETag, compatibility date, and last error.
SQLx embeds versioned migrations. A failed refresh retains the last valid
payload. Cache and selected planning system persist at the XDG cache path,
normally `~/.cache/eventually/esi-cache.sqlite3`.

Freshness labels are `LIVE` (new network response), `CACHED` (valid or 304
validated), `STALE` (expired retained data), `REFRESHING`, `OFFLINE`, and
`UNAVAILABLE`. Unavailable is distinct from a reported zero. ESI activity
totals are reporting-window data, not real-time telemetry; zero kills do not
prove safety. Market page one is explicitly incomplete. Routes are advisory.

## Testing and manual smoke tests

CI is offline. Tests use loopback HTTP and temporary/in-memory SQLite:

    cargo test -p eventually-esi
    cargo test -p eventually-storage

Optional manual live tests:

    cargo run -p eventually-cli -- status
    cargo run -p eventually-cli -- system Jita
    cargo run -p eventually-cli -- route Jita Tungna

Base URLs are configurable for staging or local fixtures. Automated tests must
never target live ESI.
