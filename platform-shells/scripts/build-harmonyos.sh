#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OHOS_DIR="$ROOT_DIR/platform-shells/harmonyos"
LIBS_DIR="$OHOS_DIR/libs"

TARGET_MODE="all"
PROFILE="release"
CARGO_PROFILE_FLAG="--release"
SKIP_HVIGOR=0
FLAGSHIP=0
INSTALL_DEVICE=0
RUN_DEVICE=0
TARGET_ARCH="arm64-v8a"
RUST_TARGET="aarch64-unknown-linux-ohos"

usage() {
  cat <<'EOF'
Usage: bash platform-shells/scripts/build-harmonyos.sh [--hap | --har | --all] [--debug | --release] [--sim | --device] [--flagship] [--skip-hvigor] [--install] [--run]

Builds Ironside native HarmonyOS shared libraries (libironside_ui.so; zero winit, zero Web DOM/ArkWeb;
ADR-0043 minimal slice) into platform-shells/harmonyos/libs/<arch>/, assembles the reusable
`@ironside/shell` HAR into platform-shells/harmonyos/vendor/ironside.har, installs ohpm dependencies,
and invokes hvigorw to assemble the HarmonyOS HAR/HAP. Auto-detects DevEco Studio SDK/NDK/hvigorw/ohpm/hdc on macOS.

Options:
  --hap          Build entry HAP (assembles prerequisite shell HAR first)
  --har          Build reusable ironside HAR only
  --all          Build both HAR and entry HAP (default)
  --device       Target aarch64-unknown-linux-ohos (arm64-v8a, default)
  --sim          Target x86_64-unknown-linux-ohos (x86_64 simulator)
  --debug        Build with Cargo debug profile
  --release      Build with Cargo release profile (default)
  --flagship     Include bundled Daypulse showcase demo (bitmap,mobile-bridge,flagship)
  --skip-hvigor  Build Rust .so library only, skipping hvigorw HAP/HAR assembly
  --install      Install assembled HAP to a USB-connected HarmonyOS device via hdc
  --run          Install and launch EntryAbility on a USB-connected HarmonyOS device via hdc
  -h, --help     Show this help message
EOF
}

for arg in "$@"; do
  case "$arg" in
    --hap) TARGET_MODE="hap" ;;
    --har) TARGET_MODE="har" ;;
    --all) TARGET_MODE="all" ;;
    --flagship) FLAGSHIP=1 ;;
    --device)
      TARGET_ARCH="arm64-v8a"
      RUST_TARGET="aarch64-unknown-linux-ohos"
      ;;
    --sim)
      TARGET_ARCH="x86_64"
      RUST_TARGET="x86_64-unknown-linux-ohos"
      ;;
    --debug)
      PROFILE="debug"
      CARGO_PROFILE_FLAG=""
      ;;
    --release)
      PROFILE="release"
      CARGO_PROFILE_FLAG="--release"
      ;;
    --skip-hvigor) SKIP_HVIGOR=1 ;;
    --install) INSTALL_DEVICE=1 ;;
    --run)
      INSTALL_DEVICE=1
      RUN_DEVICE=1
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

cd "$ROOT_DIR"

echo "==> Auditing zero-winit, zero-Web-DOM, and six-platform slice purity for ironside-ui..."
FORBIDDEN_RE='\b(winit|objc2|objc2-app-kit|crossterm|arboard|rfd|muda|tray-icon|wayland-client|windows-sys|web-sys|wasm-bindgen|wasm-bindgen-futures|js-sys|wry|webkit2gtk|webview2-com|tauri-runtime-wry|ironside-render-embedded|ironside-render-software|ironside-render-terminal|ironside-plugins|ironside-protocol|ironside-devtools|ironside-debug)\b'
if [[ "$FLAGSHIP" -eq 1 ]]; then
  OHOS_FEATURES="${IRONSIDE_OHOS_FEATURES:-bitmap,mobile-bridge,flagship}"
else
  OHOS_FEATURES="${IRONSIDE_OHOS_FEATURES:-bitmap,mobile-bridge}"
fi
TREE_OUTPUT="$(cargo tree -p ironside-ui --target "$RUST_TARGET" --no-default-features --features "$OHOS_FEATURES" --edges normal --locked)"
if grep -Eiq "$FORBIDDEN_RE" <<< "$TREE_OUTPUT"; then
  echo "[ERROR] Forbidden desktop/Apple/Web DOM/cross-platform dependency detected in HarmonyOS target $RUST_TARGET ($OHOS_FEATURES)!" >&2
  grep -Ei "$FORBIDDEN_RE" <<< "$TREE_OUTPUT" >&2
  exit 1
