#!/usr/bin/env bash
# Ironside CLI (`is`) installer — pure-native Rust CLI & MCP 2026-07-28 server.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/yundu-ai/ironside/main/scripts/install.sh | bash
#   bash scripts/install.sh --version v0.6.0
#   bash scripts/install.sh --from-source
#   bash scripts/install.sh --install-dir "$HOME/.local/bin"

set -euo pipefail

REPO="yundu-ai/ironside"
BIN_NAME="is"
CRATE_NAME="ironside-cli"
INSTALL_DIR="${IRONSIDE_INSTALL_DIR:-$HOME/.local/bin}"
REQUESTED_VERSION="${IRONSIDE_VERSION:-latest}"
FROM_SOURCE=0
SHOW_PATH_HINT=1
TMP_DIR=""

usage() {
  cat <<'EOF'
Ironside CLI (`is`) Installer

USAGE:
  install.sh [OPTIONS]

OPTIONS:
  --version <VER>       Install a specific version (e.g. v0.6.0, 0.6.0, or latest) [default: latest]
  --from-source         Build and install via `cargo install --locked ironside-cli`
  --install-dir <DIR>   Destination directory for the `is` binary [default: ~/.local/bin]
  --no-path-hint        Suppress shell PATH configuration instructions
  -h, --help            Print this help message

ENVIRONMENT:
  IRONSIDE_VERSION      Default version when --version is not specified
  IRONSIDE_INSTALL_DIR  Default install directory when --install-dir is not specified
EOF
}

log() {
  printf '[ironside] %s\n' "$*" >&2
}

die() {
  printf '[ironside] error: %s\n' "$*" >&2
  exit 1
}

cleanup() {
  if [[ -n "${TMP_DIR}" && -d "${TMP_DIR}" ]]; then
    rm -rf "${TMP_DIR}"
  fi
}
trap cleanup EXIT

require_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

detect_target() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"

  case "${os}" in
    Darwin)
      case "${arch}" in
        arm64|aarch64) printf '%s\n' "aarch64-apple-darwin" ;;
        x86_64)        printf '%s\n' "x86_64-apple-darwin" ;;
        *) die "unsupported macOS architecture: ${arch} (try --from-source)" ;;
      esac
      ;;
    Linux)
      case "${arch}" in
        x86_64|amd64)  printf '%s\n' "x86_64-unknown-linux-gnu" ;;
        aarch64|arm64) printf '%s\n' "aarch64-unknown-linux-gnu" ;;
        *) die "unsupported Linux architecture: ${arch} (try --from-source)" ;;
      esac
      ;;
    *)
      die "unsupported operating system: ${os} (try --from-source with Cargo)"
      ;;
  esac
}

normalize_tag() {
  local raw="$1"
  if [[ "${raw}" == "latest" ]]; then
    printf '%s\n' "latest"
  elif [[ "${raw}" == v* ]]; then
    printf '%s\n' "${raw}"
  else
    printf 'v%s\n' "${raw}"
  fi
}

resolve_latest_tag() {
  require_cmd curl
  local effective tag
  effective="$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)"
  tag="${effective##*/}"
  if [[ -z "${tag}" || "${tag}" == "latest" || "${tag}" == "releases" ]]; then
    return 1
  fi
  printf '%s\n' "${tag}"
}

compute_sha256() {
  local file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "${file}" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "${file}" | awk '{print $1}'
  else
    die "neither sha256sum nor shasum is available to verify SHA-256 checksums"
  fi
}

verify_sha256() {
  local archive="$1"
  local checksum_file="$2"
  local expected actual

  expected="$(awk '{print $1}' "${checksum_file}" | tr -d '\r\n' | tr '[:upper:]' '[:lower:]')"
  if [[ ! "${expected}" =~ ^[0-9a-f]{64}$ ]]; then
    die "invalid SHA-256 checksum format in ${checksum_file}"
  fi

  actual="$(compute_sha256 "${archive}" | tr '[:upper:]' '[:lower:]')"
  if [[ "${actual}" != "${expected}" ]]; then
    die "SHA-256 checksum mismatch for $(basename "${archive}"): expected ${expected}, got ${actual}"
  fi
  log "SHA-256 verified (${actual:0:16}...)"
}

