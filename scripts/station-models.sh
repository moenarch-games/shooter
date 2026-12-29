#!/usr/bin/env bash
# Builds the resupply stations' models (crates/shooter-client/src/stations.rs): models them and bakes
# their paint in Blender (scripts/station-models.py), then packs the atlas as KTX2.
#
# Run it after changing scripts/station-models.py, look at the stations on a map
# (`arena_views -- drydock DIR stations`) and commit crates/shooter-client/assets/stations. Needs
# Blender 5.3 (ASSET_TOOLING_BLENDER) and ktx 4.4. The bake runs on the CPU, about three minutes.
set -euo pipefail
cd "$(dirname "$0")/.."
blender="${ASSET_TOOLING_BLENDER:?set ASSET_TOOLING_BLENDER to the Blender 5.3 of asset-tooling}"
work=target/stations
assets=crates/shooter-client/assets/stations
mkdir -p "$work" "$assets"

"$blender" -b --factory-startup --python-exit-code 1 -P scripts/station-models.py -- "$work" >"$work/blender.log" 2>&1 || {
  tail -30 "$work/blender.log"
  exit 1
}
grep -E "^[a-z]+\.(body|far|pad|glow): " "$work/blender.log"

# The colours carry lettering, so they keep twice the texels of the relief and the finish.
ktx create --format R8G8B8_SRGB --assign-tf srgb --generate-mipmap --encode basis-lz --clevel 4 --qlevel 200 \
  "$work/color.png" "$assets/color.ktx2"
ktx create --format R8G8B8_UNORM --assign-tf linear --width 1024 --height 1024 --generate-mipmap --normalize --encode uastc \
  --uastc-quality 2 --uastc-rdo --uastc-rdo-l 3 --zstd 20 "$work/normal.png" "$assets/normal.ktx2"
ktx create --format R8G8B8_UNORM --assign-tf linear --width 1024 --height 1024 --generate-mipmap --encode basis-lz --clevel 4 \
  --qlevel 160 "$work/orm.png" "$assets/orm.ktx2"
cp "$work/stations.glb" "$assets/stations.glb"
ls -l "$assets"
