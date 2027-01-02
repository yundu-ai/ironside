#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$ROOT_DIR"

SKIP_CARGO=0
for arg in "$@"; do
  case "$arg" in
    --skip-cargo)
      SKIP_CARGO=1
      ;;
    -h|--help)
      cat <<'EOF'
Usage: bash platform-shells/scripts/check-mobile-env.sh [--skip-cargo]

Layered mobile & Agent Kernel bridge self-check:
  Layer A: Offline automated checks (C header <-> Rust FFI exact prototype & arity parity,
           Swift/JNI/N-API call-site arity parity, C11 strict syntax check, <=500-line Rust audit,
           <=600-line non-Rust embedder audit, generic embedder decoupling guard,
           build script syntax check, cargo tests)
  Layer B: Conditional cross-compilation & native compiler probes (honest PASS / SKIP when SDK
           or Rust target is missing)
  Layer C: On-device / simulator manual verification checklist reminder
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

# shellcheck source=platform-shells/scripts/mobile_env/common.sh
source "$SCRIPT_DIR/mobile_env/common.sh"
# shellcheck source=platform-shells/scripts/mobile_env/abi.sh
source "$SCRIPT_DIR/mobile_env/abi.sh"
# shellcheck source=platform-shells/scripts/mobile_env/android_stubs.sh
source "$SCRIPT_DIR/mobile_env/android_stubs.sh"
# shellcheck source=platform-shells/scripts/mobile_env/harmonyos_headers.sh
source "$SCRIPT_DIR/mobile_env/harmonyos_headers.sh"
# shellcheck source=platform-shells/scripts/mobile_env/harmonyos_stubs.sh
source "$SCRIPT_DIR/mobile_env/harmonyos_stubs.sh"
# shellcheck source=platform-shells/scripts/mobile_env/c11_link.sh
source "$SCRIPT_DIR/mobile_env/c11_link.sh"
# shellcheck source=platform-shells/scripts/mobile_env/contracts.sh
source "$SCRIPT_DIR/mobile_env/contracts.sh"
# shellcheck source=platform-shells/scripts/mobile_env/probes.sh
source "$SCRIPT_DIR/mobile_env/probes.sh"

trap cleanup_tmp_dirs EXIT INT TERM

echo "================================================================="
echo "Ironside Mobile Agent Kernel Bridge Self-Check (Stage 3B+)"
echo "Workspace: $ROOT_DIR"
echo "================================================================="

echo ""
echo "--- Layer A: Offline Automated Checks ---"

HEADER_FILE="platform-shells/ios/IronsideBridge.h"
FFI_DIR="crates/ui/src/mobile_bridge"

run_ffi_abi_parity_check
run_c11_header_and_link_checks
run_shell_and_contract_checks

echo ""
echo "--- Layer B: Conditional Cross-Compilation & Native Compiler Probes ---"

run_layer_b_probes

echo ""
echo "--- Layer C: Manual On-Device / Simulator Verification Checklist ---"
echo "  [MANUAL] Native Surface mount: CAMetalLayer (iOS) / ANativeWindow (Android) / OHNativeWindow (HarmonyOS)"
echo "  [MANUAL] 60/120Hz orientation rotation & HiDPI resize verification"
echo "  [MANUAL] System CJK/Latin IME caret anchoring, candidate bar, selection & blur dismissal"
echo "  [MANUAL] Background / lock-screen / phone-call interruption releases EditLease immediately & resumes without stale frames"
echo "  [MANUAL] External MCP/CLI high-risk action triggers live approval banner & >=44pt single-tap approve/reject"

echo ""
echo "================================================================="
printf 'Summary: PASS=%d  SKIP=%d  FAIL=%d\n' "$PASS_COUNT" "$SKIP_COUNT" "$FAIL_COUNT"
echo "================================================================="

if [[ "$FAIL_COUNT" -ne 0 ]]; then
  exit 1
fi
