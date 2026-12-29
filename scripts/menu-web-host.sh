#!/usr/bin/env bash
# The main menu clicked through in the browser (scripts/menu-web.mjs) joined to a local host's
# assembly works match (shooter#63), as profile.yml's menu-web job runs it nightly in headless
# Chromium on SwiftShader WebGPU. Usage: scripts/menu-web-host.sh [OUT] (default
# target/menu-web). Builds web/dist and shooter-server, makes a development certificate the way
# scripts/dev.sh does, starts the host and runs every menu-web check, the hosted ones and the
# controls among them; exits non-zero on the first check that fails. The host's log is OUT/host.log.
# SHOOTER_MENU_SWIFTSHADER=1 (CI) puts the page's WebGPU on SwiftShader.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:-target/menu-web}"
port="${SHOOTER_PORT:-4471}"
dir="target/menu-web-host"
rm -rf "$out"
mkdir -p "$out" "$dir"

openssl ecparam -name prime256v1 -genkey -noout -out "$dir/key.pem"
openssl req -new -x509 -sha256 -key "$dir/key.pem" -out "$dir/cert.pem" -days 14 \
  -subj "/CN=localhost" -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" 2>/dev/null
hash="$(openssl x509 -in "$dir/cert.pem" -outform der | openssl dgst -sha256 -r | cut -d' ' -f1)"

scripts/build-web.sh
cargo build --release --locked -p shooter-server --bin shooter-server

SHOOTER_PORT="$port" SHOOTER_CERT_PEM="$dir/cert.pem" SHOOTER_KEY_PEM="$dir/key.pem" \
  SHOOTER_MATCH_IDS=works=assembly-works+bots target/release/shooter-server > "$out/host.log" 2>&1 &
host=$!
trap 'kill "$host" 2>/dev/null || true' EXIT
sleep 2
kill -0 "$host"

export SHOOTER_MENU_CONNECT="https://localhost:$port/shooter/matches/works" SHOOTER_MENU_CERTHASH="$hash"
node scripts/menu-web.mjs "$out" 2>&1 | tee "$out/menu-web.log"
if [[ "${SHOOTER_MENU_SWIFTSHADER:-}" == 1 ]]; then
  node scripts/performance/run.mjs --swiftshader --graphics potato --delay 35 --out "$out/performance" hosted
fi
