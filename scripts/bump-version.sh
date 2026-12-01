#!/bin/sh
# Sets the next release number and prints it. Releases are numbered 1, 2, 3…; Cargo needs three
# parts, so release N is `N.0.0` in Cargo.toml and in the rad entry of Cargo.lock.
set -eu
cd "$(dirname "$0")/.."
python3 -I - <<'EOF'
import pathlib
import re
import sys

toml = pathlib.Path("Cargo.toml")
text = toml.read_text()
found = re.search(r'^version = "(\d+)\.0\.0"$', text, re.M)
if not found:
    sys.exit("Cargo.toml: the version is not N.0.0")
n = int(found.group(1)) + 1
toml.write_text(text[: found.start()] + f'version = "{n}.0.0"' + text[found.end() :])

lock = pathlib.Path("Cargo.lock")
text, count = re.subn(
    r'(\[\[package\]\]\nname = "rad"\nversion = ")\d+\.0\.0(")',
    rf"\g<1>{n}.0.0\g<2>",
    lock.read_text(),
)
if count != 1:
    sys.exit("Cargo.lock: no rad package with an N.0.0 version")
lock.write_text(text)
print(n)
EOF
