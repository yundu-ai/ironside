#!/usr/bin/env bash
# Ironside 60-Second Agent-First One-Command Showcase
# Zero external dependencies (pure bash + standard POSIX grep/awk/sed + cargo).
#
# Demonstrates:
#   1. Headless CLI observation -> JSON Schema Draft 2020-12 Semantic Tree (`todo-agent`)
#   2. MCP 2026-07-28 handshake (`initialize`), `tools/list`, and typed Action dispatch (`workspace-pilot`)
#   3. Default-Deny Capability / Approval interception on Destructive actions (never executes silently)
#   4. Deterministic NDJSON Action Log export & offline time-travel replay verification

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

# ANSI styling when attached to a TTY
if [[ -t 1 ]]; then
  BOLD=$'\033[1m'
  DIM=$'\033[2m'
  CYAN=$'\033[36m'
  GREEN=$'\033[32m'
  YELLOW=$'\033[33m'
  RED=$'\033[31m'
  RESET=$'\033[0m'
else
  BOLD="" DIM="" CYAN="" GREEN="" YELLOW="" RED="" RESET=""
fi

step() {
  printf '\n%s%s==> %s%s\n' "$BOLD" "$CYAN" "$1" "$RESET"
}

pass() {
  printf '%s[PASS]%s %s\n' "$GREEN" "$RESET" "$1"
}

fail() {
  printf '%s[FAIL]%s %s\n' "$RED" "$RESET" "$1" >&2
  exit 1
}

assert_contains() {
  local haystack="$1"
  local needle="$2"
  local label="$3"
  if printf '%s' "$haystack" | grep -Fq "$needle"; then
    pass "$label"
  else
    printf '%sExpected substring not found:%s %s\n' "$RED" "$RESET" "$needle" >&2
    printf '%sActual output:%s\n%s\n' "$DIM" "$RESET" "$haystack" >&2
    fail "$label"
  fi
}

# Pure POSIX awk extractor for the JSON string value of `"text":"..."` from an MCP resources/read line.
extract_mcp_resource_text() {
  awk '
    {
      pos = index($0, "\"text\":\"")
      if (pos == 0) next
      s = substr($0, pos + 8)
      out = ""
      i = 1
      n = length(s)
      while (i <= n) {
        c = substr(s, i, 1)
        if (c == "\\") {
          i++
          esc = substr(s, i, 1)
          if (esc == "n") out = out "\n"
          else if (esc == "r") out = out "\r"
          else if (esc == "t") out = out "\t"
          else if (esc == "\"") out = out "\""
          else if (esc == "\\") out = out "\\"
          else out = out esc
        } else if (c == "\"") {
          break
        } else {
          out = out c
        }
        i++
      }
      printf "%s", out
    }
  '
}

START_TS="$(date +%s)"

printf '%s%sIronside v0.6.0 — 60-Second Agent-First Showcase%s\n' "$BOLD" "$CYAN" "$RESET"
printf '%sPure-native Rust · Zero Web DOM/WebView · Semantic Tree + MCP 2026-07-28 + Default-Deny + Replay%s\n' "$DIM" "$RESET"

# ---------------------------------------------------------------------------
# Step 0: Ensure demo binaries are built (cached incremental builds are <1s)
# ---------------------------------------------------------------------------
step "0/4 Preparing headless Agent-First binaries (todo-agent & workspace-pilot)"
TODO_BIN="$ROOT_DIR/target/debug/examples/todo-agent"
PILOT_BIN="$ROOT_DIR/target/debug/examples/workspace-pilot"

if [[ ! -x "$TODO_BIN" || ! -x "$PILOT_BIN" ]]; then
  cargo build -p ironside-ui --example todo-agent --example workspace-pilot --locked --quiet
fi
pass "Binaries ready: todo-agent & workspace-pilot"

# ---------------------------------------------------------------------------
# Step 1: Headless CLI Observation (JSON Schema Draft 2020-12 Semantic Tree)
# ---------------------------------------------------------------------------
step "1/4 Headless CLI Observation (JSON Schema Draft 2020-12 Semantic Tree)"
OBSERVE_JSON="$("$TODO_BIN" --json observe)"
printf '%s%s...%s\n' "$DIM" "$(printf '%s' "$OBSERVE_JSON" | head -c 260)" "$RESET"

assert_contains "$OBSERVE_JSON" '"ok":true' "Headless CLI observe succeeded with deterministic envelope"
assert_contains "$OBSERVE_JSON" '"revision":' "Semantic observation exposes monotonic Revision"
assert_contains "$OBSERVE_JSON" '"root":' "Semantic observation includes unified Semantic Tree root"
assert_contains "$OBSERVE_JSON" '"total_nodes":' "Semantic observation reports total Semantic Tree node count"

