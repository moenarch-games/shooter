import * as renderer from "./webgl.js";

self.onmessage = async ({ data: { canvases, measure } }) => {
  try {
    const font = new FontFace("Barlow Semi Condensed",
      'url("./fonts/BarlowSemiCondensed-SemiBold.ttf")', { weight: "600" });
    self.fonts.add(font);
    await Promise.all([font.load(), renderer.initialize(...canvases)]);
    const monitor = measure && renderer.measureRenderer();
    self.onmessage = ({ data: { calls, sent, bytes } }) => {
      const start = monitor && performance.now();
      for (const [method, args] of calls) renderer[method](...args);
      const frame = { ready: renderer.standardReady() };
      if (monitor) {
        const end = performance.now();
        const submitted = performance.timeOrigin + end;
        frame.worker = { ...monitor.finish(), workerMs: end - start, submitted,
          dispatchToSubmitMs: submitted - sent, workerTransferBytes: bytes };
      }
      postMessage(frame);
    };
    postMessage({ started: true, adapter: monitor?.adapter });
  } catch (error) {
    postMessage({ error: String(error) });
  }
};
