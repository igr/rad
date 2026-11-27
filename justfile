# VCR (Vibe Control Review) on this Mac. `just` lists the recipes.

app := "dist/VCR.app"

_default:
    @just --list

# Remove the build output: target/ and the app bundle in dist/
clean:
    cargo clean
    rm -rf dist

# Build the ad-hoc signed app bundle in dist/
build:
    ./scripts/package-app.sh

# Build the app, then open it
run: build
    @if pgrep -qf "{{app}}/Contents/MacOS/vcr"; then echo "VCR is already running. Quit it (Cmd-Q) to load the new build."; fi
    open "{{app}}"