install_from_release() {
  local tag="$1"
  local target="$2"
  local archive_name="${BIN_NAME}-${tag}-${target}.tar.gz"
  local base_url="https://github.com/${REPO}/releases/download/${tag}"
  local archive_url="${base_url}/${archive_name}"
  local checksum_url="${archive_url}.sha256"

  require_cmd curl
  require_cmd tar

  local archive_path="${TMP_DIR}/${archive_name}"
  local checksum_path="${TMP_DIR}/${archive_name}.sha256"
  local extract_dir="${TMP_DIR}/extract"
  mkdir -p "${extract_dir}"

  log "downloading ${archive_name} (${tag})..."
  if ! curl -fsSL --retry 3 --retry-delay 1 -o "${archive_path}" "${archive_url}"; then
    return 1
  fi
  if ! curl -fsSL --retry 3 --retry-delay 1 -o "${checksum_path}" "${checksum_url}"; then
    die "checksum file missing for ${archive_name}; refusing unverified install (use --from-source to build via Cargo)"
  fi

  verify_sha256 "${archive_path}" "${checksum_path}"

  tar -xzf "${archive_path}" -C "${extract_dir}"
  local extracted_bin=""
  if [[ -f "${extract_dir}/${BIN_NAME}" ]]; then
    extracted_bin="${extract_dir}/${BIN_NAME}"
  else
    extracted_bin="$(find "${extract_dir}" -maxdepth 3 -type f -name "${BIN_NAME}" | head -n 1 || true)"
  fi
  [[ -n "${extracted_bin}" && -f "${extracted_bin}" ]] || die "archive did not contain '${BIN_NAME}' binary"

  mkdir -p "${INSTALL_DIR}"
  install -m 0755 "${extracted_bin}" "${INSTALL_DIR}/${BIN_NAME}"
  return 0
}

install_from_source() {
  local tag="$1"
  require_cmd cargo

  local stage_root="${TMP_DIR}/cargo-root"
  mkdir -p "${stage_root}" "${INSTALL_DIR}"

  local -a cargo_args=(install --locked --force --root "${stage_root}" "${CRATE_NAME}")
  if [[ "${tag}" != "latest" ]]; then
    cargo_args+=(--version "${tag#v}")
  fi

  log "building from source: cargo ${cargo_args[*]}"
  cargo "${cargo_args[@]}"

  local built_bin="${stage_root}/bin/${BIN_NAME}"
  [[ -f "${built_bin}" ]] || die "cargo install succeeded but '${built_bin}' was not found"
  install -m 0755 "${built_bin}" "${INSTALL_DIR}/${BIN_NAME}"
}

print_path_hint() {
  [[ "${SHOW_PATH_HINT}" -eq 1 ]] || return 0
  case ":${PATH}:" in
    *":${INSTALL_DIR}:"*) return 0 ;;
  esac

  local shell_name
  shell_name="$(basename "${SHELL:-sh}")"
  log "${INSTALL_DIR} is not currently in your PATH."
  case "${shell_name}" in
    zsh)
      printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.zshrc && source ~/.zshrc\n' "${INSTALL_DIR}" >&2
      ;;
    bash)
      printf '  echo '\''export PATH="%s:$PATH"'\'' >> ~/.bashrc && source ~/.bashrc\n' "${INSTALL_DIR}" >&2
      ;;
    fish)
      printf '  fish_add_path %s\n' "${INSTALL_DIR}" >&2
      ;;
    *)
      printf '  export PATH="%s:$PATH"\n' "${INSTALL_DIR}" >&2
      ;;
  esac
}

parse_args() {
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --version)
        [[ $# -ge 2 ]] || die "--version requires an argument"
        REQUESTED_VERSION="$2"
        shift 2
        ;;
      --from-source)
        FROM_SOURCE=1
        shift
        ;;
      --install-dir)
        [[ $# -ge 2 ]] || die "--install-dir requires an argument"
        INSTALL_DIR="$2"
        shift 2
        ;;
      --no-path-hint)
        SHOW_PATH_HINT=0
        shift
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        die "unknown option: $1 (run with --help for usage)"
        ;;
    esac
  done
}

main() {
  parse_args "$@"
  TMP_DIR="$(mktemp -d)"

  local target tag
  target="$(detect_target)"
  tag="$(normalize_tag "${REQUESTED_VERSION}")"

  if [[ "${FROM_SOURCE}" -eq 1 ]]; then
    install_from_source "${tag}"
  else
    local resolved_tag="${tag}"
    if [[ "${resolved_tag}" == "latest" ]]; then
      if resolved_tag="$(resolve_latest_tag)"; then
        log "resolved latest release tag: ${resolved_tag}"
      else
        log "no published GitHub Release found yet; falling back to --from-source (cargo install)"
        install_from_source "latest"
        resolved_tag=""
      fi
    fi

    if [[ -n "${resolved_tag}" ]]; then
      if ! install_from_release "${resolved_tag}" "${target}"; then
        log "prebuilt archive unavailable for ${target} (${resolved_tag}); falling back to cargo install --locked ${CRATE_NAME}"
        install_from_source "${resolved_tag}"
      fi
    fi
  fi

  local installed_bin="${INSTALL_DIR}/${BIN_NAME}"
  log "installed ${BIN_NAME} to ${installed_bin}"
  if "${installed_bin}" --version >/dev/null 2>&1; then
    log "verified: $("${installed_bin}" --version)"
  fi
  print_path_hint
}

main "$@"
