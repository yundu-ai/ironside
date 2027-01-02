#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ANDROID_DIR="$ROOT_DIR/platform-shells/android"
JNILIBS_DIR="$ANDROID_DIR/jniLibs"

MODE="all"
PROFILE="release"
CARGO_PROFILE_FLAG="--release"
GRADLE_TASK="assembleRelease"
SKIP_GRADLE=0
BUILD_AAR=0
FLAGSHIP=0

usage() {
  cat <<'EOF'
Usage: bash platform-shells/scripts/build-android.sh [--device | --sim | --all] [--debug | --release] [--flagship] [--skip-gradle] [--aar]

Builds Ironside native Android shared libraries (libironside_ui.so; zero winit, zero Web DOM;
ADR-0043 minimal slice) into platform-shells/android/jniLibs/<abi>/ and invokes Gradle to assemble
the Android shell APK (and optional AAR when configured).

Options:
  --device       Build only arm64-v8a (aarch64-linux-android: physical phones & ARM64 emulators)
  --sim          Build only x86_64 (x86_64-linux-android: x86_64 Android Emulator)
  --all          Build both arm64-v8a and x86_64 (default)
  --debug        Build with Cargo debug profile and Gradle assembleDebug
  --release      Build with Cargo release profile and Gradle assembleRelease (default)
  --flagship     Include bundled Daypulse showcase demo (bitmap,mobile-bridge,flagship)
  --skip-gradle  Build Rust .so libraries into jniLibs/ only, skipping Gradle APK assembly
  --aar          Also request Gradle bundleAar / library AAR task when supported by the module
  -h, --help     Show this help message
EOF
}

for arg in "$@"; do
  case "$arg" in
    --device) MODE="device" ;;
    --sim) MODE="sim" ;;
    --all) MODE="all" ;;
    --flagship) FLAGSHIP=1 ;;
    --debug)
      PROFILE="debug"
      CARGO_PROFILE_FLAG=""
      GRADLE_TASK="assembleDebug"
      ;;
    --release)
      PROFILE="release"
      CARGO_PROFILE_FLAG="--release"
      GRADLE_TASK="assembleRelease"
      ;;
    --skip-gradle) SKIP_GRADLE=1 ;;
    --aar) BUILD_AAR=1 ;;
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

detect_android_ndk() {
  if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME}" ]]; then
    printf '%s\n' "$ANDROID_NDK_HOME"
    return 0
  fi
  local sdk_root="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
  if [[ -z "$sdk_root" && -d "$HOME/Library/Android/sdk" ]]; then
    sdk_root="$HOME/Library/Android/sdk"
  elif [[ -z "$sdk_root" && -d "$HOME/Android/Sdk" ]]; then
    sdk_root="$HOME/Android/Sdk"
  fi
  if [[ -n "$sdk_root" && -d "$sdk_root/ndk" ]]; then
    local latest
    latest="$(find "$sdk_root/ndk" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -n 1 || true)"
    if [[ -n "$latest" ]]; then
      printf '%s\n' "$latest"
      return 0
    fi
  fi
  return 1
}

echo "==> Checking local Android NDK & Rust Android toolchain..."
if NDK_DIR="$(detect_android_ndk)"; then
  export ANDROID_NDK_HOME="$NDK_DIR"
  echo "==> Using ANDROID_NDK_HOME=$ANDROID_NDK_HOME"
else
  echo "[ERROR] Android NDK not found. Install Android NDK (r26+) via Android Studio SDK Manager" >&2
  echo "        or sdkmanager, then export ANDROID_NDK_HOME=/path/to/ndk/<version>." >&2
  exit 1
fi

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "[ERROR] cargo-ndk is required to link Android shared libraries." >&2
  echo "        Install with: cargo install cargo-ndk --locked" >&2
  exit 1
fi

if ! command -v rustup >/dev/null 2>&1; then
  echo "[ERROR] rustup is required to manage Android Rust cross-compilation targets." >&2
  exit 1
fi

ABIS=()
RUST_TARGETS=()
case "$MODE" in
  device)
    ABIS=("arm64-v8a")
    RUST_TARGETS=("aarch64-linux-android")
    ;;
  sim)
    ABIS=("x86_64")
    RUST_TARGETS=("x86_64-linux-android")
    ;;
  all)
    ABIS=("arm64-v8a" "x86_64")
    RUST_TARGETS=("aarch64-linux-android" "x86_64-linux-android")
    ;;
esac

GRADLE_ABI_PROP="${ABIS[*]}"
GRADLE_ABI_PROP="${GRADLE_ABI_PROP// /,}"

