# Mining intelligence

M014 provides the shared cached acquisition and sale-order service used for
ore ranking and upgrade quotes. Resource availability remains manual; market
coverage never implies live asteroid contents.

M005 covers ordinary asteroid-ore economics and a verified Venture baseline.
Static volumes, portions, material outputs, compression relationships, dogma,
and requirements come from the installed official SDE. Reference prices and
orders come from cached ESI. Skills and the personal ledger require read-only
SSO scopes. Belt contents, active fittings, facility access, and sale location
are never inferred.

All calculators live in `eventually-mining`, use fixed-point decimals, perform
no I/O, and work without AI.

## Supported yield model

The verified model supports Venture (32880), Miner I (483), Miner II (482),
and one Mining Laser Upgrade I/II (22542/28576). Current SDE dogma gives Miner
I/II amounts of 10/15 m³ and a 15-second cycle. Venture has two turrets, a 100%
role yield bonus, and 5% yield per Mining Frigate level. Mining gives 5% turret
yield per level.

    cycle m³ = module count × module amount
             × (1 + 0.05 × Mining)
             × 2.00
             × (1 + 0.05 × Mining Frigate)
             × upgrade multiplier
             × fleet assumption

    m³/minute = cycle m³ × 4
    fill seconds = ceil(hold m³ / (m³/minute / 60))

MLU I/II multipliers are 1.10/1.125. Multiple-upgrade stacking, drones,
implants, residue, probabilistic critical yield, crystals, burst duration,
ice, gas, moon drills, and other hulls are unsupported. A measured manual
yield override supports other fittings without pretending to simulate them.

## Market valuation and ranking

The table reports unit price, volume, ISK/m³, first-page buy volume, source,
freshness, completeness, and manually confirmed availability. Reference prices
are never executable prices. A regional high buy remains indicative until
station/system/jump range proves execution at the sale location.

The executable calculator sorts eligible orders by price and respects range,
minimum volume, remaining quantity, and requested quantity. It reports partial
fills and never substitutes reference data. The TUI fetches one type-filtered
page per ore and labels it partial, respecting ESI scheduling and cache expiry.

## Planning and processing

Plans take duration, yield, uptime, ore fractions, travel, unloading, hold,
price, tax, and fee. Travel is deducted once; unloading only between complete
holds. The final partial hold remains, units round down, and ISK/hour uses the
entire requested duration. Defaults in `[mining]` are explicit assumptions,
not probabilities.

Raw/compressed/refined comparison uses official compression targets, volumes,
reprocessing portions and outputs, supplied executable prices, manual facility
access, efficiency, tax, and fee. Missing access, relationships, quantities,
or prices return `Unavailable`/`Incomplete`. Material output hauling volume is
not yet resolved.

## Ledger, sessions, upgrades, and locations

Ledger rows are upserted by character/date/system/type, preventing duplicate
cumulative synchronization. Daily volume and current valuation are not
realized income. ESI records do not reveal duration, so no historical ISK/hour
is inferred. Explicit local start/stop sessions persist in SQLite.

MLU I payback uses selected ore value, current Venture yield, a regional
first-page acquisition price, Mining Upgrades I, and supported-profile CPU.
Unknown feasibility is labeled. Candidate systems use the offline graph for
distance/security; they do not prove ore, competition, facility access, or
safety.

## Commands

    :mine
    :mine ores
    :mine ore Veldspar
    :mine profile
    :mine plan --duration 60m
    :mine plan --duration 90m --ore Veldspar
    :mine compare Veldspar Scordite
    :mine refine Veldspar
    :mine upgrades
    :mine ledger
    :mine locations --jumps 5
    :mine session start
    :mine session stop
    :mine session status

`Space n` opens mining. Existing j/k, gg/G, h/l, Tab, and Shift+Tab navigation
applies. Practical headless commands include `eventually mine profile`,
`eventually mine ores`, and `eventually mine plan --duration 60m`.

M007 supplies static-gate jump distances for candidate and hauling routes. It
does not infer live belt contents, temporary connections, competition, or safety.

M012 fittings may supply verified mining modules, skill context, mining-hold
capacity, and supported yield to this engine. The Venture calculator remains
authoritative until equivalent fitting effects are covered; manual measured
yield overrides remain available and bonuses are never applied twice.

## M007B correctness audit

CCP's Catalyst update made mining-laser cycles four times faster while reducing
per-cycle yield proportionally so baseline yield over time remains unchanged.
The supported Miner I/II model therefore uses a 15-second cycle. Venture's 100%
role yield bonus, Mining Frigate's 5% per-level yield bonus, and Mining's 5%
per-level bonus are each multiplied once. Critical successes and stochastic
whole-unit rounding introduced by Catalyst are intentionally excluded and shown
as limitations rather than folded into a misleading guaranteed yield. See the
[official Catalyst expansion notes](https://www.eveonline.com/news/view/catalyst-expansion-notes).
