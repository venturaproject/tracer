# Architecture

This document separates the **working local integration** from the **target
club architecture**. A box or flow marked future is not implemented just because
it appears in a diagram.

## Architecture principles

1. Local playback must not depend on WAN availability or the central control
   plane after content is cached.
2. The Node.js Player remains the playback runtime. The Rust Edge Agent is a
   separate process and must not become a playback dependency.
3. Downloads are verified before becoming playable; an interrupted transfer
   must not replace a previously verified artifact.
4. Domains do not depend on Axum, SQLx, S3, or SQLite. Infrastructure implements
   application ports.
5. Delivery is at least once where retries are involved. Future event
   synchronization will use durable IDs and idempotent handling rather than
   claiming exactly-once transport.

## Current local topology

```mermaid
flowchart LR
    Browser["Browser / local kiosk UI"] -->|"UI + playback requests"| Player["Node.js Player prototype"]
    Player -->|"manifest + GET content (optional Range)"| API["Rust/Axum central API"]
    API -->|"latest content manifest"| PG[("PostgreSQL")]
    API -->|"streaming GetObject (optional Range)"| S3[("RustFS / S3")]
    Player -->|"verified MP4 + partial state"| Cache[("Persistent Player cache volume")]
    Edge["Rust Edge Agent simulator<br/>observe mode"] --> SQLite[("SQLite volume")]
    Prom["Prometheus"] -. "scrapes /metrics" .-> API
    Prom -. "scrapes /metrics" .-> Rustrak["Rustrak"]
    API -. "optional sampled spans/errors<br/>when DSN is configured" .-> Rustrak
    Grafana["Grafana dashboard"] --> Prom
```

The Player and Edge Agent are **not connected to each other** yet. The local
Player is an integration prototype for the content/cache behavior; it does not
implement the real club Player IPC contract.

## Compose deployment view

```mermaid
flowchart TB
    subgraph compose["Docker Compose · local development"]
        Seed["seed-content job<br/>AWS CLI S3 client"] --> RustFS[("RustFS object volume")]
        API["tracer-api"] --> PG[("PostgreSQL volume")]
        API --> RustFS
        Player["tracer-player<br/>profile: player-sim"] --> PlayerCache[("player-cache volume")]
        Player --> API
        Edge["tracer-edge-agent<br/>profile: edge-sim"] --> EdgeDB[("edge-agent-data volume")]
        Prom["Prometheus"] --> API
        Prom --> Rustrak["Rustrak"]
        Grafana["Grafana"] --> Prom
    end
    Host["Host loopback ports"] --> Player
    Host --> API
    Host --> RustFS
    Host --> Prom
    Host --> Grafana
    Host --> Rustrak
    Host --> Edge
```

The central services and local Player start with `make up`. `make up-edge`
additionally enables `edge-sim`. The named volumes preserve local state across
container recreation; `docker compose down -v` deletes it.

## Content download and playback flow

```mermaid
sequenceDiagram
    participant UI as Player UI
    participant P as Node.js Player
    participant API as Central API
    participant DB as PostgreSQL
    participant S3 as RustFS
    participant Disk as Player cache

    UI->>P: GET /api/manifest/demo-player
    P->>API: GET /demo/manifest.json
    API->>DB: latest manifest by content_id
    DB-->>API: version, key, size, SHA-256
    API-->>P: manifest JSON
    P-->>UI: manifest JSON

    UI->>P: POST /api/download/demo-player
    P->>Disk: inspect partial length and saved manifest hash
    P->>API: GET /demo/content/demo-player (Range if partial exists)
    API->>S3: GetObject (Range forwarded when present)
    S3-->>API: streaming object bytes + range metadata
    API-->>P: streamed 200 or 206 response
    P->>Disk: append bytes to .part file

    opt transfer interrupted / Player process restarted
        P->>Disk: retain .part file and its manifest identity
        UI->>P: POST /api/download/demo-player
        P->>API: GET content with Range: bytes=<saved length>-
        API->>S3: GetObject with same Range
    end

    P->>Disk: verify full size and SHA-256
    P->>Disk: rename verified file into cache
    UI->>P: GET /media/demo-player (video may request Range)
    P-->>UI: local 200 or 206 response; no WAN required
```

The Player refuses to append a partial file if its saved manifest hash/size do
not match the newly fetched manifest. If the origin ignores a resume range, the
Player restarts from byte zero rather than appending a full response.

## Player cache state model

```mermaid
stateDiagram-v2
    [*] --> Empty
    Empty --> Downloading: start download
    Partial --> Downloading: resume with Range
    Downloading --> Partial: interruption / process restart
    Downloading --> Verifying: full byte count received
    Verifying --> Cached: size and SHA-256 match; publish atomically
    Verifying --> Empty: invalid hash; discard partial
    Downloading --> Error: invalid response / I/O error
    Error --> Partial: retry with retained valid partial
    Error --> Empty: partial metadata invalid or absent
    Cached --> Empty: content version changes / invalid cache
    Cached --> Cached: playback from local disk, including offline
```

The current Player prototype models one demo item and has no cache eviction or
reserved-content policy. Those policies must be specified against actual device
capacity and scheduling requirements before production use.

## Backend boundaries and data ownership

