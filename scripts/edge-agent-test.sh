#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

(
  cd edge-agent
  cargo fmt --check
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
)

docker compose --profile edge-sim up --build -d edge-agent

attempts=30
until curl --fail --silent http://127.0.0.1:8180/ready >/dev/null; do
  attempts=$((attempts - 1))
  if [ "$attempts" -le 0 ]; then
    echo "ERROR: Edge Agent simulator did not become ready" >&2
    docker compose logs --tail=80 edge-agent
    exit 1
  fi
  sleep 2
done

status="$(curl --fail --silent http://127.0.0.1:8180/v1/status)"
printf '%s' "$status" | grep -q '"mode":"observe"'
printf '%s' "$status" | grep -q '"player_connected":false'
echo "OK: Edge Agent simulator status contract"

docker compose restart edge-agent >/dev/null
attempts=30
until curl --fail --silent http://127.0.0.1:8180/ready >/dev/null; do
  attempts=$((attempts - 1))
  if [ "$attempts" -le 0 ]; then
    echo "ERROR: Edge Agent did not recover after restart" >&2
    docker compose logs --tail=80 edge-agent
    exit 1
  fi
  sleep 2
done

status="$(curl --fail --silent http://127.0.0.1:8180/v1/status)"
printf '%s' "$status" | grep -q '"mode":"observe"'
echo "OK: Edge Agent persistent state survives container restart"
