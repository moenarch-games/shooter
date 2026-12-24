// Both kit loads can post immediately. One worker handles them in message order
// with one private WASM memory, then releases it as soon as the queue drains.
let worker;
let preparePractice = false;
const pending = [];

// Set at page startup for the menu and direct practice. A hosted invitation
// skips this work. Never start a second worker just for preparation.
export function preparePracticeAfterTextures() {
  preparePractice = true;
}

function stop() {
  worker.terminate();
  worker = undefined;
}

function fail(error) {
  stop();
  for (const job of pending.splice(0)) {
    clearTimeout(job.timer);
    job.reject(error);
  }
}

function start() {
  const thread = new Worker(new URL("./texture-worker.js", import.meta.url), { type: "module" });
  thread.onmessage = ({ data }) => {
    const job = pending.shift();
    clearTimeout(job.timer);
    job.resolve(data);
    if (pending.length) return;
    if (!preparePractice) return stop();
    // Use this instance once more, after returning all decoded textures. Keep
    // preparation out of the first-upload barrier and never retry it locally.
    preparePractice = false;
    submit({ preparePractice: true }, []).catch((error) => console.warn("Practice preparation skipped", error));
  };
  thread.onerror = (event) => {
    event.preventDefault();
    fail(new Error(event.message));
  };
  thread.onmessageerror = () => fail(new Error("invalid texture response"));
  return thread;
}

function submit(message, transfer) {
  return new Promise((resolve, reject) => {
    worker ??= start();
    const timer = setTimeout(() => fail(new Error("texture worker timed out")), 10000);
    pending.push({ resolve, reject, timer });
    try {
      worker.postMessage(message, transfer);
    } catch (error) {
      fail(error);
    }
  });
}

export function transcode(module, inputs) {
  const result = submit({ module, inputs }, inputs.map((bytes) => bytes.buffer));
  active.add(result);
  result.then(() => active.delete(result), () => active.delete(result));
  return result;
}

const active = new Set();

// Give work already dispatched to the worker a chance to join the initial GPU
// upload. Submitting placeholders first otherwise stalls the second upload
// behind shader compilation. Never wait for the network or a stalled worker.
export async function beforeFirstUpload() {
  if (!active.size) return;
  let timer;
  await Promise.race([
    Promise.allSettled([...active]),
    new Promise((resolve) => { timer = setTimeout(resolve, 200); }),
  ]);
  clearTimeout(timer);
}
