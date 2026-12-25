#!/bin/sh
# Builds target/Lockline.app, with the terminal tool inside. LOCKLINE_SIGN names a signing identity. Without one the app
# gets a signature that is only good on this computer, and macOS asks about folders again after each new build.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
cargo build --release --manifest-path ../Cargo.toml -p lockline --target-dir target/tool

app=target/Lockline.app
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/icon.iconset
cp target/release/lockline-app target/tool/release/lockline "$app/Contents/MacOS/"
for size in 16 32 128 256 512; do
    sips -s format png -z $size $size assets/icon.svg --out "target/icon.iconset/icon_${size}x${size}.png" >/dev/null
    twice=$((size * 2))
    sips -s format png -z $twice $twice assets/icon.svg --out "target/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns target/icon.iconset -o "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Lockline</string>
    <key>CFBundleDisplayName</key><string>Lockline</string>
    <key>CFBundleIdentifier</key><string>dev.strictnull.lockline.app</string>
    <key>CFBundleExecutable</key><string>lockline-app</string>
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
sign=${LOCKLINE_SIGN:--}
codesign --force --options runtime --identifier dev.strictnull.lockline --sign "$sign" "$app/Contents/MacOS/lockline"
codesign --force --options runtime --sign "$sign" "$app"
codesign --verify --deep --strict "$app"
echo "Built $app"
