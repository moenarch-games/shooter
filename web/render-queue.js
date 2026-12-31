// The renderer owns the only copy of the scene. Keep edits, effects and draws in
// order. Never coalesce deltas or transfer a view into the game's WASM memory.
export function renderQueue(worker, measure = false) {
  let pending = 0;
  let ready = false;
  let emitters = 0;
  let sheets = 0;
  let requested = false;
  let calls = [];
  let buffers = [];
  function enqueue(method, ...args) {
    for (let i = 0; i < args.length; i++) {
      if (!ArrayBuffer.isView(args[i])) continue;
      const copy = args[i].slice();
      buffers.push(copy.buffer);
      args[i] = copy;
    }
    calls.push([method, args]);
  }
  function send(draw) {
    const bytes = measure && buffers.reduce((sum, buffer) => sum + buffer.byteLength, 0);
    const sent = measure && draw && performance.timeOrigin + performance.now();
    worker.postMessage({ calls, draw, sent, bytes }, buffers);
    if (draw) pending++;
    calls = [];
    buffers = [];
  }
  return {
    busy: (drain) => pending >= (drain ? 1 : 2),
    complete(frame) {
      pending--;
      ready ||= frame.ready;
    },
    grade: (...args) => enqueue("grade", ...args),
    burst: (...args) => enqueue("burst", ...args),
    importTexture(id, width, height, srgb, levels) {
      // The texture worker transferred a separate owned buffer per mip.
      // Unlike the views into Wasm these can move to the renderer as-is.
      for (const level of levels) buffers.push(level.buffer);
      enqueue("import_texture", id, width, height, srgb, levels);
      send(false);
    },
    upload(...args) {
      // The client flushes one texture at a time. Transfer it with all
      // preceding edits while WASM prepares the next one.
      enqueue("upload", ...args);
      send(false);
    },
    sheet(width, height, pixels) {
      // Wasm hands over a copy of its own.
      buffers.push(pixels.buffer);
      enqueue("add_sheet", width, height, pixels);
      return sheets++;
    },
    emitter(description) {
      enqueue("add_emitter", description);
      return emitters++;
    },
    standardPending() {
      if (!requested && !ready) enqueue("standard_pending");
      requested = true;
      return !ready;
    },
    draw(...args) {
      enqueue("draw", ...args);
      send(true);
    },
  };
}

function layer() {
  const canvas = document.createElement("canvas");
  canvas.style.pointerEvents = "none";
  canvas.setAttribute("aria-hidden", "true");
  return canvas;
}

// Keep winit's canvas for focus, input and sizing. Only attach the display
// layers after both contexts and the font have loaded, so startup can fall back.
export async function startWorker(input) {
  const scene = layer();
  const hud = layer();
  const canvases = [scene.transferControlToOffscreen(), hud.transferControlToOffscreen()];
  const worker = new Worker(new URL("./render-worker.js", import.meta.url), { type: "module" });
  const measure = Boolean(window.shooterTrace);
  const queue = renderQueue(worker, measure);
  let timer;
  try {
    const result = await new Promise((resolve, reject) => {
      timer = setTimeout(() => reject(new Error("Renderer startup timed out")), 15000);
      worker.onerror = (event) => {
        event.preventDefault();
        reject(new Error(event.message));
      };
      worker.onmessageerror = () => reject(new Error("Invalid renderer startup message"));
      worker.onmessage = ({ data }) => data.error ? reject(new Error(data.error)) : resolve(data);
      worker.postMessage({ canvases, measure, traceWebGL: window.shooterTrace?.traceWebGL }, canvases);
    });
    if (!result.started) throw new Error("Missing renderer startup acknowledgement");
    if (result.adapter) input.dataset.workerAdapter = result.adapter;
  } catch (error) {
    worker.terminate();
    throw error;
  } finally {
    clearTimeout(timer);
  }
  worker.onmessage = ({ data }) => {
    queue.complete(data);
    window.shooterTrace?.rendered?.(data);
  };
  worker.onerror = worker.onmessageerror = () => {
    worker.terminate();
    const error = document.getElementById("error");
    error.textContent = "The renderer stopped. ";
    const restart = document.createElement("a");
    const url = new URL(location.href);
    url.searchParams.delete("renderWorker");
    restart.href = url.href;
    restart.textContent = "Restart on the page";
    error.append(restart);
    error.dataset.shown = "";
  };
  input.after(scene, hud);
  input.dataset.renderWorker = "true";
  return queue;
}
