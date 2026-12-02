# Operations planning

M014 permits bounded cached market discoveries to become real trading
candidates instead of requiring only manually supplied opportunities. Planner
hard constraints still apply and uncertain future sales never fund later
steps.

M013 industry candidates distinguish active preparation from passive slot time
and eventual proceeds. Provider composition remains experimental: callers must
supply deterministic manufacturing results and must not count the whole job as
active playtime or assume an uncertain future sale funds a later step.

EVENTUALLY compares deterministic activity candidates against an explicit time,
capital, cargo, mining-hold, route, security and activity-category request.
Character observations may provide defaults, but every consequential override
is retained in the request. General cargo and mining hold are separate units.

## Providers and limitations

- Mining candidates consume existing session/yield results and require manually
  confirmed resource availability. No belt contents are inferred.
- Trading candidates consume saved or caller-supplied executable opportunities.
  The existing scanner is a narrow selected-item/same-station workflow, not a
  cross-region discovery engine. Speculative fills are not assumed.
- Missions come from local user-maintained records. Unknown duration or reward
  stays unknown.
- Exploration uses routes, security, activity, explicit vessel assumptions and
  attributable recorded sessions. It never claims live signatures or expected
  loot income without sufficient records.
- Progression uses goals and prerequisite results. Passive skill training does
  not consume active session time.

## Feasibility

Hard failures include disabled categories, insufficient spendable capital,
explicit cargo/hold overflow, duration or jump excess, disallowed security,
avoided systems, missing skills, and unavailable facilities. Unknown
prerequisites are `insufficient_information`; unconfirmed resource availability
is `conditional`. Rejected candidates remain inspectable with reasons.

## Scores and Pareto alternatives

Profiles are Balanced, Profit, Progression, Conservative and Casual. Each uses
documented weights for financial return, progression, risk avoidance,
convenience, data confidence and user preference. Known values are min/max
normalized. Equal values normalize to one. Missing dimensions contribute
neither zero nor weight, and each result exposes the weight actually compared.
The final score is a preference ordering, not a probability.

A candidate dominates another only when all mutually known objectives are no
worse and at least one is better. Missing dimensions are ignored
conservatively, preserving incomparable income/risk/progression trade-offs.

## Scheduling and history

The initial scheduler greedily visits feasible/conditional candidates by score
with stable identifier tie-breaking. It enforces duration and cumulative
capital, respects declared dependencies, and never uses an uncertain sale to
fund a later step. It is bounded and not globally optimal. Saved plans are
character-partitioned proposals; they do not prove execution or complete goals.

Historical productivity is suitable only when a session has explicit duration
and defensible attribution. Sparse wallet samples never become ISK/hour.
Calibration must expose sample count, period and variability and meet
`historical_minimum_samples`; otherwise scenario assumptions remain visible.

## Commands

    eventually plan --duration 90m
    eventually plan --duration 60m --budget 5m --highsec
    eventually plan --duration 120m --priority profit

In the TUI use `Space o`, `:plan`, `:plan compare`, `:plan rejected`, and
`:plan assumptions`. The storage service supports save/list/archive/delete with
confirmation expected at the application layer; the rich saved-plan manager is
still partial.

MCP exposes `activity_candidates`, `operation_plan`, `operation_compare`,
`operation_explain`, and permission-gated `operation_history`. All are
read-only and subject to standard tool/result budgets. No planning tool starts
sessions, edits goals, saves plans, or writes waypoints.
