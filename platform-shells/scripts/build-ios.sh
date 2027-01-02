#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
IOS_DIR="$ROOT_DIR/platform-shells/ios"
BUILD_DIR="$IOS_DIR/build"
HEADERS_DIR="$BUILD_DIR/headers"
XCFRAMEWORK_PATH="$BUILD_DIR/IronsideCore.xcframework"

MODE="all"
PROFILE="release"
CARGO_PROFILE_FLAG="--release"
TARGET_PROFILE_DIR="release"
PREVIEW_CLIENT=0
PREVIEW_CLIENT_EXPLICIT=0
FLAGSHIP=0

usage() {
  cat <<'EOF'
Usage: bash platform-shells/scripts/build-ios.sh [--device | --sim | --all] [--debug | --release] [--flagship] [--preview-client | --no-preview-client]

Builds Ironside native iOS static library (zero winit, zero Web DOM; ADR-0043 minimal slice)
and packages platform-shells/ios/build/IronsideCore.xcframework for Xcode deployment.

Options:
  --device             Build only aarch64-apple-ios (physical iPhone / iPad)
  --sim                Build only aarch64-apple-ios-sim (Apple Silicon Simulator)
  --all                Build both device and simulator targets (default)
  --debug              Build with Cargo debug profile (enables preview-client by default to match Xcode Debug)
  --release            Build with Cargo release profile (default, zero preview-client residue verified via nm)
  --flagship           Include bundled Daypulse showcase demo (bitmap,mobile-bridge,flagship)
  --preview-client     Force-enable Live Preview client FFI (bitmap,preview-client)
  --no-preview-client  Keep preview-client disabled even under --debug
EOF
}

for arg in "$@"; do
  case "$arg" in
    --device) MODE="device" ;;
    --sim) MODE="sim" ;;
    --all) MODE="all" ;;
    --flagship) FLAGSHIP=1 ;;
    --preview-client) PREVIEW_CLIENT=1; PREVIEW_CLIENT_EXPLICIT=1 ;;
    --no-preview-client) PREVIEW_CLIENT=0; PREVIEW_CLIENT_EXPLICIT=1 ;;
    --debug)
      PROFILE="debug"
      CARGO_PROFILE_FLAG=""
      TARGET_PROFILE_DIR="debug"
      if [[ "$PREVIEW_CLIENT_EXPLICIT" -eq 0 ]]; then
        PREVIEW_CLIENT=1
      fi
      ;;
    --release)
      PROFILE="release"
      CARGO_PROFILE_FLAG="--release"
      TARGET_PROFILE_DIR="release"
      if [[ "$PREVIEW_CLIENT_EXPLICIT" -eq 0 ]]; then
        PREVIEW_CLIENT=0
      fi
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

echo "==> Checking local Xcode & Rust iOS toolchain..."
if ! xcodebuild -version >/dev/null 2>&1; then
  if [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
    export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
    echo "==> Using DEVELOPER_DIR=$DEVELOPER_DIR"
  fi
fi
if ! xcodebuild -version >/dev/null 2>&1; then
  echo "[ERROR] Full Xcode is required to create XCFramework and sign iOS device builds." >&2
  echo "        Install Xcode from App Store, then run:" >&2
  echo "        sudo xcode-select -s /Applications/Xcode.app/Contents/Developer" >&2
  exit 1
fi

TARGETS=()
case "$MODE" in
  device) TARGETS=("aarch64-apple-ios") ;;
  sim) TARGETS=("aarch64-apple-ios-sim") ;;
  all) TARGETS=("aarch64-apple-ios" "aarch64-apple-ios-sim") ;;
esac

INSTALLED_TARGETS="$(rustup target list --installed)"
for t in "${TARGETS[@]}"; do
  if ! grep -qx "$t" <<< "$INSTALLED_TARGETS"; then
    echo "==> Installing missing Rust target: $t"
    rustup target add "$t"
  fi
done

cd "$ROOT_DIR"

echo "==> Auditing zero-winit, zero-Web-DOM, and six-platform slice purity for ironside-ui..."
FORBIDDEN_RE='\b(winit|crossterm|arboard|rfd|muda|tray-icon|x11rb|wayland-client|windows-sys|web-sys|wasm-bindgen|wasm-bindgen-futures|js-sys|wry|webkit2gtk|webview2-com|tauri-runtime-wry|ironside-render-embedded|ironside-render-software|ironside-render-terminal|ironside-plugins|ironside-protocol|ironside-devtools|ironside-debug)\b'
if [[ "$PREVIEW_CLIENT" -eq 1 && "$FLAGSHIP" -eq 1 ]]; then
  IOS_FEATURES="${IRONSIDE_IOS_FEATURES:-bitmap,preview-client,flagship}"
