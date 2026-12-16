#!/bin/bash
# Test, compile and assemble a signed Boardwalk.app (no Xcode needed).
set -euo pipefail
cd "$(dirname "$0")"
APP="build/Boardwalk.app"
cargo test --quiet
cargo build --release
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp target/release/boardwalk "$APP/Contents/MacOS/Boardwalk"
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Boardwalk</string>
  <key>CFBundleIdentifier</key><string>com.mitchell.boardwalk</string>
  <key>CFBundleExecutable</key><string>Boardwalk</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP"
echo "built $APP ($(du -sh "$APP" | cut -f1 | tr -d ' '))"
