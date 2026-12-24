// A successful runtime-profiler capture can contain failed command samples.
// Validate each run before publishing wall times as measurements.
import { readFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

export function validateSamples(scenario, metrics) {
  const count = scenario.run?.measurement_iterations;
  if (!scenario.id || metrics.scenario_id !== scenario.id) {
    throw new Error("Profile scenario and metrics do not match");
  }
  if (!Number.isInteger(count) || count < 1 || !Array.isArray(metrics.samples) || metrics.samples.length !== count) {
    throw new Error(`${scenario.id} expected ${count} process samples, got ${metrics.samples?.length}`);
  }
  const seen = new Set();
  for (const { iteration, exit_code, timed_out, succeeded } of metrics.samples) {
    if (!Number.isInteger(iteration) || iteration < 1 || iteration > count || seen.has(iteration)) {
      throw new Error(`${scenario.id} invalid or duplicate iteration ${iteration}`);
    }
    seen.add(iteration);
    if (timed_out !== false || succeeded !== true || exit_code !== 0) {
      throw new Error(`${scenario.id} iteration ${iteration} failed (timeout=${timed_out}, exit=${exit_code})`);
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const bundle = process.argv[2];
  if (!bundle) throw new Error("Usage: node scripts/performance/process.mjs BUNDLE");
  const read = async (name) => JSON.parse(await readFile(path.join(bundle, name), "utf8"));
  validateSamples(await read("scenario.json"), await read("metrics.json"));
}
