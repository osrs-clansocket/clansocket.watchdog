<!-- govlab.docs: generated from _manifest.json — edit the manifest, run "npm run docs:generate"; do not edit this generated file. -->

# @clansocket/watchdog

<!-- concern:overview -->

## Purpose

`src/main.rs` reads three environment variables, opens the store, starts the probe thread and serves the history routes. The probe in `src/history/probes/counter_probe.rs` reads `GET /v1/stats` from the relay with a 5 second timeout. `src/history/coordinators/probe_coordinator.rs` turns each result into a sample and into incident changes: three failed probes open an unreachable incident, three answers slower than one second open a slow incident, and a changed relay start time records a restart. `src/history/stores/probe_store.rs` keeps three tiers on disk as newline-delimited JSON. Raw samples every 10 seconds stay for 24 hours, at most 9,000 rows. One-minute rows stay until 7 days, at most 8,700 rows. Ten-minute rows stay until 90 days, at most 11,958 rows. Each tier folds into the next once an hour, and a rewrite goes through a temporary file and a rename. `src/history/listeners/probe_listener.rs` serves `GET /v1/history?range=24h|7d|30d|90d` and `GET /v1/incidents`, read-only and rate-limited per address. A sample holds only relay-wide figures: reachability, probe latency, plugin, stream and consumer counts, event and byte rates, and the plugin ping median.
<!-- /concern:overview -->

<!-- concern:use -->

## When to use

- Reading the relay's uptime, downtime, restarts and slow periods over the last 24 hours to 90 days.
- Showing a history the relay itself cannot keep, since the relay persists nothing.

## When NOT to use

- Storing any clan, member, account or payload data; a sample holds relay-wide figures alone.
- Live figures; those come from the relay's own `/v1/stats` and `/v1/stats/stream`.

<!-- /concern:use -->

<!-- concern:charts -->

## Architecture charts

Auto-generated structure, logical-flow, and dependency diagrams derived from the source AST live in [_generated.module-info/mermaid-charts.generated.md](./_generated.module-info/mermaid-charts.generated.md).
<!-- /concern:charts -->

<!-- concern:install -->

## Install

A workspace shell over a Cargo crate: `Cargo.toml` declares the Rust dependencies, and the `package.json` beside it carries no npm dependency.

## Quick start

```sh EXAMPLE: Run the watchdog against a local relay
cd clansocket.project/clansocket.new/clansocket-watchdog
CLANSOCKET_WATCHDOG_RELAY=http://127.0.0.1:8787 CLANSOCKET_WATCHDOG_ADDR=127.0.0.1:8788 CLANSOCKET_WATCHDOG_STORE=/tmp/clansocket-watchdog cargo run --release
```

```sh EXAMPLE: Check the configuration without starting
CLANSOCKET_WATCHDOG_RELAY=http://127.0.0.1:8787 CLANSOCKET_WATCHDOG_ADDR=127.0.0.1:8788 CLANSOCKET_WATCHDOG_STORE=/tmp/clansocket-watchdog cargo run -- --check-config
```

<!-- /concern:install -->

<!-- concern:api -->

## API

No public API surface.
<!-- /concern:api -->

<!-- concern:config -->

## Configuration

`CLANSOCKET_WATCHDOG_RELAY` is the relay's base URL, `CLANSOCKET_WATCHDOG_ADDR` the address the history routes listen on, and `CLANSOCKET_WATCHDOG_STORE` the folder that holds the tiers. A missing or malformed variable exits with code 2, and a store the process cannot write exits with code 1.
<!-- /concern:config -->

<!-- concern:deps -->

## Dependencies

A leaf — no runtime dependencies.
<!-- /concern:deps -->

<!-- concern:ai-context -->

## AI context

- The watchdog is a separate process so the relay stays stateless: the relay persists nothing, and the history lives here.
- Every stored figure is relay-wide. The probe decodes only the fields it keeps, so a field the relay adds never reaches the store.
- Incident causes are a closed set: `unreachable`, `slow` and `restart`. An unknown cause fails to parse.

<!-- /concern:ai-context -->

<!-- concern:domains -->

## Domains

The software domains this package serves — declared in `_manifest.json` `domains`, from the controlled two-tier `@govlab/docs` software-domain vocabulary (`meta → sub`):

- **observability** — health-monitoring, metrics

<!-- /concern:domains -->

<!-- concern:disposal -->

## Disposal

- Stop the unit and delete the store folder; the relay and its page keep working, and the page shows the history as unavailable.
- Remove the crate, its `package.json`, this manifest and the two run-lock suites together.

<!-- /concern:disposal -->

<!-- concern:metrics -->

---

experimental · 0 exports · 0 deps · 0 principles · 0 concepts
<!-- /concern:metrics -->

<!-- govlab.docs:footer changed="2026-10-17T14:20:45.767Z" -->

_Last generated: December, 21 2026 - 20:18 | Last changed: October, 17 2026 - 14:20_
