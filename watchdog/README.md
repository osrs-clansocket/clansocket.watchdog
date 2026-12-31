# ClanSocket watchdog

## Purpose

`runtime/entrypoints/history.entrypoint.rs` reads three environment variables, opens the store, starts the probe thread and serves the history routes. `runtime/readers/relay.reader.rs` reads `GET /v1/stats` from the relay with a 5 second timeout. `core/rules/incident.rule.rs` turns each result into a sample and into incident changes: three failed probes open an unreachable incident, three answers slower than one second open a slow incident, and a changed relay start time records a restart. `runtime/orchestrators/relay.orchestrator.rs` runs that loop every 10 seconds.

`runtime/writers/store.writer.rs` keeps three tiers on disk as newline-delimited JSON. Raw samples every 10 seconds stay for 24 hours, at most 9,000 rows. One-minute rows stay until 7 days, at most 8,700 rows. Ten-minute rows stay until 90 days, at most 11,958 rows. Each tier folds into the next once an hour, and a rewrite goes through a temporary file and a rename. `totals.ndjson` holds one row with the relay's counts: the sum of every ended run and the last reading of the present one. `core/rules/figure.rule.rs` adds the present run to the ended ones when the relay names a new start. A restart loses what the relay counted after the last probe, at most 10 seconds.

`runtime/endpoints/history.endpoint.rs` serves `GET /v1/history?range=24h|7d|30d|90d`, `GET /v1/incidents` and `GET /v1/totals`, read-only. `runtime/throttling/address.throttling.rs` limits each caller address to a burst of 30 requests, refilled at one per second. A sample holds only relay-wide figures: reachability, probe latency, plugin, stream and consumer counts, event and byte rates, and the plugin ping median.

## When to use

- Reading the relay's uptime, downtime, restarts and slow periods over the last 24 hours to 90 days.
- Showing a history the relay itself cannot keep: the relay persists nothing.

## When not to use

- Storing any clan, member, account or payload data: a sample holds relay-wide figures alone.
- Live figures: those come from the relay's own `/v1/stats` and `/v1/stats/stream`.

## Install

`Cargo.toml` declares the crate `watchdog` and its one binary. The Cargo workspace one folder up pins its dependencies, holds its lint table and builds it with the profile `watchdog`. `cargo build --profile watchdog -p watchdog` writes `target/watchdog/watchdog` there, and `cargo test -p watchdog` checks it.

## Quick start

```sh EXAMPLE: Run the watchdog from this folder against a local relay
CLANSOCKET_WATCHDOG_RELAY=http://127.0.0.1:8787 CLANSOCKET_WATCHDOG_ADDR=127.0.0.1:8788 CLANSOCKET_WATCHDOG_STORE=/tmp/clansocket.watchdog cargo run --release
```

```sh EXAMPLE: Check the configuration without starting
CLANSOCKET_WATCHDOG_RELAY=http://127.0.0.1:8787 CLANSOCKET_WATCHDOG_ADDR=127.0.0.1:8788 CLANSOCKET_WATCHDOG_STORE=/tmp/clansocket.watchdog cargo run -- --check-config
```

## Configuration

`CLANSOCKET_WATCHDOG_RELAY` is the relay's base URL, `CLANSOCKET_WATCHDOG_ADDR` the address the history routes listen on, and `CLANSOCKET_WATCHDOG_STORE` the folder that holds the tiers. A missing or malformed variable exits with code 2. A store the process cannot write exits with code 1, and so does a watchdog whose probe ends before its server.

## Dependencies

The watchdog depends on no other member at run time. It reads the relay over HTTP.

## AI context

- The watchdog is a separate process and keeps the relay stateless: the relay persists nothing, and the history lives here.
- Every stored figure is relay-wide. A sample holds the fields the probe names. The totals hold every whole count of the relay's `totals`, `health` and `mix`, and a count under a word outside the relay's plain vocabulary is dropped.
- Incident causes are a closed set: `unreachable`, `slow` and `restart`. An unknown cause fails to parse.

## Domains

- **observability**: health-monitoring, metrics

## Disposal

- Stop the unit and delete the store folder. The relay and its page keep working, and the page shows the history as unavailable.
