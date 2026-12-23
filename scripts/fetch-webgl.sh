#!/usr/bin/env bash
# Stage render-engine's published three-lighting build and its peer alongside the wasm.
set -euo pipefail
cd "$(dirname "$0")/.."
cache=target/shared-webgl
dest=web/dist
mkdir -p "$cache" "$dest/three"

fetch_archive() {
  local file=$1 digest=$2 url=$3
  if ! echo "$digest  $file" | sha256sum --check --status 2>/dev/null; then
    curl -fsSL --retry 3 "$url" -o "$file"
    echo "$digest  $file" | sha256sum --check
  fi
}

fetch_archive "$cache/engine.tar.gz" 8da6c6ceff5a0a7a25015cfb05c66058ec837e8146f4dfcd0b66584f2e8f614d \
  https://codeload.github.com/moritzbrantner/render-engine/tar.gz/639d600bcc8191737b8fbcfc3a4e99f41ad6927d
fetch_archive "$cache/three.tar.gz" ff540832ded0cfe919764d24a3d88f3e2a05f23303f876423e4f893841e90728 \
  https://registry.npmjs.org/three/-/three-0.187.0.tgz

# WorldMirror and the Rust World exchange revision-specific commands.
source_sha=$(tar -xOzf "$cache/engine.tar.gz" --wildcards '*/SOURCE_SHA')
cargo metadata --format-version 1 --locked --filter-platform wasm32-unknown-unknown |
  node scripts/verify-webgl.mjs "$source_sha"
tar -xzf "$cache/engine.tar.gz" --strip-components=1 -C "$dest" --wildcards '*/packages/*' '*/src/luts/*'
tar -xzf "$cache/three.tar.gz" --strip-components=1 -C "$dest/three" \
  package/LICENSE package/build/three.module.js package/build/three.core.js \
  package/examples/jsm/postprocessing/Pass.js package/examples/jsm/libs/ktx-parse.module.js \
  package/examples/jsm/libs/zstddec.module.js
cp web/webgl.js web/render-worker.js web/render-queue.js "$dest/"
(cd "$dest" && node ../../scripts/stage-webgl.mjs)
