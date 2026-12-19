#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ "$#" -eq 0 ]; then set -- Iced WGPU Slint egui AppKit; fi
for name in "$@"; do
    id=$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')
    app="target/Open 360 $name.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "target/release/open360-$id" "$app/Contents/MacOS/"
    cp ../assets/Open360.icns "$app/Contents/Resources/"
    cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>open360-$id</string>
<key>CFBundleName</key><string>Open 360 $name</string>
<key>CFBundleIdentifier</key><string>local.open360.prototype.$id</string>
<key>CFBundleIconFile</key><string>Open360.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
done
