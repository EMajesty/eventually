# Ship fittings

M014's acquisition service can quote hull/module lists across locations or at
the cheapest single station with complete coverage. Missing prices and route
coverage remain explicit and do not alter simulation results.

Profiles are stored in application SQLite, separated by character and revisioned on each update. A profile records stable SDE type IDs, source provenance, optional EVE fitting ID, notes, assumptions, modules, charges, drones, cargo, and activation state. A saved EVE fitting is not the active ship fitting.

EFT import requires `[Hull, Name]`, exact case-insensitive SDE names, quantities (`xN`), and optional comma-separated charges. Empty-slot markers are accepted. Unknown names produce line diagnostics and are never fuzzily substituted. Export is deterministic and Unicode-safe.

Optional saved-fit retrieval uses `GET /characters/{character_id}/fittings` with explicitly granted `esi-fittings.read_fittings.v1`. EVENTUALLY does not request fitting write permission. Existing characters must add the read capability and run `:auth renew`. Live retrieval remains unverified in CI.

    :fit
    :fit new Venture
    :fit import <file>
    :fit validate
    :fit simulate
    :fit backend
    eventually fit import venture.eft
    eventually fit validate venture.eft
    eventually fit simulate venture.eft

`Space f` opens the adaptive workspace. MCP exposes character-bound `fitting_list` and `fitting_inspect` only when `private-fittings` is enabled. Both are read-only.

The interactive editor and automatic SDE Dogma adapter are partial. Headless resolution uses exact local SDE search and conservative slot-group classification. Valuation primitives exist, but the TUI does not yet orchestrate a complete station order book. No active fit, free cargo space, implants, or fleet boosts are inferred.