# ---------------------------------------------------------------------------
# Step 2 & 3: MCP 2026-07-28 Handshake, Typed Action & Default-Deny Approval
# ---------------------------------------------------------------------------
step "2/4 MCP 2026-07-28 Handshake, tools/list, Typed Write & Default-Deny Destructive Approval"
MCP_RESPONSES="$(
  printf '%s\n%s\n%s\n%s\n%s\n' \
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
    '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"pilot.queue_cleanup","arguments":{"path":"target"}}}' \
    '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"pilot.execute_cleanup","arguments":{"reason":"60s demo cleanup"}}}' \
    '{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"ironside://action-log/ndjson"}}' \
    | "$PILOT_BIN" --root "$ROOT_DIR/crates/core" --mcp-stdio
)"

LINE_INIT="$(printf '%s\n' "$MCP_RESPONSES" | sed -n '1p')"
LINE_TOOLS="$(printf '%s\n' "$MCP_RESPONSES" | sed -n '2p')"
LINE_WRITE="$(printf '%s\n' "$MCP_RESPONSES" | sed -n '3p')"
LINE_DESTRUCTIVE="$(printf '%s\n' "$MCP_RESPONSES" | sed -n '4p')"
LINE_NDJSON_RES="$(printf '%s\n' "$MCP_RESPONSES" | sed -n '5p')"

assert_contains "$LINE_INIT" '"protocolVersion":"2026-07-28"' "MCP initialize negotiated protocolVersion 2026-07-28"
assert_contains "$LINE_TOOLS" '"name":"pilot.execute_cleanup"' "tools/list exposes typed pilot.* Action contracts"
assert_contains "$LINE_TOOLS" '"destructiveHint":true' "Destructive Action declares destructiveHint: true"
assert_contains "$LINE_WRITE" '"state":"applied"' "Typed Write Action (pilot.queue_cleanup) applied cleanly"
assert_contains "$LINE_WRITE" '"revision":1' "Monotonic Revision advanced to rev #1"

step "3/4 Default-Deny Capability & Approval Governance Verification"
assert_contains "$LINE_DESTRUCTIVE" '"state":"pending_approval"' "Destructive Action intercepted as pending_approval (never runs silently)"
assert_contains "$LINE_DESTRUCTIVE" '"pendingApproval":true' "MCP _meta reports pendingApproval: true for human-in-the-loop review"
printf '%s  -> Safe Write applied at rev #1; Destructive cleanup halted awaiting explicit human approval.%s\n' "$YELLOW" "$RESET"

# ---------------------------------------------------------------------------
# Step 4: NDJSON Action Log Export & Deterministic Time-Travel Replay
# ---------------------------------------------------------------------------
step "4/4 NDJSON Action Log Export & Deterministic Time-Travel Replay"
NDJSON_LOG="$(printf '%s\n' "$LINE_NDJSON_RES" | extract_mcp_resource_text)"
if [[ -z "$NDJSON_LOG" ]]; then
  fail "Failed to extract NDJSON Action Log from ironside://action-log/ndjson"
fi

LOG_LINES="$(printf '%s\n' "$NDJSON_LOG" | grep -c '^{' || true)"
printf '%sExported %s NDJSON Action Log entries from MCP resource ironside://action-log/ndjson%s\n' "$DIM" "$LOG_LINES" "$RESET"

REPLAY_OUTPUT="$(printf '%s\n' "$NDJSON_LOG" | "$PILOT_BIN" --root "$ROOT_DIR/crates/core" --replay -)"
printf '%s\n' "$REPLAY_OUTPUT"

assert_contains "$REPLAY_OUTPUT" "Deterministic Time-Travel Replay" "Offline kernel executed deterministic time-travel replay"
assert_contains "$REPLAY_OUTPUT" "pilot.queue_cleanup -> applied" "Replayed Write Action matches original applied state"
assert_contains "$REPLAY_OUTPUT" "pilot.execute_cleanup -> pending_approval" "Replayed Destructive Action preserves pending_approval gate"
assert_contains "$REPLAY_OUTPUT" "Final state: rev #1" "Replayed final Revision matches live kernel (rev #1)"
assert_contains "$REPLAY_OUTPUT" "pending_approvals=1" "Replayed pending approval count matches (1)"
assert_contains "$REPLAY_OUTPUT" "executed_cleanups=0" "Zero destructive side effects executed before approval"

ELAPSED="$(( $(date +%s) - START_TS ))"
printf '\n%s%sAll Agent-First checks passed in %ss!%s\n' "$BOLD" "$GREEN" "$ELAPSED" "$RESET"
