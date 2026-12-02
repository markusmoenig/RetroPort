import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { resumeKey, startGame } from "./emulator.js";
import "./app.css";

const bindgenUrl = new URL("./wasm/retroport_web.js", import.meta.url);
const catalogueUrl = new URL("./catalog/v1/catalog.json", import.meta.url);
const screenAspect = { "Game Boy Advance": "3 / 2", NES: "256 / 240", SNES: "4 / 3",
  "Commodore 64": "4 / 3", Amiga: "4 / 3", "Atari 2600": "4 / 3", "Master System": "4 / 3", "Mega Drive / Genesis": "4 / 3" };

async function verifiedRom(game) {
  const response = await fetch(game.rom.url);
  if (!response.ok) throw new Error(`The game download returned HTTP ${response.status}.`);
  const bytes = await response.arrayBuffer();
  if (bytes.byteLength !== game.rom.size) throw new Error("The game download has the wrong size.");
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const hash = Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
  if (hash !== game.rom.sha256) throw new Error("The game download failed its integrity check.");
  return bytes;
}

function TouchButton({ binding, input }) {
  function press(event, down) {
    event.preventDefault();
    if (down) event.currentTarget.setPointerCapture(event.pointerId);
    input(binding.control, down);
  }
  return (
    <button type="button" data-button={binding.buttonName} data-control={binding.control}
      aria-label={binding.direction ? binding.buttonName : binding.label} onPointerDown={(event) => press(event, true)}
      onLostPointerCapture={(event) => press(event, false)}>
      {binding.label}
    </button>
  );
}

function TouchControls({ bindings, input }) {
  const rows = [
    [4, 5], // Shoulders
    [2, 3], // Upper face buttons
    [1, 0], // Primary face buttons
    [8, 9], // Console switches
  ];
  const button = (binding) => <TouchButton key={binding.control} binding={binding} input={input} />;
  const labelled = new Map(bindings.filter(binding => binding.label).map(binding => [binding.control, binding]));
  return (
    <div className="touch-controls" aria-label="Game controls">
      <div className="dpad">
        {bindings.filter(binding => binding.direction).map(button)}
      </div>
      <div className="game-buttons">
        {rows.map((row, index) => {
          const keys = row.map(control => labelled.get(control)).filter(Boolean);
          if (!keys.length) return null;
          return <div className={index === 0 || index === 3 ? "utility-buttons" : "face-buttons"} key={row[0]}>
            {keys.map(button)}
          </div>;
        })}
      </div>
    </div>
  );
}

