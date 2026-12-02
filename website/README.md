# RetroPort website

React renders the site frame and browser player controls. The Discover and Library screens inside the canvas are the same Rust and egui UI the Mac app paints with wgpu. The web client uses WebGPU where available, with wgpu’s WebGL 2 backend as a fallback. The browser plays Game Boy, Game Boy Color, and Game Boy Advance through mGBA, NES through JSNES, and SNES through Snes9x. EmulatorJS provides VICE for C64, PUAE with AROS for Amiga, Stella 2014 for Atari 2600, and Genesis Plus GX for Master System, Mega Drive / Genesis, and Game Gear. Browser and Mac saves are local to each client.

From the repository root, install the WASM target, the matching bindings tool, and the website dependencies.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
npm ci --prefix website
npm run build --prefix website
npm run preview --prefix website
```

Open [localhost:8080](http://127.0.0.1:8080). To use a separately installed wasm-bindgen executable, set `WASM_BINDGEN` to its absolute path before building.

The static build is in `website/dist/`. Serve it over HTTPS in production with the `.wasm` MIME type `application/wasm`. The build exports the same game folders used by the Mac app, including any mirrored ROMs and their notices. ROMs ship separately from the web app and are downloaded and verified when a player selects **Play**. External ROM URLs must allow browser fetches through CORS. Browser progress is saved when you use **Back to library** or press Escape.

