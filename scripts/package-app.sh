#!/bin/sh
# Builds a local, ad-hoc signed "Vibe Control Room.app" in dist/.
# Not notarized: for use on this Mac (see docs/setup.md for distribution notes).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

"$ROOT/scripts/bootstrap-zig.sh" >/dev/null
cargo build --release --locked

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP="$ROOT/dist/Vibe Control Room.app"
STAGE="$ROOT/dist/.stage-$$"
mkdir -p "$STAGE/Vibe Control Room.app/Contents/MacOS" "$STAGE/Vibe Control Room.app/Contents/Resources"
cp target/release/vcr "$STAGE/Vibe Control Room.app/Contents/MacOS/vcr"
cp assets/AppIcon.icns "$STAGE/Vibe Control Room.app/Contents/Resources/AppIcon.icns"
cp THIRD_PARTY_NOTICES.md "$STAGE/Vibe Control Room.app/Contents/Resources/THIRD_PARTY_NOTICES.md"
cat > "$STAGE/Vibe Control Room.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Vibe Control Room</string>
  <key>CFBundleDisplayName</key><string>Vibe Control Room</string>
  <key>CFBundleIdentifier</key><string>dev.vcr.VibeControlRoom</string>
  <key>CFBundleExecutable</key><string>vcr</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - --timestamp=none "$STAGE/Vibe Control Room.app"
codesign --verify --strict "$STAGE/Vibe Control Room.app"
# Replace the previous bundle only after the new one is complete.
if [ -d "$APP" ]; then
  mv "$APP" "$STAGE/previous.app"
fi
mv "$STAGE/Vibe Control Room.app" "$APP"
rm -rf "$STAGE"
echo "$APP"
