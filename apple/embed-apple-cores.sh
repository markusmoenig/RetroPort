#!/bin/sh
set -eu

case "$PLATFORM_NAME" in
  iphoneos) platform=ios; bundle_platform=iPhoneOS; minimum="$IPHONEOS_DEPLOYMENT_TARGET" ;;
  appletvos) platform=tvos; bundle_platform=AppleTVOS; minimum="$TVOS_DEPLOYMENT_TARGET" ;;
  *) exit 0 ;;
esac
repo=$(CDPATH='' cd -- "$SRCROOT/.." && pwd)
frameworks="$TARGET_BUILD_DIR/$FRAMEWORKS_FOLDER_PATH"
resources="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/CoreLicences"
mkdir -p "$frameworks" "$resources/licenses" "$resources/sameboy"
for core in mgba fceumm snes9x vice_x64sc puae stella genesis_plus_gx; do
  library="$repo/cores/$platform-aarch64/$core.dylib"
  if [ ! -s "$library" ]; then
    echo "error: Missing $core for $platform. Run ./scripts/fetch-apple-cores.sh $platform from the repository root." >&2
    exit 1
  fi
  framework="$frameworks/$core.framework"
  mkdir -p "$framework"
  cp "$library" "$framework/$core"
  xcrun install_name_tool -id "@rpath/$core.framework/$core" "$framework/$core"
  cat > "$framework/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>$core</string>
  <key>CFBundleIdentifier</key><string>$PRODUCT_BUNDLE_IDENTIFIER.core.$(printf '%s' "$core" | tr _ -)</string>
  <key>CFBundleName</key><string>$core</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleSupportedPlatforms</key><array><string>$bundle_platform</string></array>
  <key>MinimumOSVersion</key><string>$minimum</string>
</dict>
</plist>
EOF
  if [ "${CODE_SIGNING_ALLOWED:-YES}" != NO ]; then
    codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" "$framework"
  fi
done
cp "$repo"/cores/licenses/* "$resources/licenses/"
cp "$repo/cores/README.md" "$resources/"
cp "$repo/cores/sameboy/LICENSE" "$resources/sameboy/"
