# Layer A #2: C11 header syntax check and FFI stub generation orchestrator.

generate_ffi_stubs_c() {
  local out_path="$1"
  python3 - "$HEADER_FILE" "$out_path" <<'PYEOF'
import pathlib
import re
import sys

header_path = pathlib.Path(sys.argv[1])
out_path = pathlib.Path(sys.argv[2])

raw = header_path.read_text(encoding="utf-8")
raw = re.sub(r"/\*.*?\*/", "", raw, flags=re.S)
raw = re.sub(r"//[^\n]*", "", raw)
lines = [
    line for line in raw.splitlines()
    if not line.lstrip().startswith("#") and 'extern "C"' not in line
]
cleaned = "\n".join(lines)
cleaned = re.sub(r"\bIRONSIDE_COUNTED_BY\s*\([^)]*\)", "", cleaned)

pattern = re.compile(
    r"([A-Za-z_][A-Za-z0-9_\s\*]*?)\b(ironside_[a-z0-9_]+)\s*\(([^)]*)\)\s*;",
    re.S,
)

chunks = [
    '#include <stddef.h>',
    '#include <stdint.h>',
    '#include "IronsideBridge.h"',
    '',
]

count = 0
for m in pattern.finditer(cleaned):
    ret_raw = re.sub(r"\s+", " ", m.group(1).strip())
    if ret_raw.startswith("typedef"):
        continue
    name = m.group(2)
    params_raw = re.sub(r"\s+", " ", m.group(3).strip())
    param_names = []
    if params_raw and params_raw != "void":
        for p in params_raw.split(","):
            pm = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)$", p.strip())
            if not pm:
                raise SystemExit(f"Cannot parse C parameter '{p}' in {name}")
            param_names.append(pm.group(2))
    sig_params = params_raw if params_raw else "void"
    body_lines = [f"    (void){pn};" for pn in param_names]
    if ret_raw == "void":
        pass
    elif "*" in ret_raw:
        body_lines.append("    return NULL;")
    elif ret_raw == "float":
        body_lines.append("    return 0.0f;")
    else:
        body_lines.append("    return 0;")
    body = "\n".join(body_lines)
    chunks.append(f"{ret_raw} {name}({sig_params}) {{\n{body}\n}}\n")
    count += 1

if count == 0:
    raise SystemExit("No ironside_* prototypes found while generating ffi_stubs.c")

out_path.write_text("\n".join(chunks), encoding="utf-8")
PYEOF
}

run_c11_header_and_link_checks() {
  if command -v cc >/dev/null 2>&1; then
    if cc -x c -fsyntax-only -std=c11 -Wall -Wextra -Werror "$HEADER_FILE" >/dev/null 2>&1; then
      report_pass "C11 header syntax check: $HEADER_FILE (-x c -std=c11 -Wall -Wextra -Werror)"
    else
      report_fail "C11 header syntax check failed: $HEADER_FILE"
      cc -x c -fsyntax-only -std=c11 -Wall -Wextra -Werror "$HEADER_FILE" || true
    fi

    if ! command -v python3 >/dev/null 2>&1; then
      report_fail "python3 is required to generate C11 FFI stub link check"
    else
      C_LINK_TMP="$(mktemp -d)"
      TMP_DIRS+=("$C_LINK_TMP")
      mkdir -p \
        "$C_LINK_TMP/android_inc/android" \
        "$C_LINK_TMP/ohos_inc/napi" \
        "$C_LINK_TMP/ohos_inc/ace/xcomponent" \
        "$C_LINK_TMP/ohos_arkui_inc/arkui" \
        "$C_LINK_TMP/ohos_arkui_inc/ace/xcomponent" \
        "$C_LINK_TMP/ohos_arkui_inc/multimedia/image_framework/image"

      generate_ffi_stubs_c "$C_LINK_TMP/ffi_stubs.c"
      write_and_verify_android_jni_stubs "$C_LINK_TMP"
      write_harmonyos_stub_headers "$C_LINK_TMP"
      write_and_verify_harmonyos_napi_stubs "$C_LINK_TMP"
    fi
  else
    report_skip "C11 header & JNI/N-API compile+link checks (cc compiler not found in PATH)"
  fi
}
