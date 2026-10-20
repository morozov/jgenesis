#!/usr/bin/env bash

set -euo pipefail

cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 \
    | python3 -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "jgenesis-gui"))')

# Static linking keeps the bundle free of a separate SDL3 dylib
cargo build --release -p jgenesis-gui --features sdl3-static-link

app=target/release/jgenesis.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/jgenesis "$app/Contents/MacOS/jgenesis"

iconset=$(mktemp -d)/jgenesis.iconset
mkdir -p "$iconset"
for size in 16 32 128 256; do
    sips -z "$size" "$size" frontend/256x256.png --out "$iconset/icon_${size}x${size}.png" > /dev/null
    double=$((size * 2))
    if [ "$double" -le 256 ]; then
        sips -z "$double" "$double" frontend/256x256.png --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
    fi
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/jgenesis.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>jgenesis</string>
    <key>CFBundleDisplayName</key>
    <string>jgenesis</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.jsgroth.jgenesis</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>jgenesis</string>
    <key>CFBundleIconFile</key>
    <string>jgenesis</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.games</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

codesign --force --sign - "$app"

echo "Built $app"
