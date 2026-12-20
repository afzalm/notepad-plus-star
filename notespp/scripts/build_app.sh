#!/usr/bin/env bash
# Build Notes++.app for macOS.
# Usage: scripts/build_app.sh [--release|--debug]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT/.." && pwd)"
PROFILE="${1:---release}"
case "$PROFILE" in
  --release) CARGO_PROFILE="--release"; BIN_DIR="release" ;;
  --debug)   CARGO_PROFILE=""; BIN_DIR="debug" ;;
  *) echo "unknown profile $PROFILE"; exit 1 ;;
esac

APP_NAME="Notes++"
BUNDLE_ID="com.notespp.notespp"
VERSION="1.0.0"

APP="$ROOT/target/$BIN_DIR/$APP_NAME.app"

echo "==> cargo build $CARGO_PROFILE -p notespp-app"
cargo build $CARGO_PROFILE -p notespp-app

echo "==> assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$ROOT/target/$BIN_DIR/notespp" "$APP/Contents/MacOS/notespp"

# --- Cursor / infobar resources (Scintilla loads these as .tiff) ---
for name in info_bar_bg mac_cursor_busy mac_cursor_flipped; do
  src="$REPO_ROOT/scintilla/cocoa/res/$name.png"
  if [[ -f "$src" ]]; then
    sips -s format tiff "$src" --out "$APP/Contents/Resources/$name.tiff" >/dev/null
  fi
done

# --- App icon ---
ICONSET="$ROOT/target/icon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
python3 "$ROOT/scripts/gen_icon.py" "$ICONSET/icon_1024.png" 1024
for s in 16 32 128 256 512; do
  d=$((s * 2))
  sips -z $s  $s  "$ICONSET/icon_1024.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $d  $d  "$ICONSET/icon_1024.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
rm -f "$ICONSET/icon_1024.png"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/$APP_NAME.icns"
rm -rf "$ICONSET"

# --- Info.plist ---
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleExecutable</key><string>notespp</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>$APP_NAME</string>
    <key>CFBundleIconName</key><string>$APP_NAME</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
    <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
    <key>NSHumanReadableCopyright</key><string>GPL-3.0-or-later</string>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key><string>Text Document</string>
            <key>CFBundleTypeRole</key><string>Editor</string>
            <key>LSItemContentTypes</key>
            <array>
                <string>public.plain-text</string>
                <string>public.source-code</string>
                <string>public.text</string>
            </array>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>txt</string><string>rs</string><string>cpp</string><string>c</string>
                <string>h</string><string>py</string><string>js</string><string>json</string>
                <string>xml</string><string>html</string><string>sql</string><string>sh</string>
                <string>md</string><string>yaml</string><string>toml</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST

plutil -lint "$APP/Contents/Info.plist"

echo "==> ad-hoc codesign"
codesign --force --deep --sign - "$APP"

echo "==> done: $APP"
ls -lh "$APP/Contents/MacOS/notespp"
