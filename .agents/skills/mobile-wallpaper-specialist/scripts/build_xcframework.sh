#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
cd "$ROOT_DIR"

echo "Building cuttingmat-ffi host library and regenerating Kotlin/Swift UniFFI bindings..."
cargo build --release -p cuttingmat-ffi --features cli

LIB_EXT="so"
if [[ "$(uname -s)" == "Darwin" ]]; then
  LIB_EXT="dylib"
fi

cargo run --release -p cuttingmat-ffi --features cli --bin uniffi-bindgen -- generate \
  --library "target/release/libcuttingmat_ffi.${LIB_EXT}" \
  --language kotlin \
  --out-dir mobile/android/app/src/main/java

cargo run --release -p cuttingmat-ffi --features cli --bin uniffi-bindgen -- generate \
  --library "target/release/libcuttingmat_ffi.${LIB_EXT}" \
  --language swift \
  --out-dir mobile/ios/GridMat/Generated

if [[ "$(uname -s)" == "Darwin" ]] && command -v xcodebuild >/dev/null 2>&1; then
  echo "Building Apple XCFramework..."
  rustup target add aarch64-apple-ios aarch64-apple-ios-sim
  cargo build --release -p cuttingmat-ffi --target aarch64-apple-ios
  cargo build --release -p cuttingmat-ffi --target aarch64-apple-ios-sim
  rm -rf mobile/ios/GridMatFFI.xcframework
  xcodebuild -create-xcframework \
    -library target/aarch64-apple-ios/release/libcuttingmat_ffi.a \
    -headers mobile/ios/GridMat/Generated \
    -library target/aarch64-apple-ios-sim/release/libcuttingmat_ffi.a \
    -headers mobile/ios/GridMat/Generated \
    -output mobile/ios/GridMatFFI.xcframework
else
  echo "Skipping xcodebuild XCFramework step (requires macOS)."
fi
