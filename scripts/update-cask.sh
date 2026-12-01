#!/bin/sh
# Points the RAD cask of the Homebrew tap (github.com/igr/homebrew-tap) at release N: its version
# and the SHA-256 of RAD-N.zip, which GitHub keeps for the release asset. Commits and pushes the
# cask when it changed. Usage: scripts/update-cask.sh N
#
# The release workflow runs it with TAP_TOKEN (the HOMEBREW_TAP_TOKEN secret: a fine-grained
# token with Contents read and write on igr/homebrew-tap). Without TAP_TOKEN, git uses your own
# GitHub login, so you can run it by hand when the workflow step failed.
set -eu
N=${1:?usage: update-cask.sh N}
ZIP="RAD-$N.zip"

DIGEST=$(gh api "repos/igr/rad/releases/tags/v$N" \
  --jq ".assets[] | select(.name == \"$ZIP\") | .digest")
SHA=${DIGEST#sha256:}
if [ -z "$DIGEST" ] || [ "$SHA" = "$DIGEST" ]; then
  echo "Release v$N has no SHA-256 for $ZIP." >&2
  exit 1
fi

if [ -n "${TAP_TOKEN:-}" ]; then
  TAP="https://x-access-token:$TAP_TOKEN@github.com/igr/homebrew-tap.git"
else
  TAP="https://github.com/igr/homebrew-tap.git"
fi
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
git clone -q "$TAP" "$WORK/tap"
cd "$WORK/tap"
sed -i '' -e "s/^  version \".*\"$/  version \"$N\"/" \
  -e "s/^  sha256 \".*\"$/  sha256 \"$SHA\"/" Casks/rad.rb
if git diff --quiet; then
  echo "The cask already installs RAD $N."
  exit 0
fi
git -c user.name="github-actions[bot]" \
  -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit -q -am "RAD $N"
git push -q origin HEAD:main
echo "The cask now installs RAD $N ($SHA)."
