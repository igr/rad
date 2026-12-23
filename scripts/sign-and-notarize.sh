#!/bin/sh
# Signs an app bundle with a Developer ID certificate, has Apple notarize it, and staples the
# ticket to it, so a downloaded copy opens without a warning. Without the Apple secrets it does
# nothing (and says so): the bundle stays ad-hoc signed.
#
# Environment (the release workflow takes it from the repository's secrets):
#   APPLE_CERTIFICATE_P12       the "Developer ID Application" certificate, .p12, base64
#   APPLE_CERTIFICATE_PASSWORD  its export password
#   APPLE_API_KEY_P8            an App Store Connect API key, .p8, base64
#   APPLE_API_KEY_ID            its key ID
#   APPLE_API_ISSUER_ID         its issuer ID
set -eu
APP=${1:?usage: sign-and-notarize.sh path/to/App.app}
if [ -z "${APPLE_CERTIFICATE_P12:-}" ] || [ -z "${APPLE_API_KEY_P8:-}" ]; then
  echo "No Apple signing secrets: $APP stays ad-hoc signed."
  exit 0
fi

WORK=$(mktemp -d)
KEYCHAIN="$WORK/signing.keychain-db"
KEYCHAIN_PASSWORD=$(uuidgen)
trap 'security delete-keychain "$KEYCHAIN" 2>/dev/null || true; rm -rf "$WORK"' EXIT

# A temporary keychain that holds only the certificate.
printf '%s' "$APPLE_CERTIFICATE_P12" | base64 --decode > "$WORK/certificate.p12"
security create-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security set-keychain-settings -lut 21600 "$KEYCHAIN"
security unlock-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security import "$WORK/certificate.p12" -k "$KEYCHAIN" -P "$APPLE_CERTIFICATE_PASSWORD" \
  -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KEYCHAIN_PASSWORD" \
  "$KEYCHAIN" >/dev/null
# shellcheck disable=SC2046 # keychain paths have no spaces
security list-keychains -d user -s "$KEYCHAIN" $(security list-keychains -d user | tr -d '"')
IDENTITY=$(security find-identity -v -p codesigning "$KEYCHAIN" \
  | awk '/Developer ID Application/ { print $2; exit }')
if [ -z "$IDENTITY" ]; then
  echo "The certificate has no Developer ID Application identity." >&2
  exit 1
fi

# Notarization needs the hardened runtime and a secure timestamp. With the hardened runtime,
# macOS lets a program in a RAD terminal ask for the microphone only with this entitlement.
cat > "$WORK/entitlements.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.device.audio-input</key><true/>
</dict>
</plist>
PLIST
codesign --force --options runtime --timestamp --entitlements "$WORK/entitlements.plist" \
  --sign "$IDENTITY" --keychain "$KEYCHAIN" "$APP"
codesign --verify --strict "$APP"

printf '%s' "$APPLE_API_KEY_P8" | base64 --decode > "$WORK/api-key.p8"
ditto -c -k --keepParent "$APP" "$WORK/notarize.zip"
RESULT=$(xcrun notarytool submit "$WORK/notarize.zip" --key "$WORK/api-key.p8" \
  --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER_ID" --wait --output-format json)
echo "$RESULT"
field() { printf '%s' "$RESULT" | python3 -I -c "import json, sys; print(json.load(sys.stdin)['$1'])"; }
if [ "$(field status)" != "Accepted" ]; then
  # Apple's log says what to fix.
  xcrun notarytool log "$(field id)" --key "$WORK/api-key.p8" \
    --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER_ID"
  exit 1
fi
xcrun stapler staple "$APP"
spctl --assess --type execute --verbose "$APP"
echo "Signed with $IDENTITY and notarized: $APP"
