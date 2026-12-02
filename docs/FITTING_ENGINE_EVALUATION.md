# Fitting engine evaluation

Evaluated 2026-12-02 against Pyfa revision `dd627f7988f7469086be9d2c3f8c841a1e6f61b3` and eos revision `c2cc80fd3b1951ac44be3702d59e5047cc7fa494`.

Pyfa is a mature Python/wxWidgets application. Its fit containers, restriction service, modifier graph, stat service, and converted game database demonstrate the breadth needed for correct Dogma evaluation. Its GUI, persistence and engine are closely integrated and it requires a Python runtime plus a Pyfa-specific database. Pyfa is GPL-3.0; the separately published eos library is LGPL-3.0. EVENTUALLY is MIT. We did not copy, link, vendor, or make either project a runtime dependency. A future opt-in subprocess adapter needs a distribution and license-compliance decision first.

Other discovered wrappers use the same Python/eos stack and GPL licensing; none offered a maintained, stable Rust API with current official JSONL SDE compatibility. They were unsuitable as a mandatory backend.

The selected architecture is a backend-neutral Rust contract, deterministic mock support, and an intentionally limited native baseline. It validates slots, hardpoints, rig size/calibration, CPU, powergrid, drones, per-ship limits, and skills when supplied verified SDE metadata. It reports base CPU/powergrid/cargo/mining-hold values. It does not claim capacitor, damage/application, tank, heat, propulsion, residue, or unrestricted Dogma coverage. The existing verified Venture mining model remains authoritative for yield.

- [Pyfa repository and GPL license](https://github.com/pyfa-org/Pyfa)
- [eos fitting engine](https://github.com/pyfa-org/eos)
- [Official current SDE downloads and changelog](https://developers.eveonline.com/static-data)
