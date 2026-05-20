#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

COMPAT_VERSION="2+"
BIN_NAME="glycin-csl"

BIN_SRC="${REPO_ROOT}/target/release/${BIN_NAME}"
BIN_DST_DIR="${HOME}/.local/libexec/glycin-loaders/${COMPAT_VERSION}"
BIN_DST="${BIN_DST_DIR}/${BIN_NAME}"

CONF_TEMPLATE="${REPO_ROOT}/integrations/glycin/glycin-csl.conf.in"
CONF_DST_DIR="${HOME}/.local/share/glycin-loaders/${COMPAT_VERSION}/conf.d"
CONF_DST="${CONF_DST_DIR}/glycin-csl.conf"

MIME_SRC="${REPO_ROOT}/integrations/mime/chisel-csl.xml"
MIME_PKG_DIR="${HOME}/.local/share/mime/packages"
MIME_DST="${MIME_PKG_DIR}/chisel-csl.xml"

echo "[1/4] Building glycin CSL loader binary"
cargo build --manifest-path "${REPO_ROOT}/Cargo.toml" --release --bin "${BIN_NAME}" --features glycin-loader

echo "[2/4] Installing loader binary to ${BIN_DST}"
mkdir -p "${BIN_DST_DIR}"
install -m 0755 "${BIN_SRC}" "${BIN_DST}"

echo "[3/4] Installing glycin config to ${CONF_DST}"
mkdir -p "${CONF_DST_DIR}"
sed "s|@EXEC@|${BIN_DST}|g" "${CONF_TEMPLATE}" > "${CONF_DST}"

echo "[4/4] Installing MIME registration"
mkdir -p "${MIME_PKG_DIR}"
install -m 0644 "${MIME_SRC}" "${MIME_DST}"

if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database "${HOME}/.local/share/mime"
else
  echo "warning: update-mime-database not found; install shared-mime-info"
fi

echo
echo "Installed user-level glycin loader for .csl"
echo "You may need to restart glycin-using apps (e.g., Loupe) to pick up new config."
