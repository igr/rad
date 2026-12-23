#!/bin/sh
# Builds a local, ad-hoc signed "RAD.app" in dist/.
# Not notarized: for use on this Mac (see docs/setup.md for distribution notes).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

"$ROOT/scripts/bootstrap-zig.sh" >/dev/null
# rustup's cargo reads rust-toolchain.toml. Homebrew's does not.
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --locked

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Release N is N.0.0 in Cargo.toml (Cargo needs three parts); the app shows N.
VERSION=${VERSION%.0.0}
APP="$ROOT/dist/RAD.app"
STAGE="$ROOT/dist/.stage-$$"
mkdir -p "$STAGE/RAD.app/Contents/MacOS" "$STAGE/RAD.app/Contents/Resources"
cp target/release/rad "$STAGE/RAD.app/Contents/MacOS/rad"
cp assets/AppIcon.icns "$STAGE/RAD.app/Contents/Resources/AppIcon.icns"
cp THIRD_PARTY_NOTICES.md "$STAGE/RAD.app/Contents/Resources/THIRD_PARTY_NOTICES.md"
cat > "$STAGE/RAD.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>RAD</string>
  <key>CFBundleDisplayName</key><string>RAD</string>
  <key>CFBundleIdentifier</key><string>dev.oblac.rad</string>
  <key>CFBundleExecutable</key><string>rad</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>A program in a RAD terminal wants to use the microphone.</string>
</dict>
</plist>
PLIST
codesign --force --sign - --timestamp=none "$STAGE/RAD.app"
codesign --verify --strict "$STAGE/RAD.app"
# Replace the previous bundle only after the new one is complete.
if [ -d "$APP" ]; then
  mv "$APP" "$STAGE/previous.app"
fi
mv "$STAGE/RAD.app" "$APP"
rm -rf "$STAGE"
echo "$APP"
