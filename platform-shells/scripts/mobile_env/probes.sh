# Layer B: Conditional cross-compilation & native compiler probes (iOS, Android, HarmonyOS).

probe_ios_toolchain() {
  local ios_dev_dir="${DEVELOPER_DIR:-}"
  if ! xcodebuild -version >/dev/null 2>&1 && [[ -d "/Applications/Xcode.app/Contents/Developer" ]]; then
    ios_dev_dir="/Applications/Xcode.app/Contents/Developer"
  fi

  if [[ -n "$ios_dev_dir" ]] || xcodebuild -version >/dev/null 2>&1; then
    if has_target "aarch64-apple-ios-sim" && has_target "aarch64-apple-ios"; then
      if [[ "$SKIP_CARGO" -eq 1 ]]; then
        report_skip "iOS (Xcode + aarch64-apple-ios / sim detected; cargo check skipped via --skip-cargo)"
      elif DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" cargo check -p ironside-ui --no-default-features --features bitmap --target aarch64-apple-ios --locked >/dev/null 2>&1 \
        && DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" cargo check -p ironside-ui --no-default-features --features bitmap --target aarch64-apple-ios-sim --locked >/dev/null 2>&1; then
        report_pass "iOS cross-check (aarch64-apple-ios & aarch64-apple-ios-sim zero-winit cargo check)"
      else
        report_fail "iOS cross-check (aarch64-apple-ios / aarch64-apple-ios-sim cargo check)"
      fi
    else
      report_skip "iOS Rust cross-check (requires rustup targets aarch64-apple-ios & aarch64-apple-ios-sim)"
    fi

    local swift_tmp
    swift_tmp="$(mktemp -d)"
    TMP_DIRS+=("$swift_tmp")
    local ios_sdk_path
    ios_sdk_path="$(DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" xcrun --sdk iphoneos --show-sdk-path 2>/dev/null || true)"
    if [[ -n "$ios_sdk_path" ]]; then
      mkdir -p "$swift_tmp/headers" "$swift_tmp/preview_headers"
      cp "$HEADER_FILE" "$swift_tmp/headers/IronsideBridge.h"
      cat > "$swift_tmp/headers/module.modulemap" <<'EOF'
module CIronsideBridge {
    header "IronsideBridge.h"
    export *
}
EOF
      cp "$HEADER_FILE" "$swift_tmp/preview_headers/IronsideBridge.h"
      cp platform-shells/ios/IronsidePreviewBridge.h "$swift_tmp/preview_headers/IronsidePreviewBridge.h"
      cat > "$swift_tmp/preview_headers/module.modulemap" <<'EOF'
module CIronsideBridge {
    header "IronsideBridge.h"
    header "IronsidePreviewBridge.h"
    export *
}
EOF
      local ios_swift_files=(
        platform-shells/ios/Generated/IronsideControlPlane.swift
        platform-shells/ios/IronsideViewController.swift
        platform-shells/ios/IronsideAccessibility.swift
        platform-shells/ios/IronsideMetalView.swift
        platform-shells/ios/IronsideTextInputBridge.swift
        platform-shells/ios/IronsideKeyboardInsetAnimator.swift
        platform-shells/ios/IronsidePlatformViewDtos.swift
        platform-shells/ios/IronsidePlatformViewHost.swift
        platform-shells/ios/IronsideNativeIslandHost.swift
        platform-shells/ios/IronsideSystemCapabilities.swift
        platform-shells/ios/IronsideOsCapabilities.swift
        platform-shells/ios/IronsideOsCapabilitiesSecurity.swift
        platform-shells/ios/IronsideOsCapabilitiesSharing.swift
        platform-shells/ios/IronsideOsCapabilitiesDevice.swift
        platform-shells/ios/IronsidePreviewHost.swift
        platform-shells/ios/IronsideDeviceSelfTest.swift
        platform-shells/ios/App/IronsideAppDelegate.swift
        platform-shells/ios/App/IronsideGlassTabBar.swift
      )
      if [[ -f "platform-shells/ios/PlatformView/Delegates.swift" ]]; then
        ios_swift_files+=("platform-shells/ios/PlatformView/Delegates.swift")
      fi
      if DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" xcrun --sdk iphoneos swiftc \
        -typecheck -warnings-as-errors \
        -target arm64-apple-ios16.0 \
        -sdk "$ios_sdk_path" \
        -module-cache-path "$swift_tmp/module-cache-release" \
        -I "$swift_tmp/headers" \
        "${ios_swift_files[@]}" >/dev/null 2>&1 \
        && DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" xcrun --sdk iphoneos swiftc \
        -typecheck -warnings-as-errors -D DEBUG \
        -target arm64-apple-ios16.0 \
        -sdk "$ios_sdk_path" \
        -module-cache-path "$swift_tmp/module-cache-debug" \
        -I "$swift_tmp/headers" \
        "${ios_swift_files[@]}" >/dev/null 2>&1 \
        && DEVELOPER_DIR="${ios_dev_dir:-${DEVELOPER_DIR:-}}" xcrun --sdk iphoneos swiftc \
        -typecheck -warnings-as-errors -D DEBUG -D IRONSIDE_PREVIEW_CLIENT \
        -target arm64-apple-ios16.0 \
        -sdk "$ios_sdk_path" \
        -module-cache-path "$swift_tmp/module-cache-preview" \
        -I "$swift_tmp/preview_headers" \
        "${ios_swift_files[@]}" >/dev/null 2>&1; then
        report_pass "iOS Swift SDK typecheck (all ${#ios_swift_files[@]} iOS Swift files, Release + DEBUG + DEBUG/IRONSIDE_PREVIEW_CLIENT -warnings-as-errors)"
      else
        report_fail "iOS Swift SDK typecheck failed"
      fi
    else
      report_skip "iOS Swift SDK typecheck (iphoneos SDK not found)"
    fi
    rm -rf "$swift_tmp"
  else
    report_skip "iOS cross-check & Swift SDK typecheck (requires full Xcode; CommandLineTools lacks iphoneos SDK)"
  fi
}

