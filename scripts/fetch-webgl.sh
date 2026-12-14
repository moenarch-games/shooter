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

fetch_archive "$cache/engine.tar.gz" 91fb2b71a17eb55edc1d30a33e6633f6cae45d7015c60184976b83fd12b3ef13 \
  https://codeload.github.com/moritzbrantner/render-engine/tar.gz/d20bd1f196045ed4c9e6c823b82d9a2e13e839ae
fetch_archive "$cache/three.tar.gz" ff540832ded0cfe919764d24a3d88f3e2a05f23303f876423e4f893841e90728 \
  https://registry.npmjs.org/three/-/three-0.187.0.tgz

# WorldMirror and the Rust World exchange revision-specific commands.
source_sha=$(tar -xOzf "$cache/engine.tar.gz" --wildcards '*/SOURCE_SHA')
if ! grep -F 'render-engine = {' Cargo.toml | grep -Fq "$source_sha"; then
  echo "Update the three-lighting distribution to match the render-engine revision" >&2
  exit 1
fi
tar -xzf "$cache/engine.tar.gz" --strip-components=1 -C "$dest" --wildcards '*/packages/*' '*/src/luts/*'
tar -xzf "$cache/three.tar.gz" --strip-components=1 -C "$dest/three" \
  package/LICENSE package/build/three.module.js package/build/three.core.js \
  package/examples/jsm/postprocessing/Pass.js package/examples/jsm/libs/ktx-parse.module.js \
  package/examples/jsm/libs/zstddec.module.js
cp web/webgl.js "$dest/"