```mermaid
flowchart LR
    subgraph central["Central Rust workspace"]
        HTTP["server<br/>Axum handlers + composition root"] --> App["application<br/>ContentService + ports"]
        Infra["infrastructure<br/>SQLx + S3 adapters"] --> App
        App --> Domain["domain<br/>ContentManifest"]
        HTTP --> Infra
    end

    subgraph edge["Edge Agent Rust workspace"]
        EdgeHTTP["server<br/>Axum + composition root"] --> EdgeApp["application<br/>status use case + port"]
        EdgeInfra["infrastructure<br/>SQLite repository"] --> EdgeApp
        EdgeApp --> EdgeDomain["domain<br/>AgentStatus"]
        EdgeHTTP --> EdgeInfra
    end
```

| Data | Current owner | Storage | Current contract |
| --- | --- | --- | --- |
| Content manifest | Central API | PostgreSQL | Latest version by `content_id` |
| Video bytes | Central API / RustFS | RustFS S3 bucket | Private object, streamed by API |
| Verified local video | Local Player | Persistent filesystem volume | `{id}.mp4` plus manifest sidecar |
| Interrupted transfer | Local Player | Persistent filesystem volume | `{id}.mp4.part` and partial manifest sidecar |
| Agent observation state | Edge Agent | SQLite | Persistent local mode/status |
| Player events / outbox | Not implemented | Not implemented | Requires real Player IPC contract |

The catalog migration currently seeds the synthetic `demo-player` manifest.
Manifest fields are content ID, version, title, S3 object key, SHA-256, byte
size, license, and creation time. The central API does not yet expose a
publication workflow or club/territory-specific authorization.

## Dependency direction

For each Rust workspace, the intended direction is:

```text
server (composition root) ──► application ──► domain
       └────────────────────► infrastructure ──► application + domain
```

Application ports isolate use cases from concrete persistence and transport.
Infrastructure may depend inward on application/domain; domain does not depend
on frameworks or providers. The central workspace has PostgreSQL/S3 adapters;
the Edge Agent workspace has a SQLite adapter.

## HTTP contract in the local vertical slice

| Component | Method / route | Behavior |
| --- | --- | --- |
| API | `GET /health` | Process liveness |
| API | `GET /ready` | Checks PostgreSQL and RustFS bucket readiness |
| API | `GET /metrics` | Prometheus metrics |
| API | `GET /demo/manifest.json` | Latest `demo-player` manifest from PostgreSQL |
| API | `GET /demo/content/{id}` | Stream object bytes; supports `Range` |
| Player | `GET /api/manifest/{id}` | Retrieve central manifest |
| Player | `GET /api/status/{id}` | Local cache/download state |
| Player | `POST /api/download/{id}` | Begin or resume a download |
| Player | `POST /api/download/{id}/interrupt` | Abort active transfer, retaining valid partial data |
| Player | `POST /api/offline` | Toggle local WAN simulation |
| Player | `GET /media/{id}` | Serve cached file with local byte ranges |

The local API is unauthenticated and bound to host loopback by Compose. This is
for development only, not a production security boundary.

## Future club edge plane

The intended future relationship is:

```mermaid
flowchart LR
    Player["Existing Node.js Player<br/>playback + local outbox"] <-->|"local IPC<br/>contract TBD"| Agent["Rust Edge Agent<br/>observe → sync/cache/supervise"]
    Agent -->|"outbound HTTPS + device identity<br/>future mTLS"| API["Central API"]
    Player -->|"local playback must continue"| Content[("verified local content")]
    WAN["WAN unavailable"] -. "must not block" .-> Player
```

This is a target, not a description of current behavior. The Edge Agent currently
starts in observation mode with persistent SQLite state. It has no Player IPC,
outbox sync, cache manager, BLE integration, device identity, or OTA.

Future content flow is expected to verify a signed/authorized manifest, download
into an inactive slot with retry/backoff, validate SHA-256, and publish
atomically. Reserved content must not be purged. Schedule and timezone semantics
must be agreed with the Player team.

## Availability, security, and observability

### Current local setup

- Compose services are bound to loopback by default.
- Request IDs and tracing spans correlate API HTTP, PostgreSQL, application,
  and S3 operations.
- Prometheus records content operation count and duration.
- Rustrak reporting is inactive until a project DSN is configured.
- Rustrak and service credentials in `.env.example` are development defaults.
- The Player/API endpoints have no club authentication or mTLS.

### Future production concerns

- Per-device identity with credential rotation/revocation and least privilege.
- WAN credentials must not prevent local playback.
- Metrics should cover heartbeat, version/rollback, disk/cached days, BLE,
  clock, queue/outbox, 4G usage, SLI, and replica lag.
- Keep PII and nicknames out of logs.
- Production topology, backup/recovery, SLO, RPO/RTO, retention, privacy, and
  geographic connectivity must be measured and exercised.

## Open decisions

- Real Player IPC, event/outbox shape, and process ownership.
- MiniPC hardware, OS/runtime versions, and available disk capacity.
- Territory/licensing rules, content sizing/bitrate, and publication workflow.
- Cache eviction/reservation policy and behavior under full disk or power loss.
- RustFS operational maturity, recovery, signing key storage, and artifact
  verification strategy.
- Device identity lifecycle, retention/privacy policy, and measured availability
  targets.

See the [implementation plan](implementation-plan.md) for phase gates and
[testing and observability](testing-and-observability.md) for repeatable checks.