function App() {
  const canvas = useRef(null);
  const gameViewport = useRef(null);
  const runner = useRef(null);
  const readControls = useRef(null);
  const session = useRef(null);
  const active = useRef(false);
  const [ready, setReady] = useState(false);
  const [game, setGame] = useState(null);
  const controls = game?.controls;
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    const element = canvas.current;
    let canceled = false;
    const onPlay = (event) => {
      if (active.current) return;
      active.current = true;
      setStatus("");
      setError("");
      setStarting(true);
      const selection = JSON.parse(event.detail);
      const controls = JSON.parse(readControls.current(selection.platform, selection.id));
      setGame({ ...selection, controls });
    };
    element.addEventListener("retroport-play", onPlay);
    (async () => {
      try {
        const wasm = await import(bindgenUrl);
        await wasm.default();
        if (canceled) return;
        readControls.current = wasm.controls_profile;
        const instance = await wasm.mount(element, catalogueUrl.href);
        if (canceled) instance.destroy();
        else {
          runner.current = instance;
          setReady(true);
        }
      } catch (failure) {
        if (!canceled) {
          console.error(failure);
          setError("RetroPort couldn’t start the graphics renderer. Try reloading in a browser with WebGPU or WebGL 2 enabled.");
        }
      }
    })();
    return () => {
      canceled = true;
      element.removeEventListener("retroport-play", onPlay);
      runner.current?.destroy();
    };
  }, []);

  useEffect(() => {
    if (!game) return;
    const target = gameViewport.current;
    const launch = new AbortController();
    const { signal } = launch;
    (async () => {
      try {
        const bytes = await verifiedRom(game);
        if (signal.aborted) return;
        const play = await startGame(game, controls, target, bytes, (failure) => {
          if (!signal.aborted) setError(failure.message || "This game stopped unexpectedly.");
        }, signal, back);
        if (signal.aborted) {
          await play.destroy();
          return;
        }
        session.current = play;
        if (play.restoreFailed) {
          setStatus("Couldn’t resume this session. Starting from the game’s title screen.");
        }
        setStarting(false);
        if (play.focus) play.focus();
        else target.focus({ preventScroll: true });
      } catch (failure) {
        if (!signal.aborted) {
          console.error(failure);
          setStarting(false);
          setError(failure?.message || "This game couldn’t start.");
        }
      }
    })();

    return () => launch.abort();
  }, [game, controls]);

  async function back() {
    if (!active.current) return;
    active.current = false;
    const play = session.current;
    session.current = null;
    setError("");
    if (play) {
      try {
        await play.save();
        localStorage.setItem(resumeKey(game), "1");
      } catch (failure) {
        console.error(failure);
        setStatus("Progress couldn’t be saved in this browser.");
      } finally {
        try {
          await play.destroy();
        } catch (failure) {
          console.error(failure);
        }
      }
    }
    setGame(null);
    setStarting(false);
    requestAnimationFrame(() => {
      runner.current?.refresh();
      canvas.current?.focus({ preventScroll: true });
    });
  }

  useEffect(() => {
    if (!game) return;
    const onKey = (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void back();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [game]);

  const touch = (control, down) => session.current?.input(control, down);

  return (
    <>
      <header className="site-header">
        <a className="wordmark" href="#play">
          <img src="./retroport.svg" alt="" width="30" height="30" />
          RetroPort
        </a>
        <nav aria-label="Site">
          <a href="#play">Play</a>
          <a href="#about">About</a>
        </nav>
      </header>
      <main>
        <section id="about" className="about site-intro">
          <h1>Discover and play free games made for classic hardware.</h1>
          <p>RetroPort welcomes any free game we have permission to share, including open-source games, freeware, public-domain titles, and former commercial releases. Pick a game, press Play, and RetroPort handles the download and emulation.</p>
        </section>
        <section id="play" className="play-area" aria-label="RetroPort game library">
          <div className="stage">
            {!ready && (
              <div className="stage-message" role={error ? "alert" : "status"}>
                {error || "Loading RetroPort…"}
                {error && <button type="button" onClick={() => location.reload()}>Reload</button>}
              </div>
            )}
            <canvas ref={canvas} className={game ? "library-canvas obscured" : "library-canvas"}
              inert={Boolean(game)} aria-hidden={game ? true : undefined} aria-label="Discover and browse RetroPort games" />
            {game && (
              <div className="player" aria-label={game.title}>
                <div className="player-header">
                  <button type="button" onClick={back}>‹ Back to library</button>
                  <strong>{game.title}</strong>
                  <span>{game.platform}</span>
                </div>
                {starting && <p role="status">Loading game…</p>}
                {error && <p role="alert">{error}</p>}
                <div ref={gameViewport} className="game-viewport" tabIndex={0}
                  style={{ "--game-aspect": screenAspect[game.platform] || "10 / 9" }} />
                {!starting && !error && (
                  <>
                    <p className="key-guide">{controls.hint} · Esc goes back</p>
                    {controls.textInput ? <form className="computer-input" onSubmit={(event) => {
                      event.preventDefault();
                      session.current?.typeText?.(event.currentTarget.elements.command.value);
                      event.currentTarget.reset();
                    }}>
                      <input name="command" aria-label="C64 command" autoComplete="off" pattern="[A-Za-z0-9 ]+" maxLength={48} required />
                      <button>Send</button>
                    </form> : <TouchControls bindings={controls.bindings} input={touch} />}
                  </>
                )}
              </div>
            )}
          </div>
          {status && <p className="notice" role="status">{status}</p>}
        </section>
        <section className="about">
          <h2>Submit a game</h2>
          <p>Creators can propose a title through a pull request with a screenshot, a TOML metadata file, and permission to redistribute the game.</p>
        </section>
      </main>
      <footer><span>RetroPort</span><a href="./THIRD-PARTY.html">Credits and licences</a></footer>
    </>
  );
}

createRoot(document.getElementById("root")).render(<App />);
