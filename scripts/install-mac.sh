#!/usr/bin/env bash
# Builds Sixide on a Mac and installs it for this user: the app, and the plugin as Audio Unit
# (for Logic), VST3 and CLAP.
# With --package it installs nothing and makes sixide-mac.zip instead, for Apple and Intel Macs.
set -euo pipefail
cd "$(dirname "$0")/.."

xcode-select -p >/dev/null 2>&1 || { echo "First run: xcode-select --install"; exit 1; }
command -v cargo >/dev/null || { echo "Rust is missing. Get it from https://rustup.rs and run this again."; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=11.0
out=target/mac
rm -rf "$out"
mkdir -p "$out/bin"
if [[ "${1:-}" == "--package" ]]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
        rustup target add $t
        cargo build --release --locked --target $t -p sixide-app -p sixide-plugin
    done
    for f in sixide libsixide.dylib; do
        lipo -create target/{aarch64,x86_64}-apple-darwin/release/$f -output "$out/bin/$f"
    done
else
    cargo build --release --locked -p sixide-app -p sixide-plugin
    cp target/release/sixide target/release/libsixide.dylib "$out/bin/"
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r major minor patch <<<"$version"
mkdir -p "$out/icon.iconset"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon/sixide.png --out "$out/icon.iconset/icon_${s}x${s}.png" >/dev/null
done
iconutil -c icns "$out/icon.iconset" -o "$out/sixide.icns"

# bundle FOLDER BINARY PACKAGE_TYPE IDENTIFIER [EXTRA_PLIST]
bundle() {
    mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources"
    cp "$2" "$1/Contents/MacOS/Sixide"
    cp "$out/sixide.icns" "$1/Contents/Resources/"
    printf '%s????' "$3" > "$1/Contents/PkgInfo"
    cat > "$1/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>Sixide</string>
    <key>CFBundleIconFile</key><string>sixide</string>
    <key>CFBundleIdentifier</key><string>$4</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>Sixide</string>
    <key>CFBundlePackageType</key><string>$3</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    ${5:-}
</dict></plist>
P
    plutil -lint -s "$1/Contents/Info.plist"
    codesign --force --deep --sign - "$1"
}

audio_unit="<key>AudioComponents</key><array><dict>
        <key>name</key><string>Sixide: Sixide</string>
        <key>description</key><string>Six-voice analogue synthesizer</string>
        <key>factoryFunction</key><string>GetPluginFactoryAUV2</string>
        <key>manufacturer</key><string>Indy</string>
        <key>type</key><string>aumu</string>
        <key>subtype</key><string>Sxid</string>
        <key>version</key><integer>$((major * 65536 + minor * 256 + patch))</integer>
        <key>sandboxSafe</key><true/>
        <key>resourceUsage</key><dict>
            <key>temporary-exception.files.all.read-write</key><true/>
        </dict>
        <key>tags</key><array><string>Synthesizer</string></array>
    </dict></array>"

id=io.github.indywh.sixide
plugin=$out/bin/libsixide.dylib
pack=$out/Sixide
bundle "$pack/Sixide.app" "$out/bin/sixide" APPL $id
bundle "$pack/Sixide.component" "$plugin" BNDL $id.component "$audio_unit"
bundle "$pack/Sixide.vst3" "$plugin" BNDL $id.vst3
bundle "$pack/Sixide.clap" "$plugin" BNDL $id.clap

cp scripts/mac-install.sh "$pack/install.sh"
if [[ "${1:-}" == "--package" ]]; then
    cp docs/mac.txt "$pack/How to install.txt"
    cp -R LICENSE README.md "$pack/"
    rm -f sixide-mac.zip
    ditto -c -k --keepParent "$pack" sixide-mac.zip
    echo "Made sixide-mac.zip"
else
    bash "$pack/install.sh"
fi
