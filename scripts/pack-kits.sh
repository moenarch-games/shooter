#!/usr/bin/env bash
# Packs the kits the page fetches, assets/kits/<name>, into <out>/<name>.kit.tar (default target/kits): the robot parts,
# the weapons, the wheels and tracks, the arena modules and the recorded sounds, one request a kit (shooter#85). The
# client checks each archive's manifest against the one it was built with. scripts/build-web.sh puts them beside the page.
#
#   scripts/pack-kits.sh [OUT]
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-target/kits}"
mkdir -p "$out"
for name in robot weapons locomotion arena sounds; do
  # The same bytes from the same files: sorted, without the time, the owner or what the page does not read.
  (cd "assets/kits/$name" && tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    --exclude=lineage.json -cf - -- *) >"$out/$name.kit.tar"
done
