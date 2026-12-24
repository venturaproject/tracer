# Implementation plan

This plan tracks prototype progress separately from production readiness.
Passing local tests demonstrates the local contract; it does not certify club
hardware, the real Player, or operational targets.

## Status at a glance

```mermaid
flowchart LR
    P0["Local foundation<br/>implemented + tested"] --> P1["Inventory + resilience<br/>not started"]
    P1 --> P2["Control plane + observation<br/>prototype partial"]
    P2 --> P3["Player cache + sync<br/>cache prototype done<br/>sync pending"]
    P3 --> P4["Signed OTA + rollout<br/>not started"]
```

| Phase | Current state | Evidence / remaining work |
| --- | --- | --- |
| Local foundation | Implemented for development | Compose, PostgreSQL/RustFS API, Node.js Player prototype, Edge Agent observation simulator, local observability, and `make test` |
| 1. Inventory and local resilience | Not started against real devices | Inventory hardware/runtime/contracts; execute long offline, disk, power, clock, and restore tests |
| 2. Control plane and observation | Prototype partial | Demo manifest persistence and an observation-mode Edge Agent exist; real inventory, device identity, mTLS, signed publication, and real-device validation are missing |
| 3. Cache and synchronization | Cache prototype implemented; synchronization pending | Player resumes HTTP Range downloads and verifies SHA-256; production cache policy, real Player IPC, event outbox, ACK/idempotency, and rollout are missing |
| 4. Protected OTA and firmware | Not started | Signing, A/B slots, anti-rollback, activation windows, staged rollout, and legacy-device policy |

## Phase 1 — inventory and local resilience

### Inputs to collect

- Device model, CPU, RAM, disk size/health, OS, kernel, Chrome, Player/runtime
  versions, and update ownership.
- Actual network availability, bandwidth, data cost, DNS/proxy constraints,
  clock drift, and power-loss behavior.
- Player process lifecycle, local storage format, current cache policy, content
  catalog, BLE/ranking behavior, IPC options, and support/rollback process.

### Exit criteria

- Player and Edge Agent ownership boundaries and IPC/outbox contracts are
  written and reviewed by their owning teams.
- A 14-day offline test has measured cache horizon, reserved content, disk
  consumption, and playback continuity.
- Full-disk, agent loss, API/WAN loss, abrupt power cut, incorrect clock, and
  recovery scenarios have recorded results on representative hardware.
- Chrome/runtime versions and update behavior are pinned or explicitly
  controlled.

## Phase 2 — control plane and observation

### Prototype available

- API composition uses PostgreSQL for manifest lookup and RustFS for object
  delivery.
- Edge Agent has domain/application/infrastructure/server boundaries and starts
  in persistent `observe` mode.
- Local smoke tests cover manifest lookup, range response, Player cache
  integrity, and service readiness.

### Remaining work and exit criteria

- Define device inventory/heartbeat, identity lifecycle, mTLS, authorization,
  and revocation behavior.
- Define a versioned manifest schema, signature/key lifecycle, content
  publication workflow, and territory/licensing rules.
- Run compatibility, load, and intermittent-network tests against the agreed
  contracts, not only the demo fixture.
- Observe real devices without controlling playback or applying OTA.

## Phase 3 — cache and synchronization

### Prototype available

```mermaid
sequenceDiagram
    participant Player
    participant API
    participant RustFS
    participant Disk as Local cache
    Player->>API: manifest (version, size, SHA-256)
    Player->>API: GET content; Range at saved offset on retry
    API->>RustFS: streamed GetObject; forwards Range
    RustFS-->>Player: bytes (through API)
    Player->>Disk: write .part
    Player->>Disk: verify size + SHA-256
    Player->>Disk: atomic publish, then local playback
```

### Remaining work and exit criteria

- Adapt the prototype downloader to the real Player's storage and lifecycle
  contracts; add bounded retry/backoff/jitter and network interruption policy.
- Specify cache quotas, reserved content, eviction rules, staging, and recovery
  for low disk/full disk/power loss.
- Add Player event outbox with stable IDs, compressed batches, durable ACKs,
  retry behavior, central idempotency, and retention.
- Test repeated delivery, duplicated ACKs, process restarts, changing manifests,
  partial files, and corrupted data.
- Introduce rollout controls and alerts only after the above contracts and
  metrics have operational owners.

## Phase 4 — protected OTA and firmware

- Sign artifacts and manifests; protect keys and define rotation/revocation.
- Use A/B agent/runtime slots, verify before activation, prevent rollback to
  revoked versions, and recover after interrupted writes.
- Use a local session lease so activation cannot interrupt a class.
- Pilot in measured batches (for example 5% → 20% → 50% → 100%); define pause
  and rollback triggers before rollout.
- Do not mass-update single-bank legacy devices without a tested recovery path;
  field intervention or replacement may be safer.

## Cross-cutting quality gates

```mermaid
flowchart TD
    Contract["Versioned contract + owner"] --> Unit["Unit / adapter tests"]
    Unit --> Integration["Integration + fault injection"]
    Integration --> Hardware["Representative device validation"]
    Hardware --> Rollout["Measured staged rollout"]
    Integration -. "fails: fix and repeat" .-> Unit
    Hardware -. "regression: stop / recover" .-> Integration
```

- CI builds/tests the exact artifact promoted to staging and production.
- Staging and production credentials are separate; CI never connects to club
  MiniPCs.
- Test contracts, intermittent network, offline playback, insufficient disk,
  process/power interruption, recovery, and rollback.
- Define SLO/RPO/RTO only after measurement and exercised failover/restore. Do
  not treat local Compose as equivalent to a two-site production topology.
