#!/bin/sh
set -eu

repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
case "$(uname -m)" in
  arm64) buildbot_arch=arm64; rust_arch=aarch64 ;;
  x86_64) buildbot_arch=x86_64; rust_arch=x86_64 ;;
  *) echo "Unsupported Mac architecture" >&2; exit 1 ;;
esac

destination="$repo/cores/macos-$rust_arch"
staging=$(mktemp -d "${TMPDIR:-/tmp}/retroport-cores.XXXXXXXX")
trap 'rm -rf "$staging"' EXIT

mkdir -p "$destination"
for core in mgba fceumm snes9x vice_x64sc puae stella genesis_plus_gx; do
  library="${core}_libretro.dylib"
  [ ! -s "$destination/$library" ] || continue
  archive="$staging/$library.zip"
  url="https://buildbot.libretro.com/nightly/apple/osx/$buildbot_arch/latest/$library.zip"
  curl --fail --silent --show-error --location --retry 2 "$url" -o "$archive"
  unzip -p "$archive" "$library" > "$staging/$library"
  lipo -verify_arch "$buildbot_arch" "$staging/$library"
  install -m 755 "$staging/$library" "$destination/$library"
done
