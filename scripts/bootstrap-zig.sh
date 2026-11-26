#!/bin/sh
# Downloads the pinned Zig toolchain into .tools/zig/<version> (project-local).
set -eu
VERSION=0.17.0
SHA256=b607e9b9234790a008116ae5bdb71c6243b84b9fb42a53a9e70fde41c06c536a
ROOT=$(cd "$(dirname "$0")/.." && pwd)
DEST="$ROOT/.tools/zig/$VERSION"
if [ -x "$DEST/zig" ]; then
  echo "zig $VERSION already installed at $DEST"
  exit 0
fi
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) TARGET=aarch64-macos; ;;
  *) echo "unsupported host: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
NAME="zig-$TARGET-$VERSION"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
curl -fsSL -o "$TMP/$NAME.tar.xz" "https://ziglang.org/download/$VERSION/$NAME.tar.xz"
echo "$SHA256  $TMP/$NAME.tar.xz" | shasum -a 256 -c -
mkdir -p "$TMP/x"
tar -xJf "$TMP/$NAME.tar.xz" -C "$TMP/x"
mkdir -p "$(dirname "$DEST")"
mv "$TMP/x/$NAME" "$DEST"
"$DEST/zig" version
