#!/usr/bin/env bash
# The model pipeline: turns the authored robot and gun models (art/models) into what the game draws.
#
#   1. model-shapes   a simple body for each rigid piece, within its triangle budget
#   2. bake-models.py every body unwrapped into one atlas, the authored colours and relief baked on
#   3. ktx            the atlas as KTX2 textures
#   4. review         each model as authored beside its bake: look at it before committing
#
# Run it after adding or changing a file in art/models. The client's build refuses a model that
# was not baked, changed since, or is over budget. Needs Blender 5.3 (ASSET_TOOLING_BLENDER), the
# asset-tooling checkout beside this one (or ASSET_TOOLING) and ktx 4.4. The bake runs on the CPU.
set -euo pipefail
# Files in byte order, as the build reads them.
export LC_ALL=C.UTF-8
cd "$(dirname "$0")/.."
tooling="${ASSET_TOOLING:-../asset-tooling}"
blender="${ASSET_TOOLING_BLENDER:?set ASSET_TOOLING_BLENDER to the Blender 5.3 of asset-tooling}"
work=target/models
assets=crates/shooter-client/assets
mkdir -p "$work"
models=(art/models/*)

run() {
  "$blender" -b --factory-startup --python-exit-code 1 -P "$@" >"$work/blender.log" 2>&1 || {
    tail -30 "$work/blender.log"
    exit 1
  }
}

cargo build --release --locked -p model-shapes
target/release/model-shapes "$work/shapes.bin" "$work/far.bin" "${models[@]}"
run scripts/bake-models.py -- "$tooling" "$work/shapes.bin" "$work"
grep -E "^(bake|atlas|unwrapped|[0-9]+ pieces)" "$work/blender.log"

# Colour bands little under ETC1S. A normal map bands badly, so it takes the better, larger format
# at half the size: 1.1 MB for 3.7, and the difference does not show on the robots.
ktx create --format R8G8B8_SRGB --assign-tf srgb --generate-mipmap --encode basis-lz --clevel 4 --qlevel 200 \
  "$work/colour.png" "$assets/models-colour.ktx2"
ktx create --format R8G8B8_UNORM --assign-tf linear --width 1024 --height 1024 --generate-mipmap --normalize --encode uastc --uastc-quality 2 \
  --uastc-rdo --uastc-rdo-l 1.5 --zstd 20 "$work/normal.png" "$assets/models-normal.ktx2"
cp "$work/models.bin" "$assets/models.bin"
cp "$work/far.bin" "$assets/models-far.bin"
(cd art/models && sha256sum -- *) >"$assets/models.lock"
ls -l "$assets"/models*

run scripts/review-models.py -- "$work/shapes.bin" "$work" "$work/review.png"
echo "Look at $work/review.png, then commit $assets/models*."
