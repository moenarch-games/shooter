#!/usr/bin/env bash
# Rewrites the Workshop's pictures (crates/shooter-client/assets/parts.png and parts.txt) after a
# part, a model or a preset changed: every part and preset rendered from the kits, then brightened
# and stored with a palette, which takes a fifth of the download. Needs a GPU (or
# WGPU_FORCE_FALLBACK_ADAPTER=1 for software Vulkan) and Python with Pillow.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/part-pictures
cargo run -q -p shooter-client --release --example part_pictures -- "$out"
python3 scripts/part-pictures.py "$out/parts.png" crates/shooter-client/assets/parts.png
cp "$out/parts.txt" crates/shooter-client/assets/parts.txt
