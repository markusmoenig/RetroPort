# Retro Game Discovery Platform

## Concept and implementation handover

Working title: RetroPort. A controller-first gaming application with a portable Rust and wgpu UI and runtime. Apple TV is the first client, with a thin Swift/Xcode host designed to support iPad, iPhone and macOS as well.

## 1. Vision

**Discover and play free games made for classic hardware.**

> RetroPort is a shared library of freely distributable games made for classic hardware. Pick a game, press Play, and RetroPort handles the download and emulation.

The platform focus is the 2D era. RetroPort aims to cover consoles, handhelds, and home computers built around sprites, tiles, and bitmap graphics, including new games made for those systems today.

Make discovering and playing freely distributable retro games as effortless as using a modern console. Unlike RetroArch, the application presents games, not emulators, ROM files or configuration menus. Users browse a curated online catalogue, select a game and play immediately. Emulation is an implementation detail.

The catalogue includes open-source games, public-domain games, licensed freeware, modern homebrew and former commercial titles with explicit redistribution permission. It is not restricted to open-source software. Eventually, native portable runtimes such as Eldiron could participate alongside emulated platforms.

## 2. Product experience

- Discover: featured titles, new releases, curated collections and genres.
- Game details: artwork, screenshots, description, author, controls and platform.
- Play: download automatically, select the appropriate runtime and start.
- Continue: restore progress, browse recently played games and favourites.
- Display preferences: integer scaling, aspect ratio, CRT/LCD effects and optional smoothing.
- Controller-first navigation, especially on Apple TV. No companion computer, manual ROM import or emulator configuration required for catalogue games.

Optional personal libraries and community submissions are later features, not MVP requirements.

## 3. Architecture

```text
Static HTTPS catalogue + authorized game downloads
                       |
                  Portable Rust app
     Catalogue / cache / library / session / saves
       Controller-first UI / Libretro host + cores
              |                             |
     UI + software game frames           PCM audio
              |                             |
        wgpu renderer                  Rust audio queue
              |                             |
         CAMetalLayer                 Apple audio output

Swift/Xcode host: native view, input, lifecycle and platform services
C ABI / XCFramework: boundary between the host and the Rust app
```

Rust owns the catalogue UI, navigation, focus, game execution and rendering. Swift owns the native view, application lifecycle, controller integration, audio output and platform services. The Swift host creates a view backed by `CAMetalLayer` and passes the layer handle to Rust. Rust creates the wgpu surface for that layer and handles presentation for both the UI and game frames. The host keeps the layer alive until Rust releases the surface.

Future clients can reuse the Rust UI, catalogue, session and emulator host by supplying their platform's presentation target, input and platform services.

## 4. Rust workspace

```text
crates/
  catalogue/       # Manifest parsing, validation, discovery
  library/         # Favourites, recent games, cache and persistence
  runtime/         # Runtime trait, session lifecycle, scheduling
  libretro-host/   # FFI, callbacks, core adapters
  ui/              # Catalogue views, navigation and controller focus
  renderer/        # wgpu UI rendering, game textures, scaling and WGSL effects
  audio/           # PCM ring buffer, resampling as needed
  apple-ffi/       # Stable C ABI, opaque handles
cores/             # Pinned emulator sources and build integration
apple/             # Xcode project, native view and Swift platform adapters
repository/        # Catalogue, metadata and validation tooling
```

Use serde for metadata. Choose a tvOS-compatible HTTPS implementation after a build spike; reqwest/rustls is a candidate, with URLSession behind a native adapter as a fallback. Keep filesystem paths and platform services injectable.

## 5. Runtime and Libretro

Use existing emulator cores rather than writing emulators. Define a runtime abstraction supporting load, reset, frame execution, input, audio, video, serialization and shutdown. Expose capabilities rather than assuming every core supports save states or every controller feature.

