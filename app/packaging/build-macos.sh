#!/usr/bin/env bash
# Baut "Busy Light.app" (Universal: arm64 + x86_64) und BusyLight-<version>.dmg nach app/dist/.
# Voraussetzungen: macOS mit Xcode Command Line Tools, rustup, python3.
source "$(dirname "$0")/common.sh"

[ "$(uname)" = "Darwin" ] || { echo "Nur unter macOS ausführbar" >&2; exit 1; }

export MACOSX_DEPLOYMENT_TARGET=11.0
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

cd "$APP_DIR"
for t in "${TARGETS[@]}"; do
    rustup target add "$t" >/dev/null
    cargo build --release --locked --target "$t"
done

APP="$DIST_DIR/$APP_NAME.app"
WORK="$BUILD_DIR/macos"
rm -rf "$APP" "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$WORK"

lipo -create -output "$APP/Contents/MacOS/busylight" \
    "target/aarch64-apple-darwin/release/busylight" \
    "target/x86_64-apple-darwin/release/busylight"

# App-Icon: PNGs in allen Größen → .iconset → .icns
ICONSET="$WORK/BusyLight.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
    python3 "$PACKAGING_DIR/make_icon.py" png "$s" "$ICONSET/icon_${s}x${s}.png"
    python3 "$PACKAGING_DIR/make_icon.py" png "$((s * 2))" "$ICONSET/icon_${s}x${s}@2x.png"
done
iconutil -c icns -o "$APP/Contents/Resources/BusyLight.icns" "$ICONSET"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>de</string>
    <key>CFBundleExecutable</key>
    <string>busylight</string>
    <key>CFBundleIconFile</key>
    <string>BusyLight</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSUIElement</key>
    <true/>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSHumanReadableCopyright</key>
    <string>Busy Light</string>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Ad-hoc-Signatur (keine Apple-ID, keine Notarisierung)
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# DMG: App + Verknüpfung auf /Applications
DMG="$DIST_DIR/BusyLight-$VERSION.dmg"
STAGE="$WORK/dmg"
rm -rf "$STAGE" "$DMG"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "$APP_NAME $VERSION" -srcfolder "$STAGE" -fs HFS+ \
    -format UDZO -ov "$DMG" >/dev/null

echo
echo "Fertig:"
echo "  $APP"
echo "  $DMG"
