# RetroPort catalogue

Each game lives in `games/<system>/<game-id>/`. The system directory determines the platform, and the game directory name is its stable ID.

```text
games/
  amiga/
  atari2600/
  c64/
  gb/
    tobutobugirl/
      game.toml
      screenshot.png
      LICENSE-MIT.txt
      tobu.gb
  gbc/
    ucity/
      game.toml
      screenshot.png
  gba/
  gamegear/
  mastersystem/
  megadrive/
  nes/
  snes/
```

Mac and web support one-click playback for all catalogue platforms. Test new entries on both clients before submission.

## Submit a game by pull request

1. Create a folder with a unique lowercase game ID and put a `game.toml` and `screenshot.png` in it. Use the [µCity entry](../games/gbc/ucity/game.toml) as an example.
2. Include the game title, author, description, licence, and source link. Fill in the screenshot's author, licence, and source under `[artwork_credit]`. Add a licence file when the distribution terms require one.
3. Under `[rom]`, link the game build over HTTPS and record its exact byte size and SHA-256. To mirror a distributable build, add the unmodified ROM to the folder and set `file` to its filename. Include required notices and corresponding source in the same folder. To update a game, update the URL, size, checksum, and mirrored file together.
4. Optionally set `genre` to group the game on its shelf and `featured = true` to include it in the All games carousel.

## Export for GitHub Pages

Run this from the project root.

```sh
cargo run --locked -p retroport-catalogue -- target/catalog
```

Publish the contents of `target/catalog/` to an HTTPS host such as GitHub Pages. The export contains `v1/catalog.json`, artwork under `v1/artwork/`, optional mirrored ROMs under `v1/roms/`, and notices and corresponding source archives under `v1/licenses/`. Put licence files beginning with `LICENSE`, a `NOTICE.md`, and any corresponding archive ending in `-source.tar.gz` in the game folder. Clients load the generated feed, so one game-folder PR supplies the next publication.