Libretro cores provide callbacks for video, audio, input and environment configuration. Implement the required environment commands incrementally and explicitly report unsupported capabilities. Keep core execution serialized on a dedicated session thread; many cores use global state. Start with one active game session.

Statically bundle approved cores. Multiple cores export identical retro_* symbols, so isolate them with per-core symbol renaming or equivalent verified build-time isolation and expose a function table per core. Do not download executable emulator cores. Pin source revisions and maintain licence notices and source-distribution obligations where applicable.

Initial candidates: Game Boy/Game Boy Color, NES, SNES, GBA, C64, Amiga and DOS. Start with Game Boy only. Defer GPU-dependent cores, JIT-dependent systems and systems requiring proprietary BIOS/firmware until compatibility and redistribution rights are established.

## 6. Rendering

The Game Boy core runs emulation on the CPU and provides a software framebuffer through the Libretro callback:

```c
void video_refresh(const void *data, unsigned width,
                   unsigned height, size_t pitch);
```

The Rust host negotiates pixel formats (XRGB8888, RGB565, 0RGB1555), respects pitch and copies or converts the frame into owned staging memory before the callback returns. Handle null duplicate-frame notifications and dynamic resolution changes. Upload the finished frame to a wgpu texture and draw it with scaling and optional WGSL post-processing. At 160 × 144 and roughly 60 Hz, a Game Boy framebuffer converted to RGBA is about 5.5 MB/s of raw pixel data.

Renderer responsibilities:

- Draw catalogue screens and in-game overlays on the shared wgpu surface.
- Correct aspect ratio, integer scaling and letterboxing.
- Nearest-neighbour and optional filtered scaling.
- CRT scanlines, mask, phosphor effects and LCD ghosting presets.
- Surface resize, suspension, recovery and presentation.
- Screenshots and optional previews.

The emulator does not know about Metal or wgpu. Swift supplies the native layer and lifecycle events; Rust owns the GPU device, surface and presentation. Validate CAMetalLayer lifetime, main-thread requirements and tvOS surface support early. Hardware-rendered Libretro cores expecting OpenGL/Vulkan cannot simply be redirected to wgpu; they are outside the MVP.

## 7. Audio, input and timing

Collect Libretro PCM callbacks into a bounded ring buffer. Swift uses AVAudioEngine or another suitable native audio API to consume samples; avoid blocking or allocating in real-time audio callbacks. Resample to the output rate when necessary. Use the core-reported frame and sample rates rather than assuming 60 Hz. Pace emulation with audio-buffer feedback or another stable timing strategy, decoupled from display refresh.

Swift GameController events feed normalized input into Rust. Rust uses that input for catalogue navigation and focus, or maps it to Libretro input ports during gameplay. Handle disconnects, pause/resume and controller hotplug. Provide per-game mappings and a consistent way to return to the catalogue. Keyboard-dependent systems may need an on-screen keyboard or optional physical keyboard support later.

## 8. Apple integration

Use a small C ABI generated or maintained with cbindgen, opaque handles, explicit ownership and error reporting. Avoid unwinding across FFI. Provide functions for initialization, attaching, resizing and detaching the presentation target, input, audio consumption, pause/resume and shutdown. Rust reads the catalogue and launches games from its UI. Keep blocking work off the UI thread.

Package Rust and native core libraries into an XCFramework with the required device and simulator slices. Investigate aarch64-apple-tvos and aarch64-apple-tvos-sim; toolchain support may require nightly/build-std. Validate the exact Rust, wgpu, Xcode and SDK combination before committing to the architecture. Build and test on a physical Apple TV, not only a simulator.

The Swift host embeds the Metal-backed view and forwards size changes, lifecycle events and input to Rust. It provides sandbox paths, controller discovery, audio sessions, iCloud integration and StoreKit if needed.

## 9. Online catalogue and distribution

Serve every client from the same catalogue using static HTTPS hosting, potentially a Git repository for metadata and authorized static asset hosting. No accounts, database or streaming servers are needed initially. Download games on demand, run them on the client and cache them locally. A few bundled games are optional, not required.

