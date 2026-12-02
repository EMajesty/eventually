# Fitting simulation contract

Every backend returns identity/version, validation, machine-readable attributes, coverage, warnings, and unsupported effects. A partially evaluated fit is never labeled fully valid.

Validation statuses are `valid`, `invalid`, `partially_validated`, and `insufficient_information`. Missing metadata is not success. CPU and powergrid are summed per quantity. Slot, turret/launcher, calibration, rig-size, drone bay/bandwidth, module-limit, and skill failures are blocking when their metadata is known.

The native baseline reports base CPU, powergrid, general cargo, and mining-hold capacities. It does not apply arbitrary Dogma modifiers or stacking penalties. Mining yield delegates to the verified Venture calculator, avoiding double application of bonuses. General cargo remains distinct from mining holds and actual free cargo.

Cost estimates use decimal prices, quantities, executable/indicative provenance, and missing-price coverage. Missing values remain missing rather than zero. Relative comparisons are omitted for zero or unknown baselines.
