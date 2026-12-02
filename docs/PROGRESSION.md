# Character progression

Progression combines official SDE prerequisites with authenticated trained skills. It never modifies the in-game queue.

## Skill calculations

Recursive requirements use the official SDE required-skill pairs (attributes 182/183/184/1285/1289/1290 and levels 277/278/279/1286/1287/1288). Shared prerequisites are deduplicated and the highest requested level wins. Cycle protection is provided by the universe query.

Required cumulative skill points use CCP's published formula:

```text
ceil(250 × rank × 2^(2.5 × (level − 1)))
```

This gives 250, 1,415, 8,000, 45,255 and 256,000 SP for rank 1 levels I–V. Skill rank is dogma attribute 275. EVENTUALLY reports SP requirements when rank is known. It does not estimate time without the primary/secondary attributes, implants/modifiers, and clone restrictions.

`:skill plan <item-or-ship>` and `:skill requirements <item-or-ship>` resolve local SDE requirements. Satisfied, missing, and unknown are distinct; absent character data is not treated as level zero.

## Goals and readiness

`:goal add <title>` creates a persistent manual goal. `:goal complete` records explicit completion and `:goal remove confirm` deletes the selected goal. The domain supports wallet, skill-level, visited-system, ore-quantity, and mission targets, but automatic observation is currently limited and the TUI labels manual goals.

Career categories are exploration, mining, industry, trading, combat, and hauling. `:career [category]` opens planning links without asserting a fixed tutorial sequence.

Readiness can evaluate verified SDE skill requirements against authenticated skill levels. Wallet and market inputs retain existing freshness/completeness limits. EVENTUALLY does not infer a current fitting, cargo, Alpha/Omega state, agent eligibility, or exact training time from incomplete data.
