#!/usr/bin/env bash
# Checks arena galleries (kits/recipes/arena_gallery.py) against the simulation's own module table, physics and navigation.
set -euo pipefail
if (( $# < 1 )); then
  echo 'usage: kits/test/check-gallery.sh GALLERY_JSON ...' >&2
  exit 2
fi
root=$(realpath "$(dirname "$0")/../..")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/src"
cp "$root/kits/test/gallery.rs" "$tmp/src/main.rs"
cp "$root/Cargo.lock" "$tmp/"
python3 - "$root" > "$tmp/Cargo.toml" <<'PY'
import json,sys
print('[package]\nname="gallery-proof"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nserde_json="1"')
print('shooter-sim={path='+json.dumps(sys.argv[1]+'/crates/shooter-sim')+'}')
PY
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}" cargo run --quiet --manifest-path "$tmp/Cargo.toml" -- "$@"