elif [[ "$PREVIEW_CLIENT" -eq 1 ]]; then
  IOS_FEATURES="${IRONSIDE_IOS_FEATURES:-bitmap,preview-client}"
elif [[ "$FLAGSHIP" -eq 1 ]]; then
  IOS_FEATURES="${IRONSIDE_IOS_FEATURES:-bitmap,mobile-bridge,flagship}"
else
  IOS_FEATURES="${IRONSIDE_IOS_FEATURES:-bitmap,mobile-bridge}"
fi
for t in "${TARGETS[@]}"; do
  TREE_OUTPUT="$(cargo tree -p ironside-ui --target "$t" --no-default-features --features "$IOS_FEATURES" --edges normal --locked)"
  if grep -Eiq "$FORBIDDEN_RE" <<< "$TREE_OUTPUT"; then
    echo "[ERROR] Forbidden desktop/Web DOM/cross-platform dependency detected in iOS target $t ($IOS_FEATURES)!" >&2
    grep -Ei "$FORBIDDEN_RE" <<< "$TREE_OUTPUT" >&2
    exit 1
  fi
done

for t in "${TARGETS[@]}"; do
  echo "==> Building ironside-ui ($PROFILE) for $t (no-default-features + $IOS_FEATURES, zero winit)..."
  if [[ -n "$CARGO_PROFILE_FLAG" ]]; then
    cargo build -p ironside-ui "$CARGO_PROFILE_FLAG" --target "$t" --no-default-features --features "$IOS_FEATURES" --locked
  else
    cargo build -p ironside-ui --target "$t" --no-default-features --features "$IOS_FEATURES" --locked
  fi
done

echo "==> Staging C-FFI header and modulemap..."
rm -rf "$BUILD_DIR"
mkdir -p "$HEADERS_DIR"
cp "$IOS_DIR/IronsideBridge.h" "$HEADERS_DIR/IronsideBridge.h"
if [[ "$PREVIEW_CLIENT" -eq 1 ]]; then
  cp "$IOS_DIR/IronsidePreviewBridge.h" "$HEADERS_DIR/IronsidePreviewBridge.h"
  cat > "$HEADERS_DIR/module.modulemap" <<'EOF'
module CIronsideBridge {
    header "IronsideBridge.h"
    header "IronsidePreviewBridge.h"
    export *
}
EOF
else
  cat > "$HEADERS_DIR/module.modulemap" <<'EOF'
module CIronsideBridge {
    header "IronsideBridge.h"
    export *
}
EOF
fi

XCFW_ARGS=()
for t in "${TARGETS[@]}"; do
  LIB_PATH="$ROOT_DIR/target/$t/$TARGET_PROFILE_DIR/libironside_ui.a"
  if [[ ! -f "$LIB_PATH" ]]; then
    echo "[ERROR] Expected static library not found: $LIB_PATH" >&2
    exit 1
  fi
  if [[ "$PREVIEW_CLIENT" -eq 0 ]] && nm -gU "$LIB_PATH" | grep -q "ironside_preview_"; then
    echo "[ERROR] Release iOS static library leaked ironside_preview_* symbols: $LIB_PATH" >&2
    exit 1
  fi
  XCFW_ARGS+=(-library "$LIB_PATH" -headers "$HEADERS_DIR")
done

echo "==> Creating $XCFRAMEWORK_PATH ..."
xcodebuild -create-xcframework "${XCFW_ARGS[@]}" -output "$XCFRAMEWORK_PATH"

if command -v xcodegen >/dev/null 2>&1; then
  echo "==> Generating Xcode project via xcodegen..."
  (cd "$IOS_DIR" && xcodegen generate)
  echo "==> Ready! Open platform-shells/ios/IronsideDemoApp.xcodeproj in Xcode, pick your Team & iPhone 17 Pro, and click Run."
else
  echo "==> XCFramework ready at: $XCFRAMEWORK_PATH"
  echo "    Tip: install xcodegen (brew install xcodegen) and run 'cd platform-shells/ios && xcodegen generate'"
  echo "    to auto-generate IronsideDemoApp.xcodeproj."
fi
