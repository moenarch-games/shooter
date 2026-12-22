// Reuse the compiled game module, with a private memory and no window or GPU.
// Transfer the staging arrays in both directions. The original pinned files
// stay in the client for validation and recovery if a worker fails.
import { initSync, preparePractice, transcodeTexture } from "./shooter_client.js";

let memory;
self.onmessage = ({ data: { module, inputs, preparePractice: prepare, measure } }) => {
  memory ??= initSync({ module }).memory;
  if (prepare) {
    const result = { practiceReady: true };
    const start = measure && performance.now();
    if (measure) result.beforeBytes = memory.buffer.byteLength;
    preparePractice();
    if (measure) {
      result.workMs = performance.now() - start;
      result.afterBytes = memory.buffer.byteLength;
    }
    postMessage(result);
    return;
  }
  const result = inputs.map((bytes) => transcodeTexture(bytes));
  postMessage(result, result.flatMap(([, , ...levels]) => levels.map((level) => level.buffer)));
};
