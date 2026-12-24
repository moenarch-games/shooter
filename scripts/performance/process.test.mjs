import assert from "node:assert/strict";
import test from "node:test";
import { validateSamples } from "./process.mjs";

function capture(id, count) {
  const scenario = { id, run: { measurement_iterations: count } };
  const metrics = { scenario_id: id, samples: Array.from({ length: count }, (_, i) =>
    ({ iteration: i + 1, exit_code: 0, succeeded: true, timed_out: false, duration_ms: 610000 })) };
  return { scenario, metrics };
}

test("complete bot and client samples pass regardless of wall time", () => {
  for (const [id, count] of [["shooter-bot-match-v1", 5], ["shooter-native-client-v1", 3]]) {
    const { scenario, metrics } = capture(id, count);
    validateSamples(scenario, metrics);
  }
});

test("one timeout or bad exit invalidates the run even with a passing median", () => {
  const { scenario, metrics } = capture("client", 3);
  const second = metrics.samples[1];
  for (const failure of [{ timed_out: true }, { exit_code: 1 }, { succeeded: false }, { exit_code: null }]) {
    metrics.samples[1] = { ...second, ...failure };
    assert.throws(() => validateSamples(scenario, metrics), /client.*iteration 2/);
  }
});

test("missing, duplicate and unrelated iterations cannot stand in for measurements", () => {
  const { scenario, metrics } = capture("client", 2);
  const first = metrics.samples[0];
  for (const samples of [[], [first], [first, first], [first, { ...first, iteration: 3 }]]) {
    assert.throws(() => validateSamples(scenario, { ...metrics, samples }));
  }
  assert.throws(() => validateSamples(scenario, { ...metrics, scenario_id: "bots" }));
});
