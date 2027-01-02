# Shared reporting, temp-directory cleanup, and rustup target helpers for check-mobile-env.sh.

PASS_COUNT=0
SKIP_COUNT=0
FAIL_COUNT=0
TMP_DIRS=()

cleanup_tmp_dirs() {
  if [[ ${#TMP_DIRS[@]} -gt 0 ]]; then
    for d in "${TMP_DIRS[@]}"; do
      if [[ -n "$d" && -d "$d" ]]; then
        rm -rf "$d"
      fi
    done
  fi
}

report_pass() {
  PASS_COUNT=$((PASS_COUNT + 1))
  printf '[PASS] %s\n' "$1"
}

report_skip() {
  SKIP_COUNT=$((SKIP_COUNT + 1))
  printf '[SKIP] %s\n' "$1"
}

report_fail() {
  FAIL_COUNT=$((FAIL_COUNT + 1))
  printf '[FAIL] %s\n' "$1"
}

has_target() {
  printf '%s\n' "$INSTALLED_TARGETS" | grep -qx "$1"
}
