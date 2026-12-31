#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.1.0}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

OUT_DIR="${IOS_OUT_DIR:-releases/ios}"
mkdir -p "$OUT_DIR"

if ! command -v xcodegen >/dev/null 2>&1; then
  if command -v brew >/dev/null 2>&1; then
    brew install xcodegen
  else
    echo "ERROR: xcodegen not found (install via Homebrew: brew install xcodegen)" >&2
    exit 1
  fi
fi

# Ensure XCFramework exists before generating the Xcode project.
if [[ ! -d "mobile/ios/GridMatFFI.xcframework" ]]; then
  if [[ -d "GridMatFFI.xcframework" ]]; then
    cp -R "GridMatFFI.xcframework" "mobile/ios/GridMatFFI.xcframework"
  else
    cargo build --release --locked -p cuttingmat-ffi --target aarch64-apple-ios
    cargo build --release --locked -p cuttingmat-ffi --target aarch64-apple-ios-sim
    XCF_HEADERS="$OUT_DIR/xcf-headers"
    rm -rf "$XCF_HEADERS"
    mkdir -p "$XCF_HEADERS"
    cp mobile/ios/GridMat/Generated/cuttingmat_ffiFFI.h "$XCF_HEADERS/"
    cp mobile/ios/GridMat/Generated/cuttingmat_ffiFFI.modulemap "$XCF_HEADERS/module.modulemap"
    xcodebuild -create-xcframework \
      -library target/aarch64-apple-ios/release/libcuttingmat_ffi.a \
      -headers "$XCF_HEADERS" \
      -library target/aarch64-apple-ios-sim/release/libcuttingmat_ffi.a \
      -headers "$XCF_HEADERS" \
      -output mobile/ios/GridMatFFI.xcframework
    rm -rf "$XCF_HEADERS"
  fi
fi

(cd mobile/ios && xcodegen generate)

if [[ -n "${APPLE_TEAM_ID:-}" ]]; then
  ARCHIVE_PATH="$OUT_DIR/GridMat-${VERSION}.xcarchive"
  xcodebuild archive \
    -project mobile/ios/GridMat.xcodeproj \
    -scheme GridMat \
    -configuration Release \
    -destination "generic/platform=iOS" \
    -archivePath "$ARCHIVE_PATH" \
    DEVELOPMENT_TEAM="$APPLE_TEAM_ID" \
    CODE_SIGN_STYLE=Automatic
  xcodebuild -exportArchive \
    -archivePath "$ARCHIVE_PATH" \
    -exportOptionsPlist mobile/ios/ExportOptions-AppStore.plist \
    -exportPath "$OUT_DIR/signed"
  if [[ -f "$OUT_DIR/signed/GridMat.ipa" ]]; then
    cp "$OUT_DIR/signed/GridMat.ipa" "$OUT_DIR/GridMat-${VERSION}-ios-appstore.ipa"
  fi
else
  DERIVED="$OUT_DIR/derived-ios"
  rm -rf "$DERIVED"
  xcodebuild build \
    -project mobile/ios/GridMat.xcodeproj \
    -scheme GridMat \
    -configuration Release \
    -destination "generic/platform=iOS" \
    -derivedDataPath "$DERIVED" \
    ARCHS=arm64 \
    ONLY_ACTIVE_ARCH=NO \
    CODE_SIGNING_ALLOWED=NO \
    CODE_SIGNING_REQUIRED=NO \
    CODE_SIGN_IDENTITY=""
  APP_PATH="$DERIVED/Build/Products/Release-iphoneos/GridMat.app"
  if [[ ! -d "$APP_PATH" ]]; then
    echo "ERROR: built GridMat.app not found at $APP_PATH" >&2
    exit 1
  fi
  PAYLOAD_STAGE="$OUT_DIR/ipa-stage"
  rm -rf "$PAYLOAD_STAGE"
  mkdir -p "$PAYLOAD_STAGE/Payload"
  cp -R "$APP_PATH" "$PAYLOAD_STAGE/Payload/GridMat.app"
  IPA_OUT="$ROOT_DIR/$OUT_DIR/GridMat-${VERSION}-ios-unsigned.ipa"
  rm -f "$IPA_OUT"
  (cd "$PAYLOAD_STAGE" && zip -qry "$IPA_OUT" Payload)
  rm -rf "$PAYLOAD_STAGE" "$DERIVED"
  echo "BUILT: $IPA_OUT"
fi
