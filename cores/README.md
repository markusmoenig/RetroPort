# Emulator cores

SameBoy builds from the included 1.0.5 source. The Mac app loads additional Libretro cores from its `Contents/Frameworks` directory. In a source checkout, the app looks under `cores/macos-aarch64/` or `cores/macos-x86_64/`. Run `scripts/fetch-macos-cores.sh` to get the official Libretro binaries for your Mac. `RETROPORT_CORE_DIR` can point at a directory of locally built cores.

Run `scripts/fetch-apple-cores.sh ios` or `scripts/fetch-apple-cores.sh tvos` to download the official arm64 Libretro cores for iPad or Apple TV. Xcode embeds and signs them as frameworks in the device builds.

The Mac, iPad, and Apple TV builds prepared here use the following Libretro revisions. The source links identify those builds.

| Platform | Core source | Licence |
| --- | --- | --- |
| Game Boy / Game Boy Color | [SameBoy 1.0.5](https://github.com/LIJI32/SameBoy/tree/v1.0.5) | [SameBoy licence](sameboy/LICENSE) |
| Game Boy Advance | [mGBA 7a12d6d](https://github.com/mgba-emu/mgba/tree/7a12d6d) | [MPL 2.0](licenses/mGBA-MPL-2.0.txt) |
| NES | [FCEUmm fb919fb](https://github.com/libretro/libretro-fceumm/tree/fb919fb) | [GPL 2.0](licenses/FCEUmm-GPL-2.0.txt) |
| SNES | [Snes9x 204ea1c](https://github.com/snes9xgit/snes9x/tree/204ea1c) | [Snes9x noncommercial licence](licenses/Snes9x.txt) |
| Commodore 64 | [VICE 9dba373](https://github.com/libretro/vice-libretro/tree/9dba373) | [GPL 2.0](licenses/VICE-GPL-2.0.txt) |
| Amiga | [PUAE d366f77](https://github.com/libretro/libretro-uae/tree/d366f77) | [GPL 2.0](licenses/PUAE-GPL-2.0.txt) |
| Atari 2600 | [Stella b52ccb02e](https://github.com/stella-emu/stella/tree/b52ccb02e) | [GPL 2.0 or later](licenses/Stella-GPL-2.0.txt), [copyright notice](licenses/Stella-Copyright.txt) |
| Sega Master System / Mega Drive / Game Gear | [Genesis Plus GX 51348f6](https://github.com/ekeeke/Genesis-Plus-GX/tree/51348f6) | [Noncommercial licence](licenses/Genesis-Plus-GX.txt) |

PUAE uses its integrated AROS Kickstart replacement and emulates an Amiga 1200 for the current Amiga catalogue.