probe_android_toolchain() {
  if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME:-}" ]]; then
    if command -v cargo-ndk >/dev/null 2>&1 && has_target "aarch64-linux-android"; then
      if [[ "$SKIP_CARGO" -eq 1 ]]; then
        report_skip "Android Rust cross-check (NDK + cargo-ndk + target detected; skipped via --skip-cargo)"
      elif cargo check -p ironside-ui --no-default-features --features bitmap --target aarch64-linux-android --locked >/dev/null 2>&1; then
        report_pass "Android Rust cross-check (aarch64-linux-android zero-winit cargo check)"
      else
        report_fail "Android Rust cross-check (aarch64-linux-android cargo check)"
      fi
    else
      report_skip "Android Rust cross-check (requires cargo-ndk + rustup target aarch64-linux-android)"
    fi

    local ndk_clang
    ndk_clang="$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" -name 'aarch64-linux-android26-clang' -type f 2>/dev/null | head -n 1 || true)"
    if [[ -n "$ndk_clang" ]]; then
      if "$ndk_clang" -fsyntax-only -std=c11 -Wall -Wextra -Werror \
        -I platform-shells/ios \
        -I platform-shells/android/ironside-shell/src/main/cpp \
        platform-shells/android/jni/ironside_jni.c \
        platform-shells/android/jni/ironside_jni_codec_input.c \
        platform-shells/android/jni/surface_and_render.c \
        platform-shells/android/ironside-shell/src/main/cpp/ironside_control_jni_gen.c >/dev/null 2>&1; then
        report_pass "Android JNI C11 compiler check (ironside_jni.c + ironside_jni_codec_input.c + ironside_control_jni_gen.c against Android NDK headers)"
      else
        report_fail "Android JNI C11 compiler check failed (ironside_jni*.c + ironside_control_jni_gen.c)"
      fi
    else
      report_skip "Android JNI C11 compiler check (aarch64-linux-android26-clang not found in ANDROID_NDK_HOME)"
    fi
  else
    report_skip "Android cross-check & JNI C11 compiler check (requires ANDROID_NDK_HOME)"
  fi

  local android_sdk_jar=""
  if [[ -n "${ANDROID_HOME:-}" && -f "${ANDROID_HOME}/platforms/android-35/android.jar" ]]; then
    android_sdk_jar="${ANDROID_HOME}/platforms/android-35/android.jar"
  elif [[ -n "${ANDROID_SDK_ROOT:-}" && -f "${ANDROID_SDK_ROOT}/platforms/android-35/android.jar" ]]; then
    android_sdk_jar="${ANDROID_SDK_ROOT}/platforms/android-35/android.jar"
  fi
  if command -v kotlinc >/dev/null 2>&1 && [[ -n "$android_sdk_jar" ]]; then
    local kt_tmp
    kt_tmp="$(mktemp -d)"
    TMP_DIRS+=("$kt_tmp")
    if kotlinc -cp "$android_sdk_jar" -d "$kt_tmp" \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideActivity.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideActivityDelegates.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideSurfaceView.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideImeSyncController.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideAccessibilityProvider.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/accessibility/NodeHelpers.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/generated/IronsideControlPlane.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideOsCapabilities.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideOsSecurityHandlers.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideOsPlatformHandlers.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideNativeIslandHost.kt \
      platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideNativeControlBinder.kt >/dev/null 2>&1; then
      report_pass "Android Kotlin compiler check (all split IronsideActivity / OS capabilities / NativeIslandHost files)"
    else
      report_fail "Android Kotlin compiler check failed"
    fi
    rm -rf "$kt_tmp"
  else
    report_skip "Android Kotlin compiler check (requires kotlinc + Android SDK android-35 android.jar)"
  fi
}

