#!/bin/sh
# Downloads the pinned standalone Kotlin LSP into .tools/kotlin-lsp/<version> (project-local).
# Source: https://github.com/Kotlin/kotlin-lsp/releases/tag/kotlin-lsp%2Fv271.2085.0
# Launch: .tools/kotlin-lsp/<version>/bin/intellij-server --stdio
set -eu
VERSION=271.2085.0
SHA256=2d22388f58be6f4dfa7a8f18c1e231871164dcacc16e407559029d7232816b4a
ROOT=$(cd "$(dirname "$0")/.." && pwd)
DEST="$ROOT/.tools/kotlin-lsp/$VERSION"
if [ -x "$DEST/bin/intellij-server" ]; then
  echo "kotlin-lsp $VERSION already installed at $DEST"
  exit 0
fi
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) NAME="kotlin-server-$VERSION-aarch64.sit" ;;
  *) echo "unsupported host: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
mkdir -p "$(dirname "$DEST")"
TMP=$(mktemp -d "$(dirname "$DEST")/.download.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
curl -fsSL -o "$TMP/$NAME" "https://download.jetbrains.com/language-server/kotlin-server/$VERSION/$NAME"
echo "$SHA256  $TMP/$NAME" | shasum -a 256 -c -
mkdir -p "$TMP/x"
ditto -x -k "$TMP/$NAME" "$TMP/x"
# The archive has a single top-level directory; install its contents as $DEST.
set -- "$TMP"/x/*
if [ $# -eq 1 ] && [ -d "$1" ]; then SRC=$1; else SRC="$TMP/x"; fi
chmod +x "$SRC/bin/intellij-server"
rm -rf "$DEST"
mv "$SRC" "$DEST"
echo "kotlin-lsp $VERSION installed at $DEST"
