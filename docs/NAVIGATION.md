# Navigation and geographical intelligence

## Data and boundaries

EVENTUALLY builds an undirected local graph from official SDE solar-system and stargate records. Nodes retain IDs, names, constellation/region membership, raw security status and NPC-station counts. Invalid edges are rejected. Wormholes, filaments, jump bridges, cynos and temporary connections are not represented.

The engine works offline. Constraint failures are reported rather than silently replaced by an unconstrained route. Security classes use the official gameplay boundary over raw SDE values: high security is `>= 0.45` (displayed as 0.5 after rounding), low security is `> 0.0` and `< 0.45`, and null security is `<= 0.0`.

## Algorithms

- Shortest routes use unit-cost Dijkstra (equivalent to BFS) with ascending system-ID tie breaking.
- Security-preferred and activity-aware routes use Dijkstra with non-negative costs.
- High-security, avoidance and maximum-jump rules are hard constraints.
- Nearby discovery is bounded BFS and reports gate-jump distance.
- Multi-stop planning exhaustively enumerates up to eight stops. Larger sets use deterministic nearest-neighbour ordering and are marked heuristic.

Disconnected destinations and impossible constraints are errors. No route is described as safe.

## Relative risk indicator

The default per-system relative penalty is:

```text
2.0 × max(0, 0.45 - security)
+ 0.35 × ln(1 + reported ship kills)
+ 0.80 × ln(1 + reported pod kills)
+ 0.20 × 50 / max(reported jumps, 50)
+ 0.50 when older than two hours
```

Missing observations add `1.0`. Components and weights are configurable. This is not a calibrated loss probability, live camp detector, or evidence about individual pilots. Aggregate ESI activity is delayed; zero is not proof of safety. Samples are stored idempotently by `(system_id, source_timestamp)` with bounded retention, and history covers only periods actually observed.

## Waypoint safety

Waypoint access is disabled by default. Set `navigation.waypoint_enabled = true`, then reauthorize with `:auth renew`; this adds only `esi-ui.write_waypoint.v1`. Existing read-only features work without it.

The official `POST /ui/autopilot/waypoint` request uses `destination_id`, `add_to_beginning`, and `clear_other_waypoints`. Every operation requires a second explicit command:

```text
:waypoint set Jita
:waypoint set Jita confirm
:waypoint append Amarr
:waypoint append Amarr confirm
```

Replace clears existing client waypoints; append preserves them. Writes cannot be initiated by AI, are not cached, and are never blindly retried. Transport failure is `uncertain`. EVENTUALLY stores only a local request audit and does not claim to know the current in-game waypoint list or that EVE will follow its exact local path.

Official references: [ESI overview](https://developers.eveonline.com/docs/services/esi/overview/), [route calculation](https://developers.eveonline.com/docs/guides/route-calculation/), and [API Explorer](https://developers.eveonline.com/docs/services/esi/endpoints/).

## Commands and limitations

```text
:route <destination> [--highsec|--risk-aware]
:route <origin> <destination>
:route compare <destination>
:nearby --jumps 5 [--highsec]
:bookmark add|remove <system>
:bookmark list
:waypoint enable|status
:waypoint set|append <destination> [confirm]
```

There is no background daemon, calibrated safety prediction, live local population, temporary-link routing, waypoint-list readback, or autonomous waypoint operation.