INSTALLED_TARGETS="$(rustup target list --installed)"
for t in "${RUST_TARGETS[@]}"; do
  if ! grep -qx "$t" <<< "$INSTALLED_TARGETS"; then
    echo "==> Installing missing Rust target: $t"
    rustup target add "$t"
  fi
done

cd "$ROOT_DIR"

echo "==> Auditing zero-winit, zero-Web-DOM, and six-platform slice purity for ironside-ui..."
FORBIDDEN_RE='\b(winit|objc2|objc2-app-kit|crossterm|arboard|rfd|muda|tray-icon|x11rb|wayland-client|windows-sys|web-sys|wasm-bindgen|wasm-bindgen-futures|js-sys|wry|webkit2gtk|webview2-com|tauri-runtime-wry|ironside-render-embedded|ironside-render-software|ironside-render-terminal|ironside-plugins|ironside-protocol|ironside-devtools|ironside-debug)\b'
if [[ "$FLAGSHIP" -eq 1 ]]; then
  # `IronsideActivity` falls back to `ironside_app_create_todo_kernel()` for the demo
  # entry; without `todo-app` that mounts `VoidComponent` (an empty, black demo shell).
  ANDROID_FEATURES="${IRONSIDE_ANDROID_FEATURES:-bitmap,mobile-bridge,flagship,todo-app}"
else
  ANDROID_FEATURES="${IRONSIDE_ANDROID_FEATURES:-bitmap,mobile-bridge}"
fi
for t in "${RUST_TARGETS[@]}"; do
  TREE_OUTPUT="$(cargo tree -p ironside-ui --target "$t" --no-default-features --features "$ANDROID_FEATURES" --edges normal --locked)"
  if grep -Eiq "$FORBIDDEN_RE" <<< "$TREE_OUTPUT"; then
    echo "[ERROR] Forbidden desktop/Apple/Web DOM/cross-platform dependency detected in Android target $t ($ANDROID_FEATURES)!" >&2
    grep -Ei "$FORBIDDEN_RE" <<< "$TREE_OUTPUT" >&2
    exit 1
  fi
done

mkdir -p "$JNILIBS_DIR"
for abi in "${ABIS[@]}"; do
  echo "==> Building ironside-ui ($PROFILE) for Android ABI $abi (no-default-features + $ANDROID_FEATURES, zero winit)..."
  if [[ -n "$CARGO_PROFILE_FLAG" ]]; then
    cargo ndk -t "$abi" -o "$JNILIBS_DIR" \
      build -p ironside-ui "$CARGO_PROFILE_FLAG" \
      --no-default-features --features "$ANDROID_FEATURES" --locked
  else
    cargo ndk -t "$abi" -o "$JNILIBS_DIR" \
      build -p ironside-ui \
      --no-default-features --features "$ANDROID_FEATURES" --locked
  fi
  SO_PATH="$JNILIBS_DIR/$abi/libironside_ui.so"
  if [[ ! -f "$SO_PATH" ]]; then
    echo "[ERROR] Expected shared library not found: $SO_PATH" >&2
    exit 1
  fi
done

echo "==> Native Android shared libraries staged under: $JNILIBS_DIR"

if [[ "$SKIP_GRADLE" -eq 1 ]]; then
  echo "==> Skipping Gradle assembly (--skip-gradle)."
  exit 0
fi

GRADLE_BIN=""
if [[ -x "$ANDROID_DIR/gradlew" ]]; then
  GRADLE_BIN="$ANDROID_DIR/gradlew"
elif command -v gradle >/dev/null 2>&1; then
  GRADLE_BIN="$(command -v gradle)"
fi

if [[ -z "$GRADLE_BIN" ]]; then
  echo "[ERROR] Gradle wrapper (platform-shells/android/gradlew) or system 'gradle' not found." >&2
  echo "        Install Gradle / Android SDK (compileSdk 35, CMake 3.22.1) or re-run with --skip-gradle." >&2
  exit 1
fi

GRADLE_TASKS=(":app:$GRADLE_TASK")
if [[ "$BUILD_AAR" -eq 1 ]]; then
  GRADLE_TASKS+=(":ironside-shell:assembleRelease")
fi

echo "==> Running Gradle ($GRADLE_BIN ${GRADLE_TASKS[*]}) in $ANDROID_DIR ..."
(cd "$ANDROID_DIR" && "$GRADLE_BIN" "-Pironside.android.abis=$GRADLE_ABI_PROP" "${GRADLE_TASKS[@]}")

echo "==> Android build complete! Check $ANDROID_DIR/build/outputs/ for APK/AAR artifacts."