probe_harmonyos_toolchain() {
  if [[ -n "${OHOS_NDK_HOME:-}" && -d "${OHOS_NDK_HOME:-}" ]]; then
    if has_target "aarch64-unknown-linux-ohos"; then
      if [[ "$SKIP_CARGO" -eq 1 ]]; then
        report_skip "HarmonyOS Rust cross-check (OHOS NDK + target detected; skipped via --skip-cargo)"
      elif cargo check -p ironside-ui --no-default-features --features bitmap --target aarch64-unknown-linux-ohos --locked >/dev/null 2>&1; then
        report_pass "HarmonyOS Rust cross-check (aarch64-unknown-linux-ohos zero-winit cargo check)"
      else
        report_fail "HarmonyOS Rust cross-check (aarch64-unknown-linux-ohos cargo check)"
      fi
    else
      report_skip "HarmonyOS Rust cross-check (requires rustup target aarch64-unknown-linux-ohos)"
    fi

    local ohos_clang ohos_sysroot
    if [[ -x "$OHOS_NDK_HOME/llvm/bin/clang" ]]; then
      ohos_clang="$OHOS_NDK_HOME/llvm/bin/clang"
    else
      ohos_clang="$(find "$OHOS_NDK_HOME" -name 'clang' -path '*/llvm/bin/clang' \( -type f -o -type l \) 2>/dev/null | head -n 1 || true)"
    fi
    if [[ -d "$OHOS_NDK_HOME/sysroot" ]]; then
      ohos_sysroot="$OHOS_NDK_HOME/sysroot"
    else
      ohos_sysroot="$(find "$OHOS_NDK_HOME" -maxdepth 3 -name 'sysroot' -type d 2>/dev/null | head -n 1 || true)"
    fi
    if [[ -n "$ohos_clang" && -n "$ohos_sysroot" ]]; then
      if "$ohos_clang" --target=aarch64-linux-ohos --sysroot="$ohos_sysroot" \
        -fsyntax-only -std=c11 -Wall -Wextra -Werror \
        -DIRONSIDE_OHOS_ARKUI_CAPI=1 \
        -DIRONSIDE_OHOS_DEVICEINFO_NDK=1 \
        -I platform-shells/ios \
        -I platform-shells/harmonyos/ironside/src/main/cpp \
        platform-shells/harmonyos/napi/ironside_napi.c \
        platform-shells/harmonyos/napi/ironside_napi_os_cap.c \
        platform-shells/harmonyos/napi/ironside_napi_surface.c \
        platform-shells/harmonyos/napi/ironside_napi_arkui_node.c \
        platform-shells/harmonyos/napi/ironside_napi_arkui_node_ops.c \
        platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c >/dev/null 2>&1 \
        && "$ohos_clang" --target=aarch64-linux-ohos --sysroot="$ohos_sysroot" \
        -fsyntax-only -std=c11 -Wall -Wextra -Werror \
        -DIRONSIDE_OHOS_ARKUI_CAPI=0 \
        -DIRONSIDE_OHOS_DEVICEINFO_NDK=0 \
        -I platform-shells/ios \
        -I platform-shells/harmonyos/ironside/src/main/cpp \
        platform-shells/harmonyos/napi/ironside_napi.c \
        platform-shells/harmonyos/napi/ironside_napi_os_cap.c \
        platform-shells/harmonyos/napi/ironside_napi_surface.c \
        platform-shells/harmonyos/napi/ironside_napi_arkui_node.c \
        platform-shells/harmonyos/napi/ironside_napi_arkui_node_ops.c \
        platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c >/dev/null 2>&1; then
        report_pass "HarmonyOS N-API C11 compiler check (IRONSIDE_OHOS_ARKUI_CAPI=1 & 0 across all 6 N-API C files against OHOS NDK sysroot)"
      else
        report_fail "HarmonyOS N-API C11 compiler check failed (ironside_napi*.c + ironside_control_napi_gen.c)"
      fi
    else
      report_skip "HarmonyOS N-API C11 compiler check (clang/sysroot not found in OHOS_NDK_HOME)"
    fi
  else
    report_skip "HarmonyOS cross-check & N-API C11 compiler check (requires OHOS_NDK_HOME)"
  fi
}

run_layer_b_probes() {
  INSTALLED_TARGETS=""
  if command -v rustup >/dev/null 2>&1; then
    INSTALLED_TARGETS="$(rustup target list --installed 2>/dev/null || true)"
  fi

  probe_ios_toolchain
  probe_android_toolchain
  probe_harmonyos_toolchain
}
