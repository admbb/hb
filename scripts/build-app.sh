#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/build-rust-ios.sh
xcodegen generate
xcodebuild \
  -project SampiMath.xcodeproj \
  -scheme SampiMath \
  -configuration Debug \
  -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath build/DerivedData \
  CODE_SIGNING_ALLOWED=NO \
  build
