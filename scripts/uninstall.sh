#!/usr/bin/env bash
set -euo pipefail

MODE="system"
PREFIX="/usr/local"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --user)
            MODE="user"
            PREFIX="${HOME}/.local"
            shift
            ;;
        --prefix)
            PREFIX="$2"
            shift 2
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

BIN_DIR="${PREFIX}/bin"
DATA_DIR="${PREFIX}/share"
if [[ "${MODE}" == "user" && -n "${XDG_DATA_HOME:-}" ]]; then
    DATA_DIR="${XDG_DATA_HOME}"
fi

rm -f "${BIN_DIR}/banyux-rust-browser"
rm -f "${DATA_DIR}/applications/org.banyux.RustBrowser.desktop"
rm -f "${DATA_DIR}/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg"
for sz in 16 24 32 48 64 128 256 512; do
    rm -f "${DATA_DIR}/icons/hicolor/${sz}x${sz}/apps/org.banyux.RustBrowser.png"
done

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${DATA_DIR}/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "==> Uninstalled banyux-rust-browser from ${PREFIX}"
