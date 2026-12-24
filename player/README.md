# Tracer Player integration prototype

This is a small, runnable Node.js Player service used to exercise the local
content contract. It is intentionally separate from the Rust Edge Agent and the
central control plane.

## What it does

- Reads the demo manifest from the central API.
- Downloads media as a stream into a persistent local cache.
- Keeps an interrupted `.part` file and resumes from its byte length with
  `Range: bytes=<offset>-`.
- Restarts from byte zero if an origin does not honor a range request.
- Checks the completed size and SHA-256 before atomically publishing the cache
  file.
- Serves the local file with byte-range support for browser playback.
- Can disable origin requests while leaving cached playback available.

The local service exposes a browser UI at `http://127.0.0.1:8170`, a minimal
health/readiness contract, and download/status endpoints used by the UI and
integration tests. The default cache path is `./data/cache`; Compose mounts a
persistent volume at `/var/lib/tracer-player/cache`.

## Local HTTP routes

| Method and route | Purpose |
| --- | --- |
| `GET /health` | Process liveness |
| `GET /ready` | Ensures the cache directory is available |
| `GET /api/manifest/{id}` | Fetches the central manifest |
| `GET /api/status/{id}` | Reports cache bytes, partial bytes, and download phase |
| `POST /api/download/{id}` | Starts or resumes a download; returns `202` |
| `POST /api/download/{id}/interrupt` | Aborts an active transfer and keeps its partial file |
| `POST /api/offline` | Body `{"offline":true}` blocks future origin requests |
| `GET /media/{id}` | Serves a verified local file; supports `Range` |

Supported download phases are `empty`, `downloading`, `partial`, `interrupted`,
`verifying`, `cached`, and `error`. The server process keeps current progress in
memory; content bytes and partial manifest identity are persisted on disk. A
restart therefore loses transient progress display, not the saved byte offset.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `TRACER_PLAYER_BIND` | `0.0.0.0` in Compose; `127.0.0.1` in source | Listen address |
| `TRACER_PLAYER_PORT` | `8170` | HTTP port |
| `TRACER_PLAYER_CACHE` | `./data/cache` | Directory for verified and partial files |
| `TRACER_CENTRAL_URL` | `http://127.0.0.1:8192` | Central API base URL |

## Run and test

From the repository root:

```sh
make up
make test-player
```

The isolated Node.js test interrupts a streamed download, checks the retained
partial file, verifies the resume range, validates SHA-256, and reads a byte
range from the resulting local cache. `make test` also exercises the Player
against the central API, PostgreSQL, and RustFS.

This is an integration foundation, not a production club Player. It does not
implement the existing device's IPC contract, scheduling, event outbox, BLE,
territory authorization, cache eviction policy, or OTA.
