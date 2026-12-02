import { Browser as NesBrowser, Controller } from "jsnes";
import { startEmulatorJs } from "./emulatorjs.js";
import { connectInputs } from "./input.js";

const snesUrl = new URL("./snes9x/snes9x.sdk.js", import.meta.url);
const mgbaUrl = new URL("./mgba/mgba.sdk.js", import.meta.url);
const resumeSlot = 9;
const emulatorJsCores = {
  "Commodore 64": "vice_x64sc",
  Amiga: "puae",
  "Atari 2600": "stella2014",
  "Master System": "genesis_plus_gx",
  "Mega Drive / Genesis": "genesis_plus_gx",
  "Game Gear": "genesis_plus_gx",
};
const nesButtons = {
  up: Controller.BUTTON_UP,
  down: Controller.BUTTON_DOWN,
  left: Controller.BUTTON_LEFT,
  right: Controller.BUTTON_RIGHT,
  a: Controller.BUTTON_A,
  b: Controller.BUTTON_B,
  select: Controller.BUTTON_SELECT,
  start: Controller.BUTTON_START,
};

export const resumeKey = (game) => `retroport:resume:${game.id}:${game.rom.sha256}`;

export async function startGame(game, profile, viewport, bytes, reportError, signal, onBack) {
  if (Object.hasOwn(emulatorJsCores, game.platform)) {
    return startEmulatorJs(emulatorJsCores[game.platform], game, profile, viewport, bytes, signal, onBack);
  }
  if (game.platform === "NES") return startNes(game, profile, viewport, bytes, reportError);

  const snes = game.platform === "SNES";
  const { default: Emulator } = await import(snes ? snesUrl : mgbaUrl);
  const options = snes ? { aspect: "4:3" } : {
    system: game.platform === "Game Boy Advance" ? "gba" : "gb",
    aspect: "native",
  };
  const canvas = document.createElement("canvas");
  canvas.className = "game-screen";
  canvas.setAttribute("aria-label", `${game.title} game screen`);
  viewport.appendChild(canvas);
  const play = await new Emulator()
    .options(options)
    .assets({ rom: bytes })
    .storage({ namespace: `retroport/${game.id}/${game.rom.sha256}` })
    .mount(canvas)
    .start();

  // Give the SDK virtual key names so physical keys and touch can share one input
  // state. The SDK keeps its own independent physical gamepad state.
  const virtualKey = binding => `RetroPort${binding.control}`;
  play.setControls({
    keys: Object.fromEntries(profile.bindings.map(binding => [binding.buttonName, virtualKey(binding)])),
    buttons: Object.fromEntries(profile.bindings.map(binding => [binding.buttonName, binding.control])),
  });
  const inputs = connectInputs(profile, (binding, down) => {
    window.dispatchEvent(new KeyboardEvent(down ? "keydown" : "keyup", {
      code: virtualKey(binding),
      cancelable: true,
    }));
  }, { pollGamepad: false });
  const restoreFailed = play.states.get(resumeSlot).savedAt && !play.states.load(resumeSlot);
  return {
    restoreFailed,
    async save() {
      play.pause("retroport");
      await play.states.save(resumeSlot);
    },
    destroy() {
      inputs.destroy();
      return play.destroy();
    },
    input: inputs.input,
  };
}

async function startNes(game, profile, viewport, bytes, reportError) {
  const stateName = `${game.id}-${game.rom.sha256}.json`;
  const directory = await navigator.storage?.getDirectory?.()
    .then((root) => root.getDirectoryHandle("retroport-nes", { create: true }))
    .catch(() => null);
  const player = new NesBrowser({ container: viewport, onError: reportError });
  const observer = new ResizeObserver(() => player.fitInParent());
  let restoreFailed = false;
  try {
    player.nes.loadROM(new Uint8Array(bytes));
    let saved;
    if (directory) {
      try {
        const file = await (await directory.getFileHandle(stateName)).getFile();
        saved = JSON.parse(await file.text());
      } catch (failure) {
        if (failure.name !== "NotFoundError") restoreFailed = true;
      }
    }
    if (saved) {
      try {
        player.nes.fromJSON(saved);
      } catch {
        restoreFailed = true;
        player.nes.loadROM(new Uint8Array(bytes));
      }
    }
    const canvas = viewport.querySelector("canvas");
    canvas.classList.add("game-screen");
    canvas.setAttribute("aria-label", `${game.title} game screen`);
    // JSNES starts its own poller and keyboard handlers in the constructor.
    player._gamepadPolling.stop();
    player.keyboard.keys = {};

    observer.observe(viewport);
    player.start();
  } catch (error) {
    observer.disconnect();
    player.destroy();
    throw error;
  }

  const inputs = connectInputs(profile, (binding, down) => {
    const button = nesButtons[binding.buttonName];
    if (down) player.nes.buttonDown(1, button);
    else player.nes.buttonUp(1, button);
  });
  return {
    restoreFailed,
    async save() {
      player.stop();
      if (!directory) throw new Error("Browser save storage is unavailable.");
      const stream = await (await directory.getFileHandle(stateName, { create: true })).createWritable();
      await stream.write(JSON.stringify(player.nes.toJSON()));
      await stream.close();
    },
    destroy() {
      inputs.destroy();
      observer.disconnect();
      player.destroy();
    },
    input: inputs.input,
  };
}
