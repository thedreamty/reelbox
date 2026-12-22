#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="$(uname -m)"
APPDIR="$ROOT/target/AppDir"
DIST_DIR="$ROOT/dist"
APP_ID="io.github.thedreamty.Reelbox"

echo "==> Building Reelbox v${VERSION} (${ARCH})..."
(cd "$ROOT" && cargo build --release --bin reelbox)

echo "==> Assembling AppDir at ${APPDIR}..."
rm -rf "$APPDIR"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
  "$DIST_DIR"

cp "$ROOT/target/release/reelbox" "$APPDIR/usr/bin/reelbox"
cp "$ROOT/packaging/appimage/AppRun" "$APPDIR/AppRun"
chmod +x "$APPDIR/AppRun"

cp "$ROOT/crates/app/data/${APP_ID}.desktop.in" \
  "$APPDIR/usr/share/applications/${APP_ID}.desktop"
cp "$ROOT/crates/app/data/${APP_ID}.desktop.in" \
  "$APPDIR/${APP_ID}.desktop"
cp "$ROOT/crates/app/data/${APP_ID}.metainfo.xml" \
  "$APPDIR/usr/share/metainfo/${APP_ID}.metainfo.xml"
cp "$ROOT/crates/app/data/${APP_ID}.svg" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps/${APP_ID}.svg"
cp "$ROOT/crates/app/data/${APP_ID}.svg" \
  "$APPDIR/${APP_ID}.svg"
ln -sf "${APP_ID}.svg" "$APPDIR/.DirIcon"

OUT_IMAGE="${DIST_DIR}/Reelbox-${VERSION}-${ARCH}.AppImage"

if [ -n "${APPIMAGETOOL:-}" ] && [ -x "${APPIMAGETOOL}" ]; then
  TOOL="$APPIMAGETOOL"
elif command -v appimagetool >/dev/null 2>&1; then
  TOOL="$(command -v appimagetool)"
else
  echo "ERROR: appimagetool not found."
  echo "Install it or pass APPIMAGETOOL=/path/to/appimagetool-${ARCH}.AppImage"
  exit 1
fi

echo "==> Packaging ${OUT_IMAGE}..."
ARCH="$ARCH" "$TOOL" "$APPDIR" "$OUT_IMAGE"
chmod +x "$OUT_IMAGE"
(cd "$DIST_DIR" && sha256sum "$(basename "$OUT_IMAGE")" > "$(basename "$OUT_IMAGE").sha256")

echo "==> Done: ${OUT_IMAGE}"
