#!/bin/sh
set -eu

case "${1:-}" in
  ios) marker=IOS; legacy=LC_VERSION_MIN_IPHONEOS ;;
  tvos) marker=TVOS; legacy=LC_VERSION_MIN_TVOS ;;
  *) echo "Usage: $0 ios|tvos" >&2; exit 1 ;;
esac
platform=$1
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
destination="$repo/cores/$platform-aarch64"
staging=$(mktemp -d "${TMPDIR:-/tmp}/retroport-apple-cores.XXXXXXXX")
trap 'rm -rf "$staging"' EXIT

mkdir -p "$destination"
for core in mgba fceumm snes9x vice_x64sc puae stella genesis_plus_gx; do
  [ ! -s "$destination/$core.dylib" ] || continue
  case "$core" in
    mgba) library=mgba_libretro.dylib ;;
    *) library="${core}_libretro_$platform.dylib" ;;
  esac
  archive="$staging/$library.zip"
  url="https://buildbot.libretro.com/nightly/apple/$platform-arm64/latest/$library.zip"
  curl --fail --silent --show-error --location --retry 2 "$url" -o "$archive"
  unzip -p "$archive" "$library" > "$staging/$library"
  xcrun lipo -verify_arch arm64 "$staging/$library"
  if ! xcrun vtool -show-build "$staging/$library" | awk -v marker="$marker" -v legacy="$legacy" '
    $1 == "cmd" && $2 == legacy { match_platform = 1 }
    $1 == "platform" && $2 == marker { match_platform = 1 }
    END { exit !match_platform }
  '; then
    echo "The $core download has no $platform device slice" >&2
    exit 1
  fi
  install -m 755 "$staging/$library" "$destination/$core.dylib"
done
