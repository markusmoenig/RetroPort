#!/bin/sh
set -eu

export PATH="$HOME/.cargo/bin:$PATH"
case "$PLATFORM_NAME" in
  iphoneos) target=aarch64-apple-ios ;;
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  appletvos) target=aarch64-apple-tvos ;;
  appletvsimulator) target=aarch64-apple-tvos-sim ;;
  *) echo "Unsupported platform: $PLATFORM_NAME" >&2; exit 1 ;;
esac

repo=$(CDPATH='' cd -- "$SRCROOT/.." && pwd)
export CARGO_TARGET_DIR="${RETROPORT_CARGO_TARGET_DIR:-$BUILD_DIR/RetroPortRust}"
cargo build --manifest-path "$repo/Cargo.toml" --locked --release -p retroport-apple --target "$target"
mkdir -p "$BUILT_PRODUCTS_DIR"
cp "$CARGO_TARGET_DIR/$target/release/libretroport_apple.a" "$BUILT_PRODUCTS_DIR/libretroport_apple.a"

licenses="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/GameLicences"
case "$PLATFORM_NAME" in
  iphoneos|appletvos)
    "$SRCROOT/embed-apple-cores.sh"
    set -- "$repo"/games/*/*
    ;;
  *) set -- "$repo"/games/gb/* "$repo"/games/gbc/* ;;
esac
for game in "$@"; do
  destination="$licenses/${game##*/}"
  mkdir -p "$destination"
  for item in "$game"/LICENSE* "$game"/NOTICE.md "$game"/*-source.tar.gz; do
    if [ -f "$item" ]; then cp "$item" "$destination/"; fi
  done
done
