#!/bin/sh
# Builds target/rivvet.app, with the terminal tool inside. RIVVET_SIGN names a signing identity. Without one the app
# gets a signature that is only good on this computer, and macOS asks about folders again after each new build.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
cargo build --release --manifest-path ../Cargo.toml -p rivvet --target-dir target/tool

app=target/rivvet.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icon.iconset
cp target/release/rivvet-app target/tool/release/rivvet "$app/Contents/MacOS/"
for size in 16 32 128 256 512; do
    sips -s format png -z $size $size assets/icon.svg --out "target/icon.iconset/icon_${size}x${size}.png" >/dev/null
    twice=$((size * 2))
    sips -s format png -z $twice $twice assets/icon.svg --out "target/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns target/icon.iconset -o "$app/Contents/Resources/icon.icns"
python3 ../scripts/licences.py . "$app/Contents/Resources/Licences.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>rivvet</string>
    <key>CFBundleDisplayName</key><string>rivvet</string>
    <key>CFBundleIdentifier</key><string>dev.strictnull.rivvet.app</string>
    <key>CFBundleExecutable</key><string>rivvet-app</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null
sign=${RIVVET_SIGN:--}
codesign --force --options runtime --identifier dev.strictnull.rivvet --sign "$sign" "$app/Contents/MacOS/rivvet"
codesign --force --options runtime --sign "$sign" "$app"
codesign --verify --deep --strict "$app"
echo "Built $app"
