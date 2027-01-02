#!/usr/bin/env bash
set -euo pipefail

ORDER=(
  ironside-debug
  ironside-core
  ironside-widget-macros
  ironside-reactivity
  ironside-kernel
  ironside-engine
  ironside-platform
  ironside-plugins
  ironside-protocol
  ironside-updater
  ironside-render-embedded
  ironside-render-pdf
  ironside-render-gpu
  ironside-render-software
  ironside-render-terminal
  ironside-widget
  ironside
  ironside-devtools
  ironside-cli
)

PRIVATE=(
  ironside-testing
  ironside-ui
  ironside-xtask
)

usage() {
  cat <<'EOF'
Usage: scripts/publish-crates.sh [--check|--publish]

  --check    Package all 19 publishable crates without uploading (default)
  --publish  Publish crates to crates.io in topological order; abort on first failure
EOF
}

mode="${1:---check}"
case "$mode" in
  --check)
    excludes=()
    for crate in "${PRIVATE[@]}"; do
      excludes+=(--exclude "$crate")
    done
    cargo package --workspace --locked --no-verify --allow-dirty "${excludes[@]}"
    ;;
  --publish)
    for crate in "${ORDER[@]}"; do
      echo "==> Publishing ${crate}"
      cargo publish -p "$crate" --locked
    done
    echo "All 19 publishable crates published."
    ;;
  -h|--help)
    usage
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac
