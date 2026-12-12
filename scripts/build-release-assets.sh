#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${1:-${PKG_VERSION:-$(awk -F'"' '/^version = / { print $2; exit }' "${ROOT_DIR}/Cargo.toml")}}"
OUT_DIR="${2:-${ROOT_DIR}/dist}"
ARCH="${DEB_ARCH:-amd64}"
PKG_NAME="banyux-rust-browser"

mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
REMAP_FLAGS="--remap-path-prefix=${HOME}=/build --remap-path-prefix=${ROOT_DIR}=/src"
if [[ "${RUSTFLAGS:-}" != *"${REMAP_FLAGS}"* ]]; then
    export RUSTFLAGS="${REMAP_FLAGS} ${RUSTFLAGS:-}"
fi

PKG_VERSION="${VERSION}" OUT_DIR="${OUT_DIR}" bash "${ROOT_DIR}/scripts/build-deb.sh"

BIN_SRC="${ROOT_DIR}/target/release/${PKG_NAME}"
TAR_STAGE="$(mktemp -d)"
PKG_ROOT="${TAR_STAGE}/${PKG_NAME}-${VERSION}-linux-x86_64"
trap 'rm -rf "${TAR_STAGE}"' EXIT

mkdir -p \
    "${PKG_ROOT}/usr/bin" \
    "${PKG_ROOT}/usr/share/applications" \
    "${PKG_ROOT}/usr/share/doc/${PKG_NAME}" \
    "${PKG_ROOT}/scripts"

install -m 0755 "${BIN_SRC}" "${PKG_ROOT}/usr/bin/${PKG_NAME}"
install -m 0644 "${ROOT_DIR}/resources/desktop/org.banyux.RustBrowser.desktop" \
    "${PKG_ROOT}/usr/share/applications/org.banyux.RustBrowser.desktop"
install -m 0644 "${ROOT_DIR}/LICENSE" "${PKG_ROOT}/LICENSE"
install -m 0644 "${ROOT_DIR}/LICENSE" "${PKG_ROOT}/usr/share/doc/${PKG_NAME}/copyright"
install -m 0644 "${ROOT_DIR}/README.md" "${PKG_ROOT}/README.md"
install -m 0755 "${ROOT_DIR}/scripts/install.sh" "${PKG_ROOT}/scripts/install.sh"
install -m 0755 "${ROOT_DIR}/scripts/uninstall.sh" "${PKG_ROOT}/scripts/uninstall.sh"

for sz in 16 24 32 48 64 128 256 512; do
    ICON_DIR="${PKG_ROOT}/usr/share/icons/hicolor/${sz}x${sz}/apps"
    mkdir -p "${ICON_DIR}"
    install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/${sz}x${sz}/apps/org.banyux.RustBrowser.png" \
        "${ICON_DIR}/org.banyux.RustBrowser.png"
done
mkdir -p "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps"
install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg" \
    "${PKG_ROOT}/usr/share/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg"

TAR_PATH="${OUT_DIR}/${PKG_NAME}-${VERSION}-linux-x86_64.tar.gz"
tar --owner=0 --group=0 --numeric-owner -C "${TAR_STAGE}" -czf "${TAR_PATH}" "${PKG_NAME}-${VERSION}-linux-x86_64"

(
    cd "${OUT_DIR}"
    rm -f SHA256SUMS
    sha256sum "${PKG_NAME}_${VERSION}_${ARCH}.deb" "${PKG_NAME}-${VERSION}-linux-x86_64.tar.gz" > SHA256SUMS
)

echo "==> Release assets ready in ${OUT_DIR}:"
ls -lh "${OUT_DIR}/${PKG_NAME}_${VERSION}_${ARCH}.deb" "${TAR_PATH}" "${OUT_DIR}/SHA256SUMS"