fi

echo "==> Checking local OpenHarmony / DevEco NDK toolchain..."
if [[ -z "${OHOS_NDK_HOME:-}" || ! -d "${OHOS_NDK_HOME}" ]]; then
  for candidate in \
    "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native" \
    "$HOME/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native" \
    "$HOME/Library/OpenHarmony/Sdk/"*/native \
    "$HOME/Library/Huawei/Sdk/openharmony/"*/native; do
    if [[ -d "$candidate/llvm/bin" ]]; then
      export OHOS_NDK_HOME="$candidate"
      echo "==> Auto-detected OHOS_NDK_HOME=$OHOS_NDK_HOME"
      break
    fi
  done
fi

if [[ -z "${OHOS_NDK_HOME:-}" || ! -d "${OHOS_NDK_HOME}" ]]; then
  echo "[ERROR] OHOS_NDK_HOME is not set or does not exist." >&2
  echo "        Install DevEco Studio / OpenHarmony SDK (API 12+), then export OHOS_NDK_HOME=/path/to/native." >&2
  exit 1
fi

if ! command -v rustup >/dev/null 2>&1; then
  echo "[ERROR] rustup is required for HarmonyOS cross-compilation." >&2
  exit 1
fi

if ! rustup target list --installed | grep -qx "$RUST_TARGET"; then
  echo "==> Installing missing Rust target: $RUST_TARGET"
  rustup target add "$RUST_TARGET"
fi

# Configure zero-boilerplate Cargo cross-linker wrapper using OHOS NDK clang + sysroot.
OHOS_CLANG="$OHOS_NDK_HOME/llvm/bin/clang"
OHOS_SYSROOT="$OHOS_NDK_HOME/sysroot"
if [[ -x "$OHOS_CLANG" && -d "$OHOS_SYSROOT" ]]; then
  WRAPPER_DIR="${TMPDIR:-/tmp}/ironside-ohos-linker"
  mkdir -p "$WRAPPER_DIR"
  if [[ "$RUST_TARGET" == "aarch64-unknown-linux-ohos" ]]; then
    LINKER_WRAPPER="$WRAPPER_DIR/aarch64-ohos-clang.sh"
    cat > "$LINKER_WRAPPER" <<EOF
#!/usr/bin/env bash
exec "$OHOS_CLANG" --target=aarch64-linux-ohos --sysroot="$OHOS_SYSROOT" "\$@"
EOF
    chmod +x "$LINKER_WRAPPER"
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_LINKER="$LINKER_WRAPPER"
    export CC_aarch64_unknown_linux_ohos="$LINKER_WRAPPER"
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS:-} -C link-arg=-Wl,-soname,libironside_ui.so"
  else
    LINKER_WRAPPER="$WRAPPER_DIR/x86_64-ohos-clang.sh"
    cat > "$LINKER_WRAPPER" <<EOF
#!/usr/bin/env bash
exec "$OHOS_CLANG" --target=x86_64-linux-ohos --sysroot="$OHOS_SYSROOT" "\$@"
EOF
    chmod +x "$LINKER_WRAPPER"
    export CARGO_TARGET_X86_64_UNKNOWN_LINUX_OHOS_LINKER="$LINKER_WRAPPER"
    export CC_x86_64_unknown_linux_ohos="$LINKER_WRAPPER"
  fi
fi

echo "==> Building ironside-ui ($PROFILE) for HarmonyOS ($RUST_TARGET, zero winit / zero Web DOM, features=$OHOS_FEATURES)..."
if [[ -n "$CARGO_PROFILE_FLAG" ]]; then
  cargo build -p ironside-ui "$CARGO_PROFILE_FLAG" --target "$RUST_TARGET" --no-default-features --features "$OHOS_FEATURES" --locked
else
  cargo build -p ironside-ui --target "$RUST_TARGET" --no-default-features --features "$OHOS_FEATURES" --locked
fi

mkdir -p "$LIBS_DIR/$TARGET_ARCH"
cp "$ROOT_DIR/target/$RUST_TARGET/$PROFILE/libironside_ui.so" "$LIBS_DIR/$TARGET_ARCH/libironside_ui.so"
echo "==> Staged native library: $LIBS_DIR/$TARGET_ARCH/libironside_ui.so"

if [[ "$SKIP_HVIGOR" -eq 1 ]]; then
  echo "==> Skipping hvigorw HAP/HAR assembly (--skip-hvigor)."
  exit 0
fi

HVIGOR_BIN=""
if [[ -x "$OHOS_DIR/hvigorw" ]]; then
  HVIGOR_BIN="$OHOS_DIR/hvigorw"
