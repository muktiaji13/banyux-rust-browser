#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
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
        --help|-h)
            echo "Usage: $0 [--user | --prefix <DIR>]"
            exit 0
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

echo "==> Building release binary (banyux-rust-browser)..."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
REMAP_FLAGS="--remap-path-prefix=${HOME}=/build --remap-path-prefix=${ROOT_DIR}=/src"
if [[ "${RUSTFLAGS:-}" != *"${REMAP_FLAGS}"* ]]; then
    export RUSTFLAGS="${REMAP_FLAGS} ${RUSTFLAGS:-}"
fi
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --release -p banyux-rust-browser

BIN_SRC="${ROOT_DIR}/target/release/banyux-rust-browser"
if command -v strip >/dev/null 2>&1; then
    strip --strip-all "${BIN_SRC}" || true
fi

install -d "${BIN_DIR}" "${DATA_DIR}/applications"
install -m 0755 "${BIN_SRC}" "${BIN_DIR}/banyux-rust-browser"

for sz in 16 24 32 48 64 128 256 512; do
    ICON_DST="${DATA_DIR}/icons/hicolor/${sz}x${sz}/apps"
    install -d "${ICON_DST}"
    install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/${sz}x${sz}/apps/org.banyux.RustBrowser.png" \
        "${ICON_DST}/org.banyux.RustBrowser.png"
done
install -d "${DATA_DIR}/icons/hicolor/scalable/apps"
install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg" \
    "${DATA_DIR}/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg"

DESKTOP_DST="${DATA_DIR}/applications/org.banyux.RustBrowser.desktop"
sed \
    -e "s|^Exec=/usr/bin/banyux-rust-browser|Exec=${BIN_DIR}/banyux-rust-browser|g" \
    -e "s|^TryExec=/usr/bin/banyux-rust-browser|TryExec=${BIN_DIR}/banyux-rust-browser|g" \
    "${ROOT_DIR}/resources/desktop/org.banyux.RustBrowser.desktop" > "${DESKTOP_DST}"
chmod 0644 "${DESKTOP_DST}"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${DATA_DIR}/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "==> Installed banyux-rust-browser to ${BIN_DIR}/banyux-rust-browser"
echo "==> Desktop entry: ${DESKTOP_DST}"
