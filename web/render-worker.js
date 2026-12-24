import * as renderer from "./webgl.js";

self.onmessage = async ({ data: { canvases, measure, traceWebGL } }) => {
  try {
    const font = new FontFace("Barlow Semi Condensed",
      'url("./fonts/BarlowSemiCondensed-SemiBold.ttf")', { weight: "600" });
    self.fonts.add(font);
    await Promise.all([font.load(), renderer.initialize(...canvases)]);
    const monitor = measure && renderer.measureRenderer(traceWebGL);
    let transferred = 0;
    let largest = 0;
    let uploadMs = 0;
    self.onmessage = ({ data: { calls, draw, sent, bytes } }) => {
      const start = monitor && performance.now();
      for (const [method, args] of calls) renderer[method](...args);
      if (monitor) {
        transferred += bytes;
        largest = Math.max(largest, bytes);
        if (!draw) uploadMs += performance.now() - start;
      }
      // Only a completed draw releases a slot and publishes frame counters.
      if (!draw) return;
      const frame = { ready: renderer.standardReady() };
      if (monitor) {
        const end = performance.now();
        const submitted = performance.timeOrigin + end;
        frame.worker = { ...monitor.finish(), workerMs: end - start, submitted,
          dispatchToSubmitMs: submitted - sent, workerTransferBytes: transferred,
          workerMaxTransferBytes: largest, workerUploadMs: uploadMs };
        transferred = largest = uploadMs = 0;
      }
      postMessage(frame);
    };
    postMessage({ started: true, adapter: monitor?.adapter });
  } catch (error) {
    postMessage({ error: String(error) });
  }
};
