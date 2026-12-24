# Tracer Edge Agent

Independent Rust workspace for the club-side agent. The workspace enforces the
dependency direction:

```text
server ──► application ──► domain
   └──────► infrastructure ──► application + domain
```

- `crates/domain`: agent state and domain types; no transport or persistence dependencies.
- `crates/application`: use cases and repository ports; does not depend on Axum or SQLx.
- `crates/infrastructure`: SQLite implementation of the state repository.
- `crates/server`: Axum transport adapters and composition root.

The current vertical slice provides a persistent SQLite state store and local
`/health`, `/ready`, and `/v1/status` endpoints. It starts in `observe` mode.
Player IPC, content cache, event outbox/synchronization, mTLS, OTA, and BLE are
not implemented because their real contracts and device inventory are still
pending.

## Run locally

```sh
cargo run -p tracer-edge-server
```

By default, the service binds to `127.0.0.1:8180` and stores its database at
`./data/edge-agent.sqlite`. Configure `TRACER_AGENT_BIND` and
`TRACER_AGENT_DB` to override these values.

## Tests

```sh
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

From the repository root, `./scripts/edge-agent-test.sh` runs these checks,
starts the optional Compose simulator, checks its status contract, restarts it,
and verifies that local state remains available. The Docker simulator is for
development/testing only; it is not the deployment model for club MiniPCs.
