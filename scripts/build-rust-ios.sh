#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

MANIFEST="rust-core/Cargo.toml"
LIBS_DIR="ios-app/Libs"
HEADERS_DIR="rust-core/crates/sm-ffi/include"
TARGET_DIR="rust-core/target"

echo "Building SampiMath Rust core (aarch64-apple-ios & aarch64-apple-ios-sim)..."
cargo build --manifest-path "$MANIFEST" --release --target aarch64-apple-ios
cargo build --manifest-path "$MANIFEST" --release --target aarch64-apple-ios-sim

mkdir -p "$LIBS_DIR"
rm -rf "$LIBS_DIR/SampiMathCore.xcframework"
xcodebuild -create-xcframework \
  -library "$TARGET_DIR/aarch64-apple-ios/release/libsampimath_core.a" \
  -headers "$HEADERS_DIR" \
  -library "$TARGET_DIR/aarch64-apple-ios-sim/release/libsampimath_core.a" \
  -headers "$HEADERS_DIR" \
  -output "$LIBS_DIR/SampiMathCore.xcframework"

echo "Built $LIBS_DIR/SampiMathCore.xcframework"
