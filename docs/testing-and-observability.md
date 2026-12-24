# Local testing and observability

## Startup

```sh
make up
make smoke
```

Loopback interfaces:

- API: `http://127.0.0.1:8192/health` and `/ready`
- Local Node.js Player: `http://127.0.0.1:8170`
- Edge Agent simulator (optional profile): `http://127.0.0.1:8180/v1/status`
- Rustrak: `http://127.0.0.1:8080` (local credentials are in `.env`)
- Prometheus: `http://127.0.0.1:9090`
- Grafana: `http://127.0.0.1:3000`
- RustFS S3 API/console: ports `19000`/`19001`

The included credentials are for development only. Change them before exposing
anything to a network. Rustrak uses local persistent storage and has metrics
enabled only for this local Compose setup; do not expose `/metrics` without
access control. Rustrak anonymous telemetry is disabled here.

The demo manifest is inserted by the PostgreSQL migration. The `seed-content`
Compose job uploads the MP4 fixture to the private RustFS bucket; the API
streams the object from RustFS and supports byte-range requests. The local
Node.js Player downloads to a persistent disk cache, resumes from a `.part`
file after interruption, verifies SHA-256 before atomic publication, and serves
local byte ranges to the video element.

The Player and API range flow is a local integration foundation, not a finished
club deployment. It does not yet include Player IPC, real device discovery,
club or territory-scoped manifests, or content publication workflows.

The API attaches an `x-request-id` to responses and logs, creates tracing spans
for HTTP, PostgreSQL, application, and S3 operations, and exports operation
counts/latency on `/metrics`. Rustrak captures sampled spans and error events
when configured with a project DSN. To connect it:

1. Open the local Rustrak UI and create a project.
2. Copy the Sentry-compatible DSN to `TRACER_SENTRY_DSN` in `.env`.
3. Recreate the API with `docker compose up -d --force-recreate api`.

Useful Prometheus metrics include `tracer_content_requests_total` and
`tracer_content_request_duration_seconds`. Request IDs are safe to share when
correlating API logs; never include credentials or content bytes in logs.

```mermaid
flowchart LR
    Client["Player / API client"] -->|"x-request-id"| API["Tracer API"]
    API --> Logs["Structured logs + tracing spans"]
    API -->|"metrics endpoint"| Prom["Prometheus"]
    Prom --> Grafana["Grafana dashboard"]
    API -. "optional sampled Sentry-compatible events" .-> Rustrak["Rustrak"]
```

The local dashboard currently visualizes API scrape health and content
request/latency metrics. It is not a club fleet dashboard; BLE, cached days,
queue depth, device heartbeat, and 4G usage are not currently exported.

## Reproducible minimum checks

1. **Startup and health:** run `docker compose ps` and
   `scripts/smoke-test.sh`.
2. **Local Player:** open `http://127.0.0.1:8170`, download the demo, interrupt
   an in-progress download, resume it, then enable “Simulate WAN unavailable”
   and play from the local cache. Automated Player tests cover interruption,
   Range resume, SHA-256 verification, and local playback ranges.
3. **Persistence:** restart services and verify PostgreSQL/Rustrak remain
   available without deleting volumes.
4. **API failure:** stop only `api`, verify its target is marked down in
   Prometheus while PostgreSQL/RustFS/Rustrak remain up, then restart it. No
   Prometheus alert rules are configured yet.
5. **Dependency degradation:** stop PostgreSQL and confirm readiness becomes
   unhealthy; `/ready` checks PostgreSQL and RustFS on every request.
6. **Club offline mode:** the simulator currently exposes observation status
   and persistent local state only. It does not yet integrate with the real
   Player, deliver events, or synchronize an outbox.
7. **Disk/power/rollback:** test full disk, abrupt termination, and slot
   activation/rollback when cache and OTA workflows are implemented.

Run the Edge Agent workspace and simulator checks with `make test-edge`. It runs
Rust format, unit tests, and Clippy,
then verifies the observation-mode HTTP contract and state availability after
restarting the simulator container.
Use `make help` for the full list of shortcuts, or `make test` for the complete
local test suite.

The local stack and smoke test cover startup, content delivery, and the
PostgreSQL/RustFS-backed manifest/object flow through the Player. Dependency
degradation (check 5) still requires a manual stop/recovery test; readiness
checks both dependencies, but `make test` does not stop PostgreSQL. Checks 6–7
remain future integration work: the local Node.js Player is not the actual club
Player, and production BLE, IPC, outbox, OTA, and telemetry are not implemented.
