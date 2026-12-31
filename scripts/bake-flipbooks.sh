#!/usr/bin/env bash
# Simulates the fire and smoke the particles play and rewrites their sheets
# (crates/shooter-client/assets/effects): all of them, or those named (flame, burst, smoke). A few
# minutes each, on the CPU. Needs Blender 5 and Python with Pillow.
set -euo pipefail
cd "$(dirname "$0")/.."
if (($# == 0)); then set -- flame burst smoke; fi
mkdir -p crates/shooter-client/assets/effects
for look in "$@"; do
  out="$PWD/target/flipbooks/$look"
  rm -rf "$out"
  mkdir -p "$out"
  blender -b --factory-startup -P scripts/bake-flipbooks.py -- "$look" "$out" > "$out.log"
  python3 -I scripts/pack-flipbooks.py "$out" "crates/shooter-client/assets/effects/$look.png"
done
