#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
if [ -f .env ]; then
  set -a
  # .env is a local trusted file created from .env.example.
  . ./.env
  set +a
fi

wait_for() {
  local name="$1"
  local url="$2"
  local attempts=30
  until curl --fail --silent "$url" >/dev/null; do
    attempts=$((attempts - 1))
    if [ "$attempts" -le 0 ]; then
      echo "ERROR: $name no responde en $url" >&2
      docker compose ps
      exit 1
    fi
    sleep 2
  done
  echo "OK: $name"
}

wait_for "API readiness" "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/ready"
wait_for "Local Player" "http://127.0.0.1:${TRACER_PLAYER_HTTP_PORT:-8170}/ready"
wait_for "Rustrak" "http://127.0.0.1:${RUSTRAK_HTTP_PORT:-8080}/"
wait_for "Prometheus" "http://127.0.0.1:9090/-/ready"
wait_for "Grafana" "http://127.0.0.1:3000/api/health"
curl --fail --silent --head "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/ready" \
  | grep -qi '^x-request-id:'
echo "OK: request correlation header"

docker compose exec -T postgres \
  sh -c 'pg_isready -U "$POSTGRES_USER" -d "$POSTGRES_DB"'
echo "OK: PostgreSQL"

curl --fail --silent "http://127.0.0.1:9090/api/v1/targets" \
  | grep -q '"job":"tracer-api"'
echo "OK: Prometheus conoce el target de la API"

manifest="$(curl --fail --silent "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/demo/manifest.json")"
printf '%s' "$manifest" | grep -q '37a7441dfadc387cd08839680da4a394a1f21742000296da3b62346e5e5966de'
echo "OK: manifiesto servido desde PostgreSQL"

tmp_video="$(mktemp)"
tmp_headers="$(mktemp)"
trap 'rm -f "$tmp_video" "$tmp_headers"' EXIT
range_status="$(curl --fail --silent \
  -H 'Range: bytes=0-63' \
  --dump-header "$tmp_headers" \
  --output "$tmp_video" \
  --write-out '%{http_code}' \
  "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/demo/content/demo-player")"
test "$range_status" = "206"
grep -qi '^content-range: bytes 0-63/432943' "$tmp_headers"
test "$(wc -c < "$tmp_video" | tr -d ' ')" = "64"
echo "OK: API supports byte-range content requests"

curl --fail --silent \
  -X POST \
  "http://127.0.0.1:${TRACER_PLAYER_HTTP_PORT:-8170}/api/download/demo-player" \
  >/dev/null
player_status=""
for attempt in $(seq 1 30); do
  player_status="$(curl --fail --silent \
    "http://127.0.0.1:${TRACER_PLAYER_HTTP_PORT:-8170}/api/status/demo-player")"
  if printf '%s' "$player_status" | grep -q '"phase":"cached"'; then
    break
  fi
  sleep 1
done
if ! printf '%s' "$player_status" | grep -q '"phase":"cached"'; then
  echo "ERROR: Player did not finish and verify its local content cache" >&2
  printf '%s\n' "$player_status" >&2
  exit 1
fi
curl --fail --silent -X POST \
  -H 'content-type: application/json' \
  --data '{"offline":true}' \
  "http://127.0.0.1:${TRACER_PLAYER_HTTP_PORT:-8170}/api/offline" \
  >/dev/null
curl --fail --silent \
  "http://127.0.0.1:${TRACER_PLAYER_HTTP_PORT:-8170}/media/demo-player" \
  --output "$tmp_video"
actual_sha="$(shasum -a 256 "$tmp_video" | awk '{print $1}')"
if [ "$actual_sha" != "37a7441dfadc387cd08839680da4a394a1f21742000296da3b62346e5e5966de" ]; then
  echo "ERROR: local Player cache checksum does not match" >&2
  exit 1
fi
echo "OK: Player downloaded, verified, cached, and played the file with WAN disabled"

curl --fail --silent \
  "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/demo/content/demo-player" \
  --output "$tmp_video"
actual_sha="$(shasum -a 256 "$tmp_video" | awk '{print $1}')"
expected_sha="37a7441dfadc387cd08839680da4a394a1f21742000296da3b62346e5e5966de"
if [ "$actual_sha" != "$expected_sha" ]; then
  echo "ERROR: checksum del contenido demo no coincide" >&2
  exit 1
fi
echo "OK: vídeo descargado desde RustFS a través de la API y SHA-256 verificado"
curl --fail --silent "http://127.0.0.1:${TRACER_HTTP_PORT:-8192}/metrics" \
  | grep -q 'tracer_content_requests_total{operation="object",result="success"}'
echo "OK: Prometheus metrics record content delivery"

echo "Smoke test completado."
