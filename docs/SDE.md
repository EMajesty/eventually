# Static Data Export

## Official source and format

EVENTUALLY uses CCP's SDE-over-HTTP service at
`https://sde.evetech.net/tranquility/latest/`. `latest` redirects to an
immutable timestamped release. Its manifest records the build, release date,
file sizes and SHA-256 digests. Tables are offered as gzip-compressed JSON
Lines and FlatBuffers; EVENTUALLY streams JSONL and does not assume the legacy
YAML layout. Every table URL is pinned to the resolved immutable release.

The service retains the current and previous release. EVENTUALLY never
downloads this large dataset at startup.

## Lifecycle

    eventually sde check
    eventually sde install
    eventually sde status

TUI equivalents are `:sde check`, `:sde install`, `:sde update`, and
`:sde cancel`; `Space u` opens management. Work runs asynchronously while
input, ESI, authentication, and AI continue. A replacement SQLite database is
built beside the live database, imported transactionally, integrity checked,
and renamed into place only after success. Cancellation or failure preserves
the previous working database.

The file is `$XDG_STATE_HOME/eventually/universe.sqlite3`, separate from the
dynamic ESI cache and credentials. Updating needs room for downloaded source
tables, the existing database, and a replacement. Size varies by release; a
complete production download was intentionally not performed in CI.

## Coverage and schema

Schema version 1 stores categories, groups, market groups, item types, dogma
attributes/effects, type dogma, skill requirements, regions, constellations,
systems, stargates, NPC stations/corporations/factions/agents, blueprints,
manufacturing inputs/outputs/times, reprocessing materials, compression
relationships, and type bonuses.
Stable CCP numeric IDs are join keys. Name indexes and FTS5 support offline
exact, case-insensitive, prefix, and fuzzy-ranked search without loading the
database into memory.

Typed queries expose curated item attributes, recursive skill prerequisites
with deduplication and cycle protection, character requirement evaluation,
adjacency and N-jump traversal, blueprint quantities, and reprocessing output
per official portion size. Ship data is base data, not fitted or
character-adjusted data.

Some records do not supply a localized station name or complete agent
relationship. EVENTUALLY leaves these unresolved rather than fabricating
them. Advanced dogma data remains inspectable in SQLite. ESI route lookup is
not replaced; custom routing remains M007.

## Offline behavior, AI, and attribution

Installed static queries work offline. Prices, orders, character data, and
activity remain dynamic ESI data with separate freshness. Static context is
sent to Codex only on an explicit AI request when context attachment is
enabled; it is bounded and labeled as official base data.

EVE Online and the EVE logo are registered trademarks of CCP hf. The SDE is
distributed by CCP under its developer terms. EVENTUALLY does not commit or
redistribute the full dataset.

Official references:

- <https://developers.eveonline.com/docs/services/static-data/>
- <https://developers.eveonline.com/blog/the-sde-over-http-static-data-dynamically>
- <https://sde.evetech.net/tranquility/latest/>
