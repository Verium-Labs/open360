#!/bin/bash
# Called by CI from the repository root, before building or testing Rust.
set -euo pipefail
mkdir -p build
cd build
if [[ ${1:-} == local || ${RUNNER_OS:-} == macOS ]]; then
  curl -fsSL --retry 3 https://github.com/sparkle-project/Sparkle/releases/download/2.11.0/Sparkle-2.11.0.tar.xz -o sparkle.tar.xz
  echo '34940e60a4f8a0b1c3bcbb8a6ecc15a0708b55d0b667e9a3bfc732df354bb89e  sparkle.tar.xz' | shasum -a 256 -c -
  tar xf sparkle.tar.xz
  if [[ ${1:-} == local ]]; then exit 0; fi
  echo "OPEN360_SDK=$PWD" >> "$GITHUB_ENV"
  echo "DYLD_FRAMEWORK_PATH=$PWD" >> "$GITHUB_ENV"
else
  curl -fsSL --retry 3 https://github.com/vslavik/winsparkle/releases/download/v0.9.4/WinSparkle-0.9.4.zip -o sparkle.zip
  echo '6037df37fc263bd1650a1c4949681a9d40ffe991d01f35892a406cb5d103c976  sparkle.zip' | sha256sum -c -
  unzip -q sparkle.zip
  sdk=$(cygpath -m "$PWD/WinSparkle-0.9.4")
  echo "OPEN360_SDK=$sdk" >> "$GITHUB_ENV"
  echo "$sdk/x64/Release" >> "$GITHUB_PATH"
fi

# Production public keys are reviewed alongside the code. Never use a test key on tags.
cd ..
for platform in macos windows; do
  if [[ -f packaging/$platform.pub ]]; then
    key=$(cat "packaging/$platform.pub")
    [[ $key =~ ^[A-Za-z0-9+/]{43}=$ ]] || exit 1
  elif [[ $GITHUB_REF_TYPE == tag ]]; then
    echo "Missing packaging/$platform.pub. See packaging/UPDATES.md." >&2
    exit 1
  else
    key=$(node -p "Buffer.from(require('crypto').generateKeyPairSync('ed25519').publicKey.export({format:'jwk'}).x, 'base64url').toString('base64')")
  fi
  echo "OPEN360_$(echo "$platform" | tr a-z A-Z)_KEY=$key" >> "$GITHUB_ENV"
done