elif command -v hvigorw >/dev/null 2>&1; then
  HVIGOR_BIN="$(command -v hvigorw)"
elif [[ -x "/Applications/DevEco-Studio.app/Contents/tools/hvigor/bin/hvigorw" ]]; then
  HVIGOR_BIN="/Applications/DevEco-Studio.app/Contents/tools/hvigor/bin/hvigorw"
fi

OHPM_BIN=""
if command -v ohpm >/dev/null 2>&1; then
  OHPM_BIN="$(command -v ohpm)"
elif [[ -x "/Applications/DevEco-Studio.app/Contents/tools/ohpm/bin/ohpm" ]]; then
  OHPM_BIN="/Applications/DevEco-Studio.app/Contents/tools/ohpm/bin/ohpm"
fi

if [[ -z "$HVIGOR_BIN" || -z "$OHPM_BIN" ]]; then
  echo "[ERROR] hvigorw/ohpm not found. Install DevEco Studio command-line tools or pass --skip-hvigor." >&2
  exit 1
fi

NAPI_TYPES_DIR="$OHOS_DIR/ironside/src/main/cpp/types/libironside_napi"
NAPI_LINK="$OHOS_DIR/ironside/oh_modules/libironside_napi.so"
if [[ -d "$NAPI_TYPES_DIR" && ! -e "$NAPI_LINK" ]]; then
  mkdir -p "$OHOS_DIR/ironside/oh_modules"
  ln -s "../src/main/cpp/types/libironside_napi" "$NAPI_LINK"
fi

cd "$OHOS_DIR"
echo "==> Assembling reusable @ironside/shell HAR..."
"$HVIGOR_BIN" assembleHar --mode module -p module=ironside@default -p buildMode="$PROFILE"
HAR_OUTPUT="$OHOS_DIR/ironside/build/default/outputs/default/ironside.har"
HAR_STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/ironside-har.XXXXXX")"
tar -xzf "$HAR_OUTPUT" -C "$HAR_STAGE_DIR"
find "$HAR_STAGE_DIR/package" -exec touch -t 202001010000 {} +
mkdir -p "$OHOS_DIR/vendor"
( cd "$HAR_STAGE_DIR" && tar -cf - package | gzip -n -9 > "$OHOS_DIR/vendor/ironside.har" )
rm -rf "$HAR_STAGE_DIR"
echo "==> Staged deterministic ohpm HAR dependency: $OHOS_DIR/vendor/ironside.har"

echo "==> Installing ohpm dependencies (entry consumes @ironside/shell from local HAR)..."
"$OHPM_BIN" install --all
if [[ "$TARGET_MODE" != "har" ]]; then
  echo "==> Assembling entry HAP..."
  "$HVIGOR_BIN" assembleHap --mode module -p module=entry@default -p buildMode="$PROFILE"
fi
echo "==> HarmonyOS build completed ($TARGET_MODE, $PROFILE)."

if [[ "$INSTALL_DEVICE" -eq 1 ]]; then
  HDC_BIN=""
  if command -v hdc >/dev/null 2>&1; then
    HDC_BIN="$(command -v hdc)"
  elif [[ -x "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc" ]]; then
    HDC_BIN="/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc"
  fi
  if [[ -z "$HDC_BIN" ]]; then
    echo "[ERROR] hdc not found. Ensure DevEco Studio SDK toolchains are installed." >&2
    exit 1
  fi
  TARGETS_OUT="$("$HDC_BIN" list targets 2>/dev/null || true)"
  if [[ -z "$TARGETS_OUT" || "$TARGETS_OUT" == *"[Empty]"* ]]; then
    echo "[ERROR] No USB/network HarmonyOS device detected by hdc list targets." >&2
    exit 1
  fi
  HAP_FILE="$(find "$OHOS_DIR/entry/build" -name '*.hap' | head -n 1 || true)"
  if [[ -z "$HAP_FILE" ]]; then
    echo "[ERROR] No built .hap artifact found under $OHOS_DIR/entry/build." >&2
    exit 1
  fi
  echo "==> Installing $HAP_FILE to HarmonyOS device via $HDC_BIN..."
  "$HDC_BIN" install -r "$HAP_FILE"
  if [[ "$RUN_DEVICE" -eq 1 ]]; then
    BUNDLE_NAME="$(sed -n 's/.*"bundleName"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$OHOS_DIR/AppScope/app.json5" | head -n 1)"
    : "${BUNDLE_NAME:=com.yonjay.ironside}"
    echo "==> Launching $BUNDLE_NAME / EntryAbility on HarmonyOS device..."
    "$HDC_BIN" shell aa start -a EntryAbility -b "$BUNDLE_NAME"
  fi
fi
