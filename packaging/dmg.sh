#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

sh packaging/mac.sh
image="dist/Open360 Link.dmg"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
# FinderLayout stores icon positions and references /.background.tiff on this volume.
cp packaging/FinderLayout "$stage/.DS_Store"
cp packaging/background.tiff "$stage/.background.tiff"
ditto "dist/Open360 Link.app" "$stage/Open360 Link.app"
ln -s /Applications "$stage/Applications"
hdiutil create -ov -fs HFS+ -format UDZO -volname "Open360 Link" -srcfolder "$stage" "$image"
hdiutil verify "$image"

# Verify the packaged copy too. Finder metadata can invalidate a strict signature check.
mount_dir=$(mktemp -d)
hdiutil attach -readonly -nobrowse -mountpoint "$mount_dir" "$image"
trap 'rm -rf "$stage"; hdiutil detach "$mount_dir" && rmdir "$mount_dir"' EXIT
cmp packaging/FinderLayout "$mount_dir/.DS_Store"
cmp packaging/background.tiff "$mount_dir/.background.tiff"
codesign --verify --strict "$mount_dir/Open360 Link.app"
test "$(readlink "$mount_dir/Applications")" = /Applications