Retro game builds are typically small, especially for the initial Game Boy catalogue. That keeps storage and per-download bandwidth modest, and local caching reduces repeat downloads. Cover art and screenshots can take up more bandwidth than the games themselves.

Illustrative manifest entry (not an actual licensed game):

```json
{
  "id": "example-game",
  "title": "Example Game",
  "developer": "Example Author",
  "platform": "gbc",
  "runtime": "gameboy",
  "genre": ["adventure"],
  "description": "A short retro adventure.",
  "version": "1.0",
  "download": {
    "url": "https://example.com/game.gbc",
    "sha256": "<actual SHA-256>",
    "size": 32768
  },
  "artwork": "https://example.com/cover.png",
  "screenshots": [],
  "licence": {
    "identifier": "<verified licence>",
    "source": "https://example.com/licence",
    "attribution": "<required attribution>"
  }
}
```

Version the manifest schema. Validate metadata, file size and hash; use atomic downloads, bounded caches and safe archive extraction if archives are supported. Keep the catalogue and download endpoints trusted. Consider signed manifests before public release. Maintain an auditable record of game, artwork, music and firmware permissions. A public download link alone is not permission to redistribute or integrate a game.

## 10. Persistence

Separate replaceable ROM/artwork caches from user progress. tvOS can purge cached files, so do not promise permanent offline availability. Use a verified persistent strategy for save RAM, save states, favourites and settings, potentially CloudKit/iCloud for progress. Handle unavailable cloud accounts and offline operation explicitly. Save states should include game hash, core identity and core version; do not assume compatibility across core upgrades. Use atomic writes and preserve previous valid saves.

## 11. Licensing and App Store

Apple permits retro emulator apps to offer game downloads under its applicable review guidelines, but this is not blanket approval for arbitrary executable downloads or copyrighted ROMs. Verify current guidelines before submission, including catalogue content, privacy and any applicable payment requirements.

Audit every emulator core separately for commercial-use restrictions, copyleft obligations and compatibility with App Store distribution. Audit game binaries and assets separately from source code. Do not include proprietary BIOS files without permission. Keep attribution and licence information accessible. Establish a correction/takedown process for catalogue entries.

## 12. MVP and implementation sequence

1. **Technical spike:** compile Rust and one Game Boy core for tvOS and link them into Xcode. On a physical Apple TV, draw a simple controller-navigable Rust UI and a Game Boy framebuffer through the same wgpu surface. Confirm audio and controller input.
2. **Runtime:** implement core lifecycle, timing, framebuffer conversion, audio queue, pause/reset and save support.
3. **Catalogue:** host approximately ten verified redistributable games, metadata and artwork; implement validated downloads and cache.
4. **Portable UI:** build controller-first discovery, game details, play/continue and favourites in Rust and wgpu. Catalogue games launch with their assigned runtime and defaults.
5. **Polish:** one CRT/LCD shader preset, reliable progress persistence, interruption handling and error states.
6. **Expansion:** add a second statically linked core to validate symbol isolation, then expand platforms and catalogue selectively.

MVP acceptance: a fresh installation on Apple TV can browse the online catalogue, launch a game without a Mac, play with a controller, return to the library and restore supported game progress after relaunch. Cached games work offline while retained. Failed downloads, unsupported saves and unavailable cloud services are handled visibly.

## 13. Open decisions and risks

- Project name, pricing and business model remain undecided.
- Exact core selection depends on quality, tvOS compatibility and licensing.
- Rust/wgpu tvOS integration and multi-core static linking are unverified engineering risks.
- Catalogue size and commercial redistribution rights require a real licence audit.
- Persistent tvOS saves and offline guarantees need device testing.
- Static hosting provider, bandwidth limits and long-term community submission process remain open.

The central product principle is convenience: the player chooses a game, not a machine to emulate. Keep the first release small and prove that experience before expanding the number of supported systems.
