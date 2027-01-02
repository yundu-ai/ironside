# Layer A #3-#8: Shell guards, manifest checks, line ceilings, decoupling, syntax & Cargo offline gates.

check_non_rust_embedder_line_ceiling() {
  local shells_root="${1:-platform-shells}"
  local max_allowed="${2:-600}"
  python3 - "$shells_root" "$max_allowed" <<'PYEOF'
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
ceiling = int(sys.argv[2])
exts = {".swift", ".kt", ".ets", ".c"}
exclude_dirs = {
    "build", "target", "oh_modules", ".hvigor", "Generated", ".build",
    ".gradle", "DerivedData", "hvigor", ".cxx", ".externalNativeBuild",
    "CMakeFiles",
}

checked = 0
max_lines = 0
max_file = ""
violations = []

for sub in ("ios", "android", "harmonyos"):
    base = root / sub
    if not base.exists():
        continue
    for path in sorted(base.rglob("*")):
        if not path.is_file() or path.suffix not in exts:
            continue
        rel = path.relative_to(base)
        if any(part in exclude_dirs or part.startswith(".") for part in rel.parts[:-1]):
            continue
        name = path.name
        if "_gen." in name or name.startswith("IronsideControlPlane.") or name == "index.d.ts":
            continue
        lines = sum(1 for _ in path.open("rb"))
        checked += 1
        if lines > max_lines:
            max_lines = lines
            max_file = str(path)
        if lines > ceiling:
            violations.append((lines, str(path)))

if violations:
    for lines, fpath in sorted(violations, reverse=True):
        print(f"  - {fpath} ({lines} lines > {ceiling})", file=sys.stderr)
    sys.exit(1)

print(
    f"Non-Rust embedder line ceiling (<={ceiling}): {checked} handwritten .swift/.kt/.ets/.c "
    f"files compliant (max: {max_file} = {max_lines} lines)"
)
PYEOF
}

check_generic_embedder_decoupling() {
  local shells_root="${1:-platform-shells}"
  python3 - "$shells_root" <<'PYEOF'
import pathlib
import re
import sys

root = pathlib.Path(sys.argv[1])
exts = {".swift", ".kt", ".ets", ".c", ".h"}
exclude_dirs = {
    "build", "target", "oh_modules", ".hvigor", "Generated", ".build",
    ".gradle", "DerivedData", "hvigor", ".cxx", ".externalNativeBuild",
    "CMakeFiles",
}
# Business showcase entry shells and debug harnesses are explicitly allowed to wire demo apps.
excluded_rel_prefixes = (
    "ios/App/",
    "android/app/src/",
    "harmonyos/entry/src/main/ets/",
    "harmonyos/entry/src/debug/ets/",
)
excluded_name_tokens = ("DeviceSelfTest", "PreviewHost", "PreviewClient")

forbidden = re.compile(
    r"(IronsideGlassTabBar|DaypulseGlassTabBar|\bdaypulse\b|DAYPULSE_TABS)",
    re.IGNORECASE,
)

checked = 0
violations = []

for sub in ("ios", "android", "harmonyos"):
    base = root / sub
    if not base.exists():
        continue
    for path in sorted(base.rglob("*")):
        if not path.is_file() or path.suffix not in exts:
            continue
        rel_sub = path.relative_to(base)
        if any(part in exclude_dirs or part.startswith(".") for part in rel_sub.parts[:-1]):
            continue
        name = path.name
        if "_gen." in name or name.startswith("IronsideControlPlane.") or name == "index.d.ts":
            continue
        rel_root = path.relative_to(root).as_posix()
        if any(rel_root.startswith(prefix) for prefix in excluded_rel_prefixes):
            continue
        if any(tok in name for tok in excluded_name_tokens):
            continue
        checked += 1
        text = path.read_text(encoding="utf-8", errors="ignore")
        for lineno, line in enumerate(text.splitlines(), start=1):
            m = forbidden.search(line)
            if m:
                violations.append((str(path), lineno, m.group(0), line.strip()))

if violations:
    for fpath, lineno, token, snippet in violations:
        print(f"  - {fpath}:{lineno}: forbidden business identifier '{token}' -> {snippet}", file=sys.stderr)
    sys.exit(1)

print(
    f"Generic embedder decoupling guard: {checked} generic host files verified "
    f"(zero daypulse / IronsideGlassTabBar hardcoding)"
)
PYEOF
}

