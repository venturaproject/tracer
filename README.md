# Tracer

![Tracer Platform — offline media delivery and club Player architecture](docs/header.png)

*The banner is a concept illustration. Dashboard values and production features
shown in it are not implemented capabilities.*

Tracer is a development foundation for an offline-capable club Player platform.
It contains a Rust central API, a separate Rust Edge Agent workspace, and a
runnable Node.js Player integration prototype. The local stack demonstrates
content delivery from RustFS, resumable downloads, verified disk caching, and
playback while the simulated WAN is unavailable.

> **Scope:** this repository does not yet contain a production club Player
> integration. Player IPC, real device behavior, club identity/mTLS,
> synchronization/outbox, BLE, content publishing, and OTA remain future work.

## Contents

- [Project status](#project-status)
- [Architecture](#architecture)
- [Project blocks](#project-blocks)
  - [Central API](#central-api)
  - [Local Player](#local-player)
  - [Edge Agent](#edge-agent)
  - [Observability](#observability)
- [Requirements and local setup](#requirements-and-local-setup)
- [Services and endpoints](#services-and-endpoints)
- [Development commands](#development-commands)
- [Configuration and security](#configuration-and-security)
- [Repository layout](#repository-layout)
- [Roadmap and detailed docs](#roadmap-and-detailed-docs)

## Project status

### Implemented

- PostgreSQL-backed content manifest and SQL migrations.
- Private RustFS bucket seeded by Docker Compose.
- Axum API streams S3 objects and supports HTTP byte ranges.
- Node.js Player prototype stores content in a persistent local disk cache,
  resumes interrupted downloads, verifies SHA-256, and serves local byte ranges
  for playback.
- Rust Edge Agent observation-mode service with persistent SQLite state.
- Request IDs, tracing, Prometheus content metrics, a Grafana dashboard, and
  optional Sentry-compatible reporting to Rustrak.
- Automated Rust, Player, Edge Agent simulator, and end-to-end smoke tests.

### Not implemented

- The real club Player runtime or its IPC contract.
- Device inventory, authentication, mTLS, territory authorization, or
  content-publication workflows.
- Edge Agent event ingestion, durable outbox synchronization, BLE, or complete
  club telemetry.
- Production cache eviction, signed manifests/artifacts, OTA, rollback, or
  production high availability.

## Architecture

```text
                  Control plane
        ┌─────────────────────────────────────┐
        │ Rust/Axum API                       │
        │ manifest: PostgreSQL                │
        │ video: RustFS/S3, streamed + Range  │
        └──────────────────┬──────────────────┘
                           │ HTTP manifest/content
                           ▼
        ┌─────────────────────────────────────┐
        │ Node.js local Player prototype      │
        │ resumable download + SHA-256        │
        │ persistent disk cache + local serve │
        └──────────────────┬──────────────────┘
                           │ future Player IPC
                           ▼
        ┌─────────────────────────────────────┐
        │ Rust Edge Agent (separate service)  │
        │ observation mode + SQLite state     │
        └─────────────────────────────────────┘
```

The local Player and Edge Agent are separate services. Their relationship to
the actual club Player is not implemented yet. Playback from a local verified
file does not depend on the control plane once the content is cached.

## Project blocks

### Central API

The Rust workspace under `backend/` follows domain, application,
infrastructure, and server boundaries.

- PostgreSQL owns manifest metadata. Migrations live in `backend/migrations/`.
- RustFS stores video bytes in the `tracer-content` bucket.
- The API exposes the demo manifest at
  `GET /demo/manifest.json` and the video at
  `GET /demo/content/{content_id}`.
- Video responses are streamed. `Range` requests return `206 Partial Content`
  and `Content-Range` when supported by the object store.
- The current catalog contains the synthetic `demo-player` fixture only.

### Local Player

The standalone Node.js service under `player/` provides a small browser UI and a
local Player/content-cache boundary.

- Downloads the manifest and media from the central API.
- Writes to a `.part` file and resumes from its byte count using HTTP Range.
- Keeps partial metadata so an artifact version change does not append bytes
  from an older version.
- Verifies full size and SHA-256, then atomically publishes the cached file.
- Serves the local file with byte-range support for browser playback.
- Simulates WAN loss without disabling playback from the local cache.

This prototype currently supports the demo content ID and is not a replacement
for an existing club Player. See [`player/README.md`](player/README.md) for its
routes, cache behavior, and tests.

### Edge Agent

The independent Rust workspace under `edge-agent/` currently provides
observation-mode status endpoints and persistent SQLite state. Its Compose
simulator is for development/testing; it is not the club deployment model.

Player IPC, content cache ownership, event outbox/synchronization, mTLS, BLE,
and OTA are not implemented. See
[`edge-agent/README.md`](edge-agent/README.md).

### Observability

- API responses include an `x-request-id`; structured logs and tracing spans
  support request correlation.
- Prometheus scrapes API and Rustrak metrics. The API exports
  `tracer_content_requests_total` and
  `tracer_content_request_duration_seconds`.
- Grafana provisions the **Tracer · Content delivery** overview dashboard.
- Sentry-compatible error reporting and sampled tracing are optional and
  require a project DSN configured in `.env`.

## Requirements and local setup

For the stack, install Docker Engine and Docker Compose v2. Running `make test`
also requires Node.js 22 or newer and npm.

```sh
make setup
make up
```

Open the Player at <http://127.0.0.1:8170>. Download the synthetic clip, use
**Interrupt download** and then **Download / resume**, and enable **Simulate
WAN unavailable** to verify playback from the local cache.

`make up` starts PostgreSQL, RustFS, the central API, the Player, Rustrak,
Prometheus, and Grafana. `make up-edge` also starts the optional Edge Agent
simulator.

## Services and endpoints

| Service | Local address | Purpose |
| --- | --- | --- |
| Local Player | <http://127.0.0.1:8170> | Demo UI, persistent local cache, offline playback |
| Central API | <http://127.0.0.1:8192> | Manifest, streamed content, health, metrics |
| PostgreSQL | internal Compose network | Manifest metadata |
| RustFS S3 API / console | ports `19000` / `19001` | Video object storage |
| Edge Agent simulator | <http://127.0.0.1:8180/v1/status> | Optional observation-mode service |
| Rustrak | <http://127.0.0.1:8080> | Error reporting and traces |
| Prometheus | <http://127.0.0.1:9090> | Metrics |
| Grafana | <http://127.0.0.1:3000> | Dashboard |

Important local API routes:

- `GET /health` — process health.
- `GET /ready` — PostgreSQL and RustFS readiness.
- `GET /metrics` — Prometheus exposition.
- `GET /demo/manifest.json` — persisted demo manifest.
- `GET /demo/content/demo-player` — streamed video; supports byte ranges.

## Development commands

Run `make help` for the full list.

| Command | Description |
| --- | --- |
| `make setup` | Copy `.env.example` to `.env` if needed |
| `make up` | Build and start the central stack and local Player |
| `make up-edge` | Also start the Edge Agent simulator |
| `make status` | Show Compose service status |
| `make logs SERVICE=player` | Follow logs for one service |
| `make fmt` | Check Rust formatting in both workspaces |
| `make test-backend` | Test the central Rust workspace |
| `make test-player` | Test cache, interrupted/resumed downloads, hash, and local ranges |
| `make test-edge` | Test Edge Agent Rust code and Compose simulator |
| `make smoke` | Run local service and end-to-end checks |
| `make test` | Start the stack and run all checks |
| `make down` | Stop services while preserving data volumes |

`make test` verifies API byte ranges and the full Player → API → PostgreSQL /
RustFS path, including a SHA-256 check and playback from cache with simulated
WAN disabled. The Player unit test interrupts a download, restarts the Player
process, and verifies that it resumes at the saved byte offset.

## Configuration and security

`make setup` creates `.env` from `.env.example`. The local `.env` file is
gitignored. Ports are bound to loopback by default, and the sample credentials
are for local development only. Do not expose this Compose stack to a network
without changing credentials and adding suitable access control.

To connect API errors/traces to the local Rustrak instance:

1. Create a project in the Rustrak UI at <http://127.0.0.1:8080>.
2. Set `TRACER_SENTRY_DSN` in `.env` to its Sentry-compatible DSN.
3. Recreate the API: `docker compose up -d --force-recreate api`.

Persistent Compose volumes retain PostgreSQL, RustFS, observability, Edge Agent,
and Player cache data. `make down` preserves them; `docker compose down -v`
removes the volumes and their data.

## Repository layout

```text
backend/             Central Rust API (domain/application/infrastructure/server)
edge-agent/          Independent Rust Edge Agent workspace
player/              Node.js Player prototype and resumable-cache tests
fixtures/            Synthetic silent demo video
infrastructure/      Dockerfiles and observability provisioning
scripts/             Integration and smoke-test scripts
docs/                Architecture, implementation plan, testing/observability
ops/                 Initial infrastructure and system automation templates
compose.yml          Local development services
Makefile             Common development and test commands
```

## Roadmap and detailed docs

Next integration work is to define the real Player IPC/outbox contract, connect
the Edge Agent to that contract, add device identity and synchronization, then
implement production cache policy and signed OTA workflows.

- [Architecture and design boundaries](docs/architecture.md)
- [Implementation phases and quality gates](docs/implementation-plan.md)
- [Local testing and observability](docs/testing-and-observability.md)
- [Player prototype details](player/README.md)
- [Edge Agent workspace](edge-agent/README.md)
