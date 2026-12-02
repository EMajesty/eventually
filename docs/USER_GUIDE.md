# Gameplay workflow guide

## First run

Run `eventually doctor` or open the TUI and enter `:doctor`. Authentication,
the SDE, Codex and waypoint access are reported independently; optional
features are not treated as startup failures. Configure an EVE application and
use `:login` for character data. Use `:sde install` explicitly for offline
entity search and local routing.

## Find and connect information

Press `Space /` and type a page or entity name. Results come from local indexes
and do not call ESI per keystroke. Press Enter to open a result. Press
`Space Space` over a selected entity for applicable actions such as item market
view, system intelligence/route planning, bookmarking, or bounded AI context.
Use Ctrl+o/Ctrl+i for semantic back/forward history; terminals that encode
Ctrl+i as Tab cannot distinguish forward-history from next-panel, so use the
finder or commands as the portable alternative.

## Mining

Open with `Space n`, then use `:mine profile`, `:mine ores`, and
`:mine plan --duration 60m --ore Veldspar`. Values show provenance and
completeness. The supported Venture baseline is deterministic and deliberately
excludes critical successes and unsupported fitting effects. Confirm ore
availability and facility access manually.

## Trading

Open with `Space m`. Select an item and region, inspect orders/history, configure
manual budget/cargo assumptions, then run `:trade scan`. Current scanning is a
bounded selected-item workflow, not an exhaustive regional optimizer. Inspect
route, completeness, quantities and fees before acting; EVENTUALLY never places
orders.

## Navigation and waypoints

Select a planning system independently of the character's reported location,
then run `:route <destination>`, optionally `--highsec` or `--risk-aware`.
Use `:nearby --jumps 5` and bookmarks for exploration. Risk is relative and
aggregate, never a safety guarantee. Waypoint permission is opt-in and every
write requires the repeated `confirm` command documented in
[NAVIGATION.md](NAVIGATION.md).

## Offline operation

Static entity inspection and local routes work with an installed SDE. Cached
ESI data remains labeled cached, stale or offline. Missing data is not displayed
as zero, and demo data appears only under explicit `--demo` mode.
