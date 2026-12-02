import { connectInputs } from "./input.js";

const dataPath = new URL("./emulatorjs/", import.meta.url);
const coreOptions = {
  puae: { puae_kickstart: "aros", puae_model: "A1200", puae_floppy_speed: "800", keyboardInput: "enabled" },
  vice_x64sc: { vice_joyport: "2", vice_mapper_x: "RETROK_F1", keyboardInput: "enabled" },
};

export async function startEmulatorJs(name, game, profile, viewport, bytes, signal, onBack) {
  const directory = await navigator.storage?.getDirectory?.()
    .then((root) => root.getDirectoryHandle("retroport-commodore", { create: true }))
    .catch(() => null);
  const stateName = `${game.id}-${game.rom.sha256}-${name}.state`;
  let saved;
  let restoreFailed = false;
  if (directory) {
    try {
      saved = await (await directory.getFileHandle(stateName)).getFile();
    } catch (failure) {
      if (failure.name !== "NotFoundError") restoreFailed = true;
    }
  }
  signal.throwIfAborted();

  const frame = document.createElement("iframe");
  frame.className = "game-screen emulator-frame";
  frame.title = `${game.title} game screen`;
  frame.srcdoc = `<!doctype html>
    <html lang="en">
      <meta charset="utf-8">
      <style>
        html, body, #game { width: 100%; height: 100%; margin: 0; overflow: hidden; background: black; }
        .ejs_canvas { image-rendering: pixelated; }
        .ejs_menu_bar, .ejs_context_menu, .ejs_virtualGamepad_parent { display: none !important; }
      </style>
      <div id="game"></div>
    </html>`;
  const romUrl = URL.createObjectURL(new Blob([bytes]));
  let emulator;
  try {
    emulator = await new Promise((resolve, reject) => {
      const clear = () => {
        clearTimeout(timeout);
        clearInterval(check);
        signal.removeEventListener("abort", abort);
      };
      const fail = (error) => {
        clear();
        reject(error);
      };
      const abort = () => fail(signal.reason);
      const timeout = setTimeout(() => fail(new Error("The emulator took too long to start.")), 30_000);
      const check = setInterval(() => {
        const current = frame.contentWindow?.EJS_emulator;
        if (current?.failedToStart) fail(new Error(current.textElem.innerText));
      }, 150);
      signal.addEventListener("abort", abort, { once: true });
      frame.addEventListener("load", () => {
        const host = frame.contentWindow;
        Object.assign(host, {
          EJS_player: "#game",
          EJS_core: name,
          EJS_pathtodata: dataPath.href,
          EJS_gameUrl: romUrl,
          EJS_gameName: new URL(game.rom.url).pathname.split("/").pop(),
          EJS_gameID: game.id,
          EJS_startOnLoaded: true,
          EJS_disableAutoLang: false,
          EJS_disableDatabases: true,
          EJS_disableLocalStorage: true,
          EJS_hideSettings: true,
          EJS_defaultControls: { 0: {}, 1: {}, 2: {}, 3: {} },
          EJS_defaultOptions: coreOptions[name] ?? {},
          EJS_onGameStart: () => {
            clear();
            resolve(host.EJS_emulator);
          },
        });
        const loader = host.document.createElement("script");
        loader.src = new URL("loader.js", dataPath).href;
        loader.onerror = () => fail(new Error("The emulator could not load."));
        host.document.head.appendChild(loader);
      }, { once: true });
      viewport.appendChild(frame);
    });
    if (saved) {
      try {
        // The emulator's byte arrays live in the iframe's JavaScript realm.
        if (!saved.size || saved.size > 32 * 1024 * 1024) throw new Error("Invalid save size.");
        const state = new frame.contentWindow.Uint8Array(await saved.arrayBuffer());
        signal.throwIfAborted();
        emulator.gameManager.loadState(state);
      } catch {
        restoreFailed = true;
      }
    }
    signal.throwIfAborted();
  } catch (error) {
    frame.remove();
    throw error;
  } finally {
    URL.revokeObjectURL(romUrl);
  }
  const manager = emulator.gameManager;
  const host = frame.contentWindow;
  const handleBack = (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      onBack();
    }
  };
  host.addEventListener("keydown", handleBack, true);
  const inputs = connectInputs(profile, (binding, down) => {
    manager.simulateInput(0, binding.button, down ? 1 : 0);
  }, { keyboardWindows: [window, host] });
  let typing = false;
  const typeText = async (text) => {
    if (typing || !text) return;
    typing = true;
    try {
      emulator.elements.parent.focus({ preventScroll: true });
      for (const key of text.toLowerCase() + "\n") {
        if (!frame.isConnected) break;
        const code = key === "\n" ? "Enter" : key === " " ? "Space"
          : /[0-9]/.test(key) ? `Digit${key}` : `Key${key.toUpperCase()}`;
        const keyCode = key === "\n" ? 13 : key.toUpperCase().charCodeAt(0);
        const options = { key: key === "\n" ? "Enter" : key, code, keyCode, bubbles: true, cancelable: true };
        for (const event of ["keydown", "keyup"]) {
          if (!frame.isConnected) return;
          emulator.elements.parent.dispatchEvent(new host.KeyboardEvent(event, options));
          await new Promise((resolve) => setTimeout(resolve, 55));
        }
      }
    } finally {
      typing = false;
    }
  };
  emulator.elements.parent.focus({ preventScroll: true });
  return {
    restoreFailed,
    focus: () => emulator.elements.parent.focus({ preventScroll: true }),
    input: inputs.input,
    typeText,
    async save() {
      manager.toggleMainLoop(0);
      if (!directory) throw new Error("Browser save storage is unavailable.");
      const state = manager.getState();
      const file = await directory.getFileHandle(stateName, { create: true });
      const stream = await file.createWritable();
      await stream.write(state);
      await stream.close();
    },
    destroy() {
      inputs.destroy();
      host.removeEventListener("keydown", handleBack, true);
      frame.remove();
    },
  };
}
