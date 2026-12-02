# Terra7

Game, graphics, and sound by Cisano Carmelo. The NTSC ROM is the unmodified [FredyGames build](https://fredygames.com/games/terra7/) of [revision 586275f](https://github.com/Cisano/Terra7/tree/586275f58091f330e93bb9604b339a24477c009c). This folder includes the corresponding source archive published with that build and the GNU GPL version 3. The game is licensed under GPL-3.0-or-later. RetroPort captured the screenshot from this ROM.

To reproduce the ROM, unpack the source archive and use [DASM 2.20.14.1](https://github.com/dasm-assembler/dasm/tree/2.20.14.1). From the unpacked game source, assemble `"Terra7 - NTSC.asm"` with `dasm "Terra7 - NTSC.asm" -f3 -I/path/to/dasm/machines/atari2600 -oterra7.a26`. The build uses DASM’s supplied `vcs.h`. The [original build recipe](https://fredygames.com/bundles/terra7/src/build-terra7.sh) documents the same command.
