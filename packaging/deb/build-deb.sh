#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_NAME="aios-pkg"
VERSION="$(awk -F\" '/^version =/ {print $2; exit}' "$ROOT/Cargo.toml")"
DEB_REV="${DEB_REV:-1}"
PKG_VERSION="${VERSION}-${DEB_REV}"
ARCH="amd64"

OUT_DIR="$ROOT/packaging/deb/out"
BUILD_DIR="$ROOT/packaging/deb/build/${PKG_NAME}_${PKG_VERSION}_${ARCH}"

rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR/DEBIAN" \
         "$BUILD_DIR/usr/bin" \
         "$BUILD_DIR/usr/share/applications" \
         "$OUT_DIR"

cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"

install -m 0755 "$ROOT/target/release/aios-pkg" "$BUILD_DIR/usr/bin/aios-pkg"
install -m 0644 "$ROOT/packaging/deb/aios-pkg.desktop" \
  "$BUILD_DIR/usr/share/applications/aios-pkg.desktop"
install -m 0755 "$ROOT/packaging/deb/postinst" "$BUILD_DIR/DEBIAN/postinst"
install -m 0755 "$ROOT/packaging/deb/postrm" "$BUILD_DIR/DEBIAN/postrm"

cat > "$BUILD_DIR/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${PKG_VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: sudo, apt, dpkg
Maintainer: AIOS <aios@localhost>
Description: AIOS TUI package installer
 A terminal-based installer for apt packages and local .deb files.
EOF

dpkg-deb --build --root-owner-group "$BUILD_DIR" "$OUT_DIR/${PKG_NAME}_${PKG_VERSION}_${ARCH}.deb"
echo "Built: $OUT_DIR/${PKG_NAME}_${PKG_VERSION}_${ARCH}.deb"
