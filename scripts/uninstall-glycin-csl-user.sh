#!/usr/bin/env bash
set -euo pipefail

COMPAT_VERSION="2+"
BIN="${HOME}/.local/libexec/glycin-loaders/${COMPAT_VERSION}/glycin-csl"
CONF="${HOME}/.local/share/glycin-loaders/${COMPAT_VERSION}/conf.d/glycin-csl.conf"
MIME_XML="${HOME}/.local/share/mime/packages/chisel-csl.xml"

rm -f "${BIN}" "${CONF}" "${MIME_XML}"

if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database "${HOME}/.local/share/mime"
fi

echo "Removed user-level glycin CSL integration files."
