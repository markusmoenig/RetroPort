# RetroPort

RetroPort is a shared library of freely distributable games for classic hardware. Browse featured games, filter by system, and press **Play** to start the emulator. The catalogue includes Game Boy, Game Boy Color, Game Boy Advance, NES, SNES, Commodore 64, Amiga, Atari 2600, Sega Master System, Mega Drive / Genesis, and Game Gear.

Native builds are available for macOS, iPadOS, and tvOS. Windows and Linux users can play through the [web build](website/README.md) in a compatible browser. Native Windows and Linux support is planned.

## macOS

On a Mac with Rust and the Xcode command-line tools installed, run these commands from the repository root.

```sh
./scripts/fetch-macos-cores.sh
cargo run --release --locked
```

Use Tab or the arrow keys to move focus and Return to select, or click **Play**. Open a game’s artwork to see details and credits. Press **Esc** during a game to save progress and go back to the library. **Continue** restores progress after restarting the app. Closing the game window also saves progress. Bundled and cached games work offline. See the [emulator core sources and licences](cores/README.md).

| Mac key | Game Boy control |
| --- | --- |
| Arrow keys | D-pad |
| X | A (dash) |
| Z | B (flap) |
| Return | Start |
| Left Shift | Select |
| Escape | Save and return to the library |

## Shared controls

The [Rust controls crate](controls/src/lib.rs) maps keyboard keys and physical controller positions to the emulated system's buttons. The browser uses those profiles for touch buttons and standard gamepads. The Mac app reads supported controllers through Apple's Game Controller framework. For example, the bottom face button sends **A** to Game Boy games and **B** to SNES games on either client. Keyboard-based computer games can still take text input.

A native iPadOS or tvOS frontend can use the same profiles with Apple Game Controller. A Siri Remote can handle menu navigation, and gameplay with more controls needs a full gamepad.

## iPad and Apple TV

The native [iPad and Apple TV apps](apple/README.md) run the shared Rust library and the Mac app’s bundled catalogue through wgpu and Metal.

## Website

The React site frame mounts the same Rust/wgpu library in a browser canvas. It plays the same catalogue in the browser. See the [website build and preview instructions](website/README.md).

## Static catalogue

The release builds its library from `games/<system>/<game-id>/game.toml` and each game's `screenshot.png`. Set `RETROPORT_CATALOG_URL` to refresh from a published catalogue. Relative artwork and ROM URLs resolve against that manifest. The exporter includes ROMs supplied in the game folders and their redistribution notices. RetroPort keeps the last valid copy and verifies ROM size and SHA-256 before writing it to the cache.

```sh
RETROPORT_CATALOG_URL=https://OWNER.github.io/REPOSITORY/v1/catalog.json cargo run --release --locked
```

For local testing, export the static files and serve them from a second terminal.

```sh
cargo run --locked -p retroport-catalogue -- target/catalog
python3 -m http.server 8000 --bind 127.0.0.1 --directory target/catalog
```

Set `RETROPORT_CATALOG_URL=http://127.0.0.1:8000/v1/catalog.json`. `RETROPORT_DATA_DIR` can point to a scratch directory to test fresh downloads and saves.

See the [catalogue contribution guide](catalog/README.md) for publishing and submitting games through a pull request.

## Credits and licences

- *Tobu Tobu Girl* by Tangram Games (Simon Jonas Larsen and Lukas Erritsø Hansen), with music and sound by potato-tan. The [game source](https://github.com/SimonLarsen/tobutobugirl) is [MIT-licensed](games/gb/tobutobugirl/LICENSE-MIT.txt) and the game assets are [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The bundled ROM is the unmodified Game Boy release from the [gbdev Homebrew Hub archive](https://github.com/gbdev/database/tree/master/entries/tobutobugirl). Its SHA-256 is `5d3871cae77db2287807e8914fd21f76203e73aa3fec20955489d45cb4571d8f`. [Creator's game page](https://tangramgames.itch.io/tobutobugirl)
- *µCity* by Antonio Niño Díaz. The bundled ROM is the [creator’s v1.3 release](https://github.com/AntonioND/ucity/releases/tag/v1.3). Its code is GPL-3.0-or-later and its media is CC BY-SA 4.0. [Corresponding v1.3 source](games/gbc/ucity/ucity-v1.3-source.tar.gz)
- *2048-gb*, *Dawn Will Come*, *Dusky Dungeon*, and *8 Bit Island* include credits, licences, and provenance in their game folders. [2048-gb](games/gb/2048-gb/NOTICE.md), [Dawn Will Come](games/gb/dawn-will-come/NOTICE.md), [Dusky Dungeon](games/gbc/dusky-dungeon/NOTICE.md), [8 Bit Island](games/c64/8-bit-island/NOTICE.md)
- The [SameBoy v1.0.5](https://github.com/LIJI32/SameBoy/tree/v1.0.5) Libretro core and its open boot ROMs are bundled under the [SameBoy licence](cores/sameboy/LICENSE). The binaries in `cores/sameboy/boot` were assembled from the included `BootROMs` source using the upstream `make bootroms` target and RGBDS 1.0.4.
