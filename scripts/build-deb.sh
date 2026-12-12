#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${PKG_VERSION:-$(awk -F'"' '/^version = / { print $2; exit }' "${ROOT_DIR}/Cargo.toml")}"
ARCH="${DEB_ARCH:-amd64}"
PKG_NAME="banyux-rust-browser"
OUT_DIR="${OUT_DIR:-${ROOT_DIR}/dist}"
mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"
STAGE="${OUT_DIR}/deb-stage-${PKG_NAME}_${VERSION}_${ARCH}"
DEB_PATH="${OUT_DIR}/${PKG_NAME}_${VERSION}_${ARCH}.deb"

rm -rf "${STAGE}"
mkdir -p "${STAGE}/DEBIAN" "${STAGE}/usr/bin" "${STAGE}/usr/share/applications" "${STAGE}/usr/share/doc/${PKG_NAME}"

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
REMAP_FLAGS="--remap-path-prefix=${HOME}=/build --remap-path-prefix=${ROOT_DIR}=/src"
if [[ "${RUSTFLAGS:-}" != *"${REMAP_FLAGS}"* ]]; then
    export RUSTFLAGS="${REMAP_FLAGS} ${RUSTFLAGS:-}"
fi
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --release -p "${PKG_NAME}"

BIN_SRC="${ROOT_DIR}/target/release/${PKG_NAME}"
if command -v strip >/dev/null 2>&1; then
    strip --strip-all "${BIN_SRC}"
fi

# Verify no /home/ build paths leak into shipped binary
if grep -a '/home/' "${BIN_SRC}" >/dev/null 2>&1; then
    echo "ERROR: leaked /home/ path found in stripped binary ${BIN_SRC}" >&2
    exit 1
fi

install -m 0755 "${BIN_SRC}" "${STAGE}/usr/bin/${PKG_NAME}"
install -m 0644 "${ROOT_DIR}/resources/desktop/org.banyux.RustBrowser.desktop" \
    "${STAGE}/usr/share/applications/org.banyux.RustBrowser.desktop"
install -m 0644 "${ROOT_DIR}/LICENSE" \
    "${STAGE}/usr/share/doc/${PKG_NAME}/copyright"

for sz in 16 24 32 48 64 128 256 512; do
    ICON_DIR="${STAGE}/usr/share/icons/hicolor/${sz}x${sz}/apps"
    mkdir -p "${ICON_DIR}"
    install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/${sz}x${sz}/apps/org.banyux.RustBrowser.png" \
        "${ICON_DIR}/org.banyux.RustBrowser.png"
done
mkdir -p "${STAGE}/usr/share/icons/hicolor/scalable/apps"
install -m 0644 "${ROOT_DIR}/resources/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg" \
    "${STAGE}/usr/share/icons/hicolor/scalable/apps/org.banyux.RustBrowser.svg"

INSTALLED_KB="$(du -sk "${STAGE}/usr" | awk '{print $1}')"

cat > "${STAGE}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: web
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_KB}
Maintainer: Mukutist <banyux-dev@mukutist.my.id>
Depends: libgtk-4-1 (>= 4.10), libwebkitgtk-6.0-4 (>= 2.40), libsqlite3-0
Homepage: https://github.com/muktiaji13/banyux-rust-browser
Description: Lightweight native Rust and WebKitGTK web browser (Beta)
 BANYUX Rust Browser (Beta) is a lightweight native Linux web browser
 written in Rust using GTK4 and WebKitGTK 6.0 with Firefox-inspired chrome,
 profile isolation, HTTPS-First mode, and built-in tracker filtering.
EOF

rm -f "${DEB_PATH}"
if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --root-owner-group --build "${STAGE}" "${DEB_PATH}"
else
    WORK_AR="${OUT_DIR}/deb-ar-$$"
    rm -rf "${WORK_AR}"
    mkdir -p "${WORK_AR}"
    printf '2.0\n' > "${WORK_AR}/debian-binary"
    tar --owner=0 --group=0 --numeric-owner -C "${STAGE}/DEBIAN" -czf "${WORK_AR}/control.tar.gz" .
    tar --owner=0 --group=0 --numeric-owner -C "${STAGE}" --exclude='./DEBIAN' -cJf "${WORK_AR}/data.tar.xz" .
    (cd "${WORK_AR}" && ar rcs "${DEB_PATH}" debian-binary control.tar.gz data.tar.xz)
    rm -rf "${WORK_AR}"
fi

rm -rf "${STAGE}"
echo "==> Built Debian package: ${DEB_PATH}"
ls -lh "${DEB_PATH}"
