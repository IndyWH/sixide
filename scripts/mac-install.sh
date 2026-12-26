#!/usr/bin/env bash
# Copies Sixide from this folder into your own Applications and plugin folders.
set -euo pipefail
cd "$(dirname "$0")"

plugins="$HOME/Library/Audio/Plug-Ins"
put() {
    mkdir -p "$2"
    rm -rf "${2:?}/$1"
    cp -R "$1" "$2/"
    # macOS blocks downloaded programs that Apple has not been paid to check. This lifts it for Sixide only.
    xattr -dr com.apple.quarantine "$2/$1" 2>/dev/null || true
}
put Sixide.app "$HOME/Applications"
put Sixide.component "$plugins/Components"
put Sixide.vst3 "$plugins/VST3"
put Sixide.clap "$plugins/CLAP"
killall -9 AudioComponentRegistrar 2>/dev/null || true

echo "Sixide is installed. The app is in the Applications folder of your home folder."
echo "In Logic, look under AU Instruments, Sixide. If Logic was open, close it and start it again."