run_shell_and_contract_checks() {
  # 3. Verify iOS Swift shell avoids deprecated UIScreen.main and hardcoded IME (0, 0, 2, 20) placeholder
  local ios_vc="platform-shells/ios/IronsideViewController.swift"
  if grep -Eq 'UIScreen\.main|CGRect\(x:\s*0,\s*y:\s*0,\s*width:\s*2,\s*height:\s*20\)' "$ios_vc"; then
    report_fail "iOS shell still contains deprecated UIScreen.main or hardcoded (0, 0, 2, 20) IME rect"
  else
    report_pass "iOS shell guard: zero UIScreen.main and zero hardcoded (0, 0, 2, 20) IME caret placeholders"
  fi

  # 4. Verify crates/ui/Cargo.toml declares staticlib + cdylib + desktop-winit and crates/platform/Cargo.toml declares winit-host
  local ui_manifest="crates/ui/Cargo.toml"
  local platform_manifest="crates/platform/Cargo.toml"
  if [[ ! -f "$ui_manifest" || ! -f "$platform_manifest" ]]; then
    report_fail "Missing $ui_manifest or $platform_manifest"
  else
    if grep -Eq 'crate-type\s*=.*staticlib' "$ui_manifest" \
      && grep -Eq 'crate-type\s*=.*cdylib' "$ui_manifest" \
      && grep -Eq '^desktop-winit\s*=.*ironside-platform/winit-host' "$ui_manifest" \
      && grep -Eq '^winit-host\s*=' "$platform_manifest"; then
      report_pass "Packaging manifest: $ui_manifest (staticlib + cdylib + desktop-winit) & $platform_manifest (optional winit-host)"
    else
      report_fail "Packaging manifest missing staticlib/cdylib/desktop-winit forwarding in $ui_manifest or winit-host in $platform_manifest"
    fi
  fi

  # 5. <= 500 lines hard ceiling check on mobile/engine/UI source files
  local line_violations=0
  local max_lines=0
  local max_file=""
  local file lines
  for file in \
    crates/engine/src/runtime/*.rs \
    crates/engine/src/runtime/*/*.rs \
    crates/widget/src/semantic_surface/*.rs \
    crates/ui/src/app_controller/*.rs \
    crates/ui/src/app_controller/mobile/*.rs \
    crates/ui/src/mobile_bridge/*.rs \
    crates/ui/src/desktop_host/mod.rs \
    crates/ui/src/lib.rs; do
    [[ -f "$file" ]] || continue
    lines="$(wc -l < "$file" | tr -d ' ')"
    if [[ "$lines" -gt "$max_lines" ]]; then
      max_lines="$lines"
      max_file="$file"
    fi
    if [[ "$lines" -gt 500 ]]; then
      report_fail "Source file exceeds 500-line ceiling: $file ($lines lines)"
      line_violations=$((line_violations + 1))
    fi
  done
  if [[ "$line_violations" -eq 0 ]]; then
    report_pass "Line-count ceiling (<=500): all mobile/engine/UI Rust files compliant (max: $max_file = $max_lines lines)"
  fi

  # 5b. <= 600 lines hard ceiling check on handwritten non-generated embedder files (ADR-0054)
  if ! command -v python3 >/dev/null 2>&1; then
    report_fail "python3 is required for non-Rust embedder line ceiling & decoupling guards"
  else
    if LINE_GUARD_REPORT="$(check_non_rust_embedder_line_ceiling "platform-shells" 600)"; then
      report_pass "$LINE_GUARD_REPORT"
    else
      report_fail "Non-Rust embedder line ceiling (<=600) violated in platform-shells/{ios,android,harmonyos}"
    fi
  fi

  # 5c. Generic Platform Embedder zero business-app hardcoding guard (ADR-0054)
  if command -v python3 >/dev/null 2>&1; then
    if DECOUPLE_REPORT="$(check_generic_embedder_decoupling "platform-shells")"; then
      report_pass "$DECOUPLE_REPORT"
    else
      report_fail "Generic Platform Embedder contains forbidden business-app hardcoding (daypulse / IronsideGlassTabBar)"
    fi
  fi

  # 6. Verify three-platform shell templates, accessibility/IME bridges, native glue, manifests & build scripts exist
  local shell_ok=1
  local required
  for required in \
    platform-shells/README.md \
    platform-shells/scripts/build-ios.sh \
    platform-shells/scripts/build-android.sh \
    platform-shells/scripts/build-harmonyos.sh \
    platform-shells/ios/IronsideBridge.h \
    platform-shells/ios/Generated/IronsideControlPlane.swift \
    platform-shells/ios/IronsideAccessibility.swift \
    platform-shells/ios/IronsideViewController.swift \
    platform-shells/ios/PlatformView/Delegates.swift \
    platform-shells/ios/Package.swift \
    platform-shells/ios/README.md \
    platform-shells/android/settings.gradle.kts \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideActivity.kt \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideActivityDelegates.kt \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideSurfaceView.kt \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideImeSyncController.kt \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideAccessibilityProvider.kt \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/accessibility/NodeHelpers.kt \
    platform-shells/android/build.gradle.kts \
    platform-shells/android/app/build.gradle.kts \
    platform-shells/android/ironside-shell/build.gradle.kts \
    platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/generated/IronsideControlPlane.kt \
    platform-shells/android/ironside-shell/src/main/cpp/ironside_control_jni_gen.c \
    platform-shells/android/AndroidManifest.xml \
    platform-shells/android/jni/ironside_jni.c \
    platform-shells/android/jni/ironside_jni_codec_input.c \
    platform-shells/android/jni/surface_and_render.c \
    platform-shells/android/jni/CMakeLists.txt \
    platform-shells/android/README.md \
    platform-shells/harmonyos/IronsidePage.ets \
    platform-shells/harmonyos/oh-package.json5 \
    platform-shells/harmonyos/build-profile.json5 \
    platform-shells/harmonyos/AppScope/app.json5 \
    platform-shells/harmonyos/entry/build-profile.json5 \
    platform-shells/harmonyos/ironside/build-profile.json5 \
    platform-shells/harmonyos/ironside/src/main/ets/IronsideHostA11yOverlay.ets \
    platform-shells/harmonyos/ironside/src/main/ets/host/bindings.ets \
    platform-shells/harmonyos/ironside/src/main/ets/generated/IronsideControlPlane.ets \
    platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c \
    platform-shells/harmonyos/napi/ironside_napi.c \
    platform-shells/harmonyos/napi/ironside_napi_os_cap.c \
    platform-shells/harmonyos/napi/ironside_napi_surface.c \
    platform-shells/harmonyos/napi/ironside_napi_arkui_node.c \
    platform-shells/harmonyos/napi/ironside_napi_arkui_node_ops.c \
    platform-shells/harmonyos/napi/CMakeLists.txt \
    platform-shells/harmonyos/README.md; do
    if [[ ! -f "$required" ]]; then
      report_fail "Missing platform shell file: $required"
      shell_ok=0
    fi
  done
  if [[ "$shell_ok" -eq 1 ]]; then
    report_pass "Platform shells, A11y/IME bridges, native C glue (JNI / N-API), manifests, and build scripts present"
  fi

  # 7. Shell build script syntax check (`bash -n`)
  local syntax_ok=1
  local script_file
  for script_file in \
    platform-shells/scripts/build-ios.sh \
    platform-shells/scripts/build-android.sh \
    platform-shells/scripts/build-harmonyos.sh \
    platform-shells/scripts/check-mobile-env.sh \
    platform-shells/scripts/mobile_env/*.sh; do
    if ! bash -n "$script_file"; then
      syntax_ok=0
    fi
  done
  if [[ "$syntax_ok" -eq 1 ]]; then
    report_pass "Mobile build & check scripts syntax verified (bash -n)"
  else
    report_fail "Mobile build / check script syntax check failed"
  fi

  # 8. Offline Rust fmt, zero-winit staticlib/cdylib build & test suites
  if [[ "$SKIP_CARGO" -eq 1 ]]; then
    report_skip "Cargo offline gates skipped via --skip-cargo"
  else
    if cargo fmt -p ironside-engine -p ironside-ui -- --check >/dev/null 2>&1; then
      report_pass "cargo fmt -p ironside-engine -p ironside-ui -- --check"
    else
      report_fail "cargo fmt -p ironside-engine -p ironside-ui -- --check"
    fi

    if cargo build -p ironside-ui --no-default-features --features bitmap --locked >/dev/null 2>&1; then
      report_pass "cargo build -p ironside-ui --no-default-features --features bitmap --locked (zero-winit staticlib/cdylib)"
    else
      report_fail "cargo build -p ironside-ui --no-default-features --features bitmap --locked"
    fi

    if cargo tree -p ironside-ui --no-default-features --features bitmap --edges normal --locked | grep -Eiq '\b(winit|web-sys|wasm-bindgen|wasm-bindgen-futures|js-sys|wry|webkit2gtk|webview2-com|tauri-runtime-wry)\b'; then
      report_fail "cargo tree -p ironside-ui --no-default-features --features bitmap contains unexpected winit or Web DOM/WebView dependency"
    else
      report_pass "cargo tree zero-winit & zero-Web-DOM/WebView assertion: ironside-ui --no-default-features --features bitmap"
    fi

    if cargo test -p ironside-engine --locked --quiet >/dev/null 2>&1; then
      report_pass "cargo test -p ironside-engine --locked"
    else
      report_fail "cargo test -p ironside-engine --locked"
    fi

    if cargo test -p ironside-ui --lib --test mobile_safe_area_and_ffi --test app_controller_mobile --test mobile_input_gaps --test app_controller_kernel_e2e --locked --quiet >/dev/null 2>&1; then
      report_pass "cargo test -p ironside-ui --lib --test mobile_safe_area_and_ffi --test app_controller_mobile --test mobile_input_gaps --test app_controller_kernel_e2e --locked"
    else
      report_fail "cargo test -p ironside-ui --lib --test mobile_safe_area_and_ffi --test app_controller_mobile --test mobile_input_gaps --test app_controller_kernel_e2e --locked"
    fi
  fi
}
