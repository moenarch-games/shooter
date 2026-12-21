// The locked camera and motor bindings consume net motion once per frame.
// Avoid expanding every coalesced sample in both of winit's WASM listeners.
// Leave absolute positions, touch and chorded button changes with winit.
export function accumulateMotion(event, locked, state, scale) {
  if (!locked || event.target !== locked || event.pointerType !== "mouse" ||
      event.button !== -1 || state.on) return;
  event.stopImmediatePropagation();
  state.lookX += event.movementX * scale;
  state.lookY += event.movementY * scale;
}
