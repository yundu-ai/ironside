# Layer A #1: C header <-> Rust C-FFI symbol, prototype, type & Swift/JNI/N-API call-site arity parity.

run_ffi_abi_parity_check() {
  if [[ ! -f "$HEADER_FILE" || ! -d "$FFI_DIR" ]]; then
    report_fail "Missing $HEADER_FILE or $FFI_DIR"
  elif ! command -v python3 >/dev/null 2>&1; then
    report_fail "python3 is required for C header <-> Rust FFI prototype & call-site arity check"
  else
    local callsites=(
      "platform-shells/ios/Generated/IronsideControlPlane.swift"
      "platform-shells/ios/IronsideViewController.swift"
      "platform-shells/ios/IronsideAccessibility.swift"
      "platform-shells/ios/IronsideMetalView.swift"
      "platform-shells/ios/IronsideTextInputBridge.swift"
      "platform-shells/ios/IronsideKeyboardInsetAnimator.swift"
      "platform-shells/ios/IronsidePlatformViewDtos.swift"
      "platform-shells/ios/IronsidePlatformViewHost.swift"
      "platform-shells/ios/IronsideSystemCapabilities.swift"
      "platform-shells/ios/IronsideOsCapabilities.swift"
      "platform-shells/ios/IronsideOsCapabilitiesSecurity.swift"
      "platform-shells/ios/IronsideOsCapabilitiesSharing.swift"
      "platform-shells/ios/IronsideOsCapabilitiesDevice.swift"
      "platform-shells/ios/IronsideNativeIslandHost.swift"
      "platform-shells/ios/App/IronsideAppDelegate.swift"
      "platform-shells/ios/App/IronsideGlassTabBar.swift"
      "platform-shells/android/jni/ironside_jni.c"
      "platform-shells/android/jni/ironside_jni_codec_input.c"
      "platform-shells/android/ironside-shell/src/main/cpp/ironside_control_jni_gen.c"
      "platform-shells/harmonyos/napi/ironside_napi.c"
      "platform-shells/harmonyos/napi/ironside_napi_os_cap.c"
      "platform-shells/harmonyos/napi/ironside_napi_surface.c"
      "platform-shells/harmonyos/napi/ironside_napi_arkui_node.c"
      "platform-shells/harmonyos/napi/ironside_napi_arkui_node_ops.c"
      "platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c"
    )
    if [[ -f "platform-shells/ios/PlatformView/Delegates.swift" ]]; then
      callsites+=("platform-shells/ios/PlatformView/Delegates.swift")
    fi
    if [[ -f "platform-shells/android/jni/surface_and_render.c" ]]; then
      callsites+=("platform-shells/android/jni/surface_and_render.c")
    fi
    if ABI_REPORT="$(python3 - "$HEADER_FILE" "$FFI_DIR" "${callsites[@]}" <<'PYEOF'
import pathlib
import re
import sys

header_path = pathlib.Path(sys.argv[1])
ffi_dir = pathlib.Path(sys.argv[2])
callsite_paths = [pathlib.Path(p) for p in sys.argv[3:]]


def strip_c_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def strip_c_or_swift_comments_and_strings(text: str) -> str:
    out = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and text[i] != "\n":
                i += 1
        elif ch == "/" and nxt == "*":
            i += 2
            depth = 1
            while i < n and depth > 0:
                if i + 1 < n and text[i] == "/" and text[i + 1] == "*":
                    depth += 1
                    i += 2
                elif i + 1 < n and text[i] == "*" and text[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
        elif ch == '"':
            out.append('""')
            i += 1
            while i < n:
                if text[i] == "\\" and i + 1 < n:
                    i += 2
                elif text[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
        elif ch == "'":
            out.append("''")
            i += 1
            while i < n:
                if text[i] == "\\" and i + 1 < n:
                    i += 2
                elif text[i] == "'":
                    i += 1
                    break
                else:
                    i += 1
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def norm_c_type(raw: str) -> str:
    s = re.sub(r"\s+", " ", raw.strip())
    s = re.sub(r"\s*\*\s*", " *", s)
    mapping = {
        "void": "void",
        "int32_t": "i32",
        "int64_t": "i64",
        "uint32_t": "u32",
        "uint64_t": "u64",
        "size_t": "usize",
        "float": "f32",
        "double": "f64",
        "IronsideAppHandle *": "*mut IronsideAppHandle",
        "const IronsideAppHandle *": "*const IronsideAppHandle",
        "const uint8_t *": "*const u8",
        "uint8_t *": "*mut u8",
        "void *": "*mut c_void",
        "const void *": "*const c_void",
        "char *": "*mut c_char",
        "const char *": "*const c_char",
        "float *": "*mut f32",
        "const float *": "*const f32",
        "IronsideRedrawCallback": "Option<IronsideRedrawCallback>",
        "IronsideHapticCallback": "Option<IronsideHapticCallback>",
        "IronsideUserDataRelease": "Option<IronsideUserDataRelease>",
        "IronsideOsCapabilityHandlerFn": "Option<IronsideOsCapabilityHandlerFn>",
        "IronsideHostStringFreeFn": "Option<IronsideHostStringFreeFn>",
    }
    return mapping.get(s, f"C_UNMAPPED({s})")


def norm_rust_type(raw: str) -> str:
    s = re.sub(r"\s+", " ", raw.strip())
    if not s or s == "()":
        return "void"
    return s


def parse_c_header(path: pathlib.Path):
    raw = strip_c_comments(path.read_text(encoding="utf-8"))
    lines = [
        line for line in raw.splitlines()
        if not line.lstrip().startswith("#") and 'extern "C"' not in line
    ]
    cleaned = "\n".join(lines)
    # Strip header-only bounds-safety macros (e.g. IRONSIDE_COUNTED_BY(len)) before prototype parsing.
    cleaned = re.sub(r"\bIRONSIDE_COUNTED_BY\s*\([^)]*\)", "", cleaned)
    pattern = re.compile(
        r"([A-Za-z_][A-Za-z0-9_\s\*]*?)\b(ironside_[a-z0-9_]+)\s*\(([^)]*)\)\s*;",
        re.S,
    )
    protos = {}
    for m in pattern.finditer(cleaned):
        ret_raw, name, params_raw = m.group(1), m.group(2), m.group(3).strip()
        if ret_raw.strip().startswith("typedef"):
            continue
        ret_ty = norm_c_type(ret_raw)
        if not params_raw or params_raw == "void":
            param_types = []
        else:
            param_types = []
            for p in params_raw.split(","):
                p = p.strip()
                # Strip parameter name while preserving pointer stars.
                pm = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)$", p)
                if not pm:
                    raise SystemExit(f"Cannot parse C parameter '{p}' in {name}")
                param_types.append(norm_c_type(pm.group(1)))
        protos[name] = (ret_ty, param_types)
    return protos


def parse_rust_ffi(directory: pathlib.Path):
    pattern = re.compile(
        r'pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(ironside_[a-z0-9_]+)\s*\(([^)]*)\)\s*(?:->\s*([^\{]+))?\{',
        re.S,
    )
    protos = {}
    for rs_file in sorted(directory.rglob("*.rs")):
        # `preview_client.rs` is strictly gated behind `--features preview-client` and excluded
        # from the stable production `IronsideBridge.h` ABI (ADR-0042).
        if rs_file.name in ("tests.rs", "preview_client.rs"):
            continue
        cleaned = strip_c_comments(rs_file.read_text(encoding="utf-8"))
        for m in pattern.finditer(cleaned):
            name = m.group(1)
            params_raw = m.group(2).strip()
            ret_raw = (m.group(3) or "()").strip()
            ret_ty = norm_rust_type(ret_raw)
            param_types = []
            if params_raw:
                for p in params_raw.split(","):
                    p = p.strip()
                    if not p:
                        continue
                    if ":" not in p:
                        raise SystemExit(f"Cannot parse Rust parameter '{p}' in {name}")
                    _, ty = p.split(":", 1)
                    param_types.append(norm_rust_type(ty))
            protos[name] = (ret_ty, param_types)
    return protos


def count_call_args(text: str, open_paren_idx: int) -> int:
    depth_paren = 1
    depth_brace = 0
    depth_bracket = 0
    i = open_paren_idx + 1
    n = len(text)
    has_non_ws = False
    commas = 0
    while i < n and depth_paren > 0:
        ch = text[i]
        if ch == "(":
            depth_paren += 1
            has_non_ws = True
        elif ch == ")":
            depth_paren -= 1
            if depth_paren == 0:
                break
        elif ch == "{":
            depth_brace += 1
            has_non_ws = True
        elif ch == "}":
            depth_brace = max(0, depth_brace - 1)
        elif ch == "[":
            depth_bracket += 1
            has_non_ws = True
        elif ch == "]":
            depth_bracket = max(0, depth_bracket - 1)
        elif ch == "," and depth_paren == 1 and depth_brace == 0 and depth_bracket == 0:
            commas += 1
        elif not ch.isspace():
            has_non_ws = True
        i += 1
    if depth_paren != 0:
        return -1
    return (commas + 1) if has_non_ws else 0


c_protos = parse_c_header(header_path)
rs_protos = parse_rust_ffi(ffi_dir)
errors = []

if not c_protos or not rs_protos:
    errors.append(f"Empty FFI prototype set (header={len(c_protos)}, rust={len(rs_protos)})")

for sym in sorted(set(c_protos) ^ set(rs_protos)):
    where = "only in IronsideBridge.h" if sym in c_protos else "only in mobile_bridge/"
    errors.append(f"Symbol mismatch: {sym} ({where})")

for sym in sorted(set(c_protos) & set(rs_protos)):
    c_ret, c_params = c_protos[sym]
    r_ret, r_params = rs_protos[sym]
    if c_ret != r_ret:
        errors.append(f"Return type drift on {sym}: header={c_ret} vs rust={r_ret}")
    if len(c_params) != len(r_params):
        errors.append(
            f"Arity drift on {sym}: header={len(c_params)} params vs rust={len(r_params)} params"
        )
    else:
        for idx, (ct, rt) in enumerate(zip(c_params, r_params)):
            if ct != rt:
                errors.append(
                    f"Param #{idx + 1} type drift on {sym}: header={ct} vs rust={rt}"
                )

call_checks = 0
call_pattern = re.compile(r"\b(ironside_(?:app_[a-z0-9_]+|string_free|register_font_bytes))\s*\(")
for cs_path in callsite_paths:
    if not cs_path.exists():
        errors.append(f"Missing call-site file: {cs_path}")
        continue
    raw = cs_path.read_text(encoding="utf-8")
    cleaned = strip_c_or_swift_comments_and_strings(raw)
    for m in call_pattern.finditer(cleaned):
        sym = m.group(1)
        open_idx = m.end() - 1
        arity = count_call_args(cleaned, open_idx)
        call_checks += 1
        if sym not in c_protos:
            errors.append(f"{cs_path}: calls undeclared FFI symbol '{sym}'")
            continue
        expected = len(c_protos[sym][1])
        if arity != expected:
            errors.append(
                f"{cs_path}: call to {sym} passes {arity} args, header declares {expected}"
            )

if errors:
    for err in errors:
        print(f"  - {err}", file=sys.stderr)
    sys.exit(1)

print(
    f"FFI ABI parity: {len(rs_protos)} prototypes (name + return + param types + arity) "
    f"and {call_checks} Swift/JNI/N-API call sites match IronsideBridge.h 100%"
)
PYEOF
    )"; then
      report_pass "$ABI_REPORT"
    else
      report_fail "FFI prototype / call-site ABI parity check failed"
    fi
  fi
}
