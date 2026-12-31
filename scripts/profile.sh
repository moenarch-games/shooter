#!/usr/bin/env bash
# Profiles the shooter with runtime-profiler. Usage: scripts/profile.sh [OUT] [native|web|all]
# (default target/profile, all). Writes into OUT:
#   bot-match/      native: the scripted bot match without a window (profiles/bot-match.yaml):
#                   bundle/ (with native-perf's CPU hotspots), hotspots.md, summary.txt and the
#                   same match as a replay, bot-match.shrp
#   native-client/  native: the native client drawing a scripted practice match offscreen
#                   (profiles/native-client.yaml): bundle/ and summary.txt with frame times
#   web-client/     web: the browser client's profile run in headless Chromium
#                   (profiles/web-client.yaml): bundle/, summary.txt and frames.json
# CI publishes OUT as an artifact; nothing gates on the numbers. See docs/foundation-data.md.
# The native client takes any wgpu adapter (WGPU_FORCE_FALLBACK_ADAPTER=1 picks lavapipe, as CI
# has). The bot match's hotspots need `perf` and kernel.perf_event_paranoid at 2 or lower.
# The web lane builds web/dist and needs Node, `bun install` and Playwright's Chromium.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:-target/profile}"
lane="${2:-all}"
case "$lane" in
  native | web | all) ;;
  *)
    echo "usage: scripts/profile.sh [OUT] [native|web|all]" >&2
    exit 2
    ;;
esac
# runtime-profiler's public CLI asset for this source revision (its main at the time of pinning).
profiler_rev=4b2229103afc3022323b34fb37b607fd16e54133
profiler="target/runtime-profiler-$profiler_rev"

if [[ ! -x "$profiler" ]]; then
  mkdir -p target
  curl --fail --location --silent --show-error --retry 3 --output "$profiler.part" \
    "https://github.com/moritzbrantner/runtime-profiler/releases/download/cli-artifacts/runtime-profiler-linux-x86_64-$profiler_rev"
  chmod +x "$profiler.part"
  mv "$profiler.part" "$profiler"
fi

rm -rf "$out"
mkdir -p "$out"

capture_process() {
  local scenario="$1"
  local directory="$out/$scenario"
  mkdir -p "$directory"
  "$profiler" capture --scenario "profiles/$scenario.yaml" --output "$directory/bundle" > /dev/null
  node scripts/performance/process.mjs "$directory/bundle"
  "$profiler" summarize --bundle "$directory/bundle" | tee "$directory/summary.txt"
}

if [[ "$lane" != web ]]; then
  scripts/fetch-robot-kit.sh
  cargo build --release --locked -p shooter-server --bin shooter-replay -p shooter-client --bin shooter-client
  capture_process bot-match
  # The top hotspots as Markdown; bundle/hotspots.json has more, with call paths.
  "$profiler" render-agent-guidance --bundle "$out/bot-match/bundle" --output "$out/bot-match/hotspots.md"
  target/release/shooter-replay record --ticks 20000 -o "$out/bot-match/bot-match.shrp" |
    tee -a "$out/bot-match/summary.txt"

  capture_process native-client
  # The profiler discards the client's output: one more run records its frame times.
  SHOOTER_TRACE=1 SHOOTER_TRACE_GPU=1 target/release/shooter-client --frames 600 \
    2> "$out/native-client/frames.log" | tee -a "$out/native-client/summary.txt"
  node scripts/performance/native.mjs --frames 600 "$out/native-client/frames.log" "$out/native-client/trace.json"
fi

if [[ "$lane" != native ]]; then
  scripts/build-web.sh
  mkdir -p "$out/web-client"
  # The journey writes the page's frame times here (the profiler keeps only the trace).
  status=0
  SHOOTER_WEB_PROFILE_OUT="$(cd "$out/web-client" && pwd)/frames.json" \
    "$profiler" capture --scenario profiles/web-client.yaml --output "$out/web-client/bundle" > /dev/null ||
    status=$?
  if [[ $status == 0 ]]; then
    "$profiler" summarize --bundle "$out/web-client/bundle" | tee "$out/web-client/summary.txt"
  fi
  # The page's frame times, or what it got to when it failed.
  if [[ -f "$out/web-client/frames.json" ]]; then
    tee -a "$out/web-client/summary.txt" < "$out/web-client/frames.json"
  fi
  exit "$status"
fi
