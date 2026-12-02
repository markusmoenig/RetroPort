// Device sources are independent. Releasing a touch button must not release the
// same control while it is still held by a keyboard or a controller.
export function connectInputs(profile, update, {
  keyboardWindows = [window],
  pollGamepad = true,
} = {}) {
  const byKey = new Map(profile.bindings.flatMap(binding =>
    [binding.key, ...binding.aliases].map(key => [key, binding])));
  const heldKeys = new Set();
  let keys = 0;
  let touch = 0;
  let pad = 0;
  let active = 0;
  let frame = 0;

  function publish() {
    const pressed = keys | touch | pad;
    const changed = active ^ pressed;
    active = pressed;
    for (const binding of profile.bindings) {
      const bit = 1 << binding.control;
      if (changed & bit) update(binding, Boolean(pressed & bit));
    }
  }

  function keyboard(event) {
    const binding = byKey.get(event.code);
    const down = event.type === "keydown";
    if (!binding || (down && (event.metaKey || event.altKey || event.ctrlKey))) return;
    event.preventDefault();
    if (down) heldKeys.add(event.code);
    else heldKeys.delete(event.code);
    keys = 0;
    for (const key of heldKeys) keys |= 1 << byKey.get(key).control;
    publish();
  }

  function release() {
    heldKeys.clear();
    keys = touch = pad = 0;
    publish();
  }

  function sample() {
    const controller = !document.hidden && document.hasFocus() && readGamepad();
    pad = 0;
    if (controller) {
      const [x = 0, y = 0] = controller.axes;
      const stick = { 12: y < -0.4, 13: y > 0.4, 14: x < -0.4, 15: x > 0.4 };
      for (const { control } of profile.bindings) {
        if (controller.buttons[control]?.pressed || stick[control]) pad |= 1 << control;
      }
    }
    publish();
    frame = requestAnimationFrame(sample);
  }

  for (const host of keyboardWindows) {
    host.addEventListener("keydown", keyboard, true);
    host.addEventListener("keyup", keyboard, true);
    host.addEventListener("blur", release);
  }
  if (pollGamepad && profile.bindings.length) frame = requestAnimationFrame(sample);

  return {
    input(control, down) {
      const bit = 1 << control;
      touch = down ? touch | bit : touch & ~bit;
      publish();
    },
    destroy() {
      cancelAnimationFrame(frame);
      for (const host of keyboardWindows) {
        host.removeEventListener("keydown", keyboard, true);
        host.removeEventListener("keyup", keyboard, true);
        host.removeEventListener("blur", release);
      }
      release();
    },
  };
}

function readGamepad() {
  try {
    return Array.from(navigator.getGamepads?.() || [])
      .find(gamepad => gamepad?.connected && gamepad.mapping === "standard");
  } catch {
    // Some embeds or browser policies disable controller access.
    return null;
  }
}
