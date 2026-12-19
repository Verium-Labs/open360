#!/bin/sh
# Build the two Git-based frameworks separately from the crates.io workspace.
set -eu
cd "$(dirname "$0")"
mkdir -p target/release
build_framework() {
    name=$1
    url=$2
    rev=$3
    src="target/$name-src"
    if [ ! -e "$src" ]; then
        git init -q "$src"
        git -C "$src" fetch --depth 1 "$url" "$rev"
        git -C "$src" checkout --detach "$rev"
    fi
    if [ "$(git -C "$src" rev-parse HEAD)" != "$rev" ]; then
        echo "Expected $src at $rev. Leaving the existing checkout untouched." >&2
        exit 1
    fi
    cargo +1.100.1 build --release --locked --manifest-path "$name/Cargo.toml" --target-dir "target/$name-build"
    cp "target/$name-build/release/open360-$name" target/release/
}
build_framework nsh https://github.com/longbridge/nsh.git d0c7afdcab38d14585ad862e4915380949253d1c
build_framework rune https://github.com/anomalyco/rune.git 2d290c880c392249b4452c8865fdda2c8ea63514
cp target/release/open360-rune target/release/open360-runecpu
sh package.sh NSH Rune RuneCPU
