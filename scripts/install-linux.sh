#!/usr/bin/env bash
# Installs Sixide for this user: the desktop app, the CLAP plugin and the VST3 plugin.
# It uses the ready-made programs in prebuilt/ if they are there. With --build it compiles them.
set -euo pipefail
cd "$(dirname "$0")/.."

pre=prebuilt/linux-x86_64
if [[ "${1:-}" == "--build" || ! -f $pre/sixide || "$(uname -m)" != "x86_64" ]]; then
    command -v cargo >/dev/null || { echo "Rust is missing. Get it from https://rustup.rs and run this again."; exit 1; }
    pkg-config --exists alsa || { echo "First run: sudo apt install build-essential pkg-config libasound2-dev"; exit 1; }
    cargo build --release -p sixide-app -p sixide-plugin
    app=target/release/sixide plugin=target/release/libsixide.so
else
    app=$pre/sixide plugin=$pre/libsixide.so
fi

data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$app" "$HOME/.local/bin/sixide"
install -Dm755 "$plugin" "$HOME/.clap/Sixide.clap"
install -Dm755 "$plugin" "$HOME/.vst3/Sixide.vst3/Contents/x86_64-linux/Sixide.so"
install -Dm644 assets/icon/sixide.png "$data/icons/hicolor/512x512/apps/sixide.png"
mkdir -p "$data/applications"
cat > "$data/applications/sixide.desktop" <<D
[Desktop Entry]
Type=Application
Name=Sixide
Comment=Six-voice analogue synthesizer
Exec=$HOME/.local/bin/sixide
Icon=sixide
Categories=AudioVideo;Audio;Music;Midi;
StartupWMClass=sixide
D
echo "Sixide is installed."
echo "Start it from your applications, or run: ~/.local/bin/sixide"
echo "Music programs find the plugin in ~/.clap and ~/.vst3 at their next scan."
