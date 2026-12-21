#!/bin/sh
# Build PhactoryNotify.app with swiftc and a hand-written Info.plist (about 5 s).
#   build.sh <out-dir> [bundle-id] [sign]     sign: "-" for ad hoc (default), or "dev" for the keychain's Apple Development identity
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:?out dir}; id=${2:-dev.phactory.notify-spike}; sign=${3:--}
app="$out/PhactoryNotify.app"
rm -rf "$app"; mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleName</key><string>phactory</string>
  <key>CFBundleDisplayName</key><string>phactory</string>
  <key>CFBundleExecutable</key><string>PhactoryNotify</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
EOF
xcrun swiftc -O -swift-version 5 -o "$app/Contents/MacOS/PhactoryNotify" "$here/main.swift"
if [ "$sign" = dev ]; then
  sign=$(security find-identity -v -p codesigning | sed -n 's/.*\([0-9A-F]\{40\}\) "Apple Development.*/\1/p' | head -1)
fi
codesign --force --timestamp=none -s "$sign" "$app"
codesign -dv "$app" 2>&1 | grep -E '^(Identifier|Signature|TeamIdentifier)'
