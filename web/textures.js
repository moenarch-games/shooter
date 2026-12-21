// Bound peak memory to one extra WASM instance even when both kits arrive at once.
let pending = Promise.resolve();
export function transcode(module, inputs) {
  const job = pending.then(async () => {
    const worker = new Worker(new URL("./texture-worker.js", import.meta.url), { type: "module" });
    let timer;
    try {
      return await new Promise((resolve, reject) => {
        worker.onmessage = (event) => resolve(event.data);
        worker.onerror = (event) => {
          event.preventDefault();
          reject(new Error(event.message));
        };
        worker.onmessageerror = () => reject(new Error("invalid texture response"));
        timer = setTimeout(() => reject(new Error("texture worker timed out")), 10000);
        worker.postMessage({ module, inputs }, inputs.map((bytes) => bytes.buffer));
      });
    } finally {
      clearTimeout(timer);
      worker.terminate();
    }
  });
  pending = job.catch(() => {});
  return job;
}
