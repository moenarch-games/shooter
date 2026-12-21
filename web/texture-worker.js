// Reuse the compiled game module, with a private memory and no window or GPU.
// Transfer the staging arrays in both directions. The original pinned files
// stay in the client for validation and recovery if a worker fails.
import { initSync, transcodeTexture } from "./shooter_client.js";

let ready = false;
self.onmessage = ({ data: { module, inputs } }) => {
  if (!ready) {
    initSync({ module });
    ready = true;
  }
  const result = inputs.map((bytes) => transcodeTexture(bytes));
  postMessage(result, result.flatMap(([, , ...levels]) => levels.map((level) => level.buffer)));
};
