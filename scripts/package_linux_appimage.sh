#!/usr/bin/env bash
set -euo pipefail

# Build a portable x86_64 AppImage for PRISM Archiver.
# Usage: scripts/package_linux_appimage.sh <version> <bundle_dir> <cli_bin> <out_appimage> [appimagetool_path]

VERSION="${1:?version required}"
BUNDLE_DIR="${2:?flutter linux bundle dir required}"
CLI_BIN="${3:?prism-archiver-cli binary path required}"
OUT_APPIMAGE="${4:?output AppImage path required}"
APPIMAGETOOL="${5:-appimagetool}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

APPDIR="${STAGE_DIR}/PRISM-Archiver.AppDir"
mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/lib" "${APPDIR}/usr/share/icons/hicolor/512x512/apps" "${APPDIR}/usr/share/icons/hicolor/scalable/apps"

cp -a "${BUNDLE_DIR}/." "${APPDIR}/usr/bin/"
chmod 755 "${APPDIR}/usr/bin/prism_archiver"
cp "${CLI_BIN}" "${APPDIR}/usr/bin/prism-archiver-cli"
chmod 755 "${APPDIR}/usr/bin/prism-archiver-cli"

cp "${ROOT_DIR}/assets/icon/app_icon.png" "${APPDIR}/prism-archiver.png"
cp "${ROOT_DIR}/assets/icon/app_icon.png" "${APPDIR}/.DirIcon"
cp "${ROOT_DIR}/assets/icon/app_icon.png" "${APPDIR}/usr/share/icons/hicolor/512x512/apps/prism-archiver.png"
if [ -f "${ROOT_DIR}/logo/mark.svg" ]; then
  cp "${ROOT_DIR}/logo/mark.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/prism-archiver.svg"
fi

cat > "${APPDIR}/prism-archiver.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=PRISM Archiver
Name[ko]=PRISM 압축
Comment=Next-gen lossless archiver powered by PRISM (.prism / .prsm / .zip)
Exec=prism_archiver %f
Icon=prism-archiver
Terminal=false
Categories=Utility;Archiving;
MimeType=application/x-prism-archive;application/x-prsm-stream;application/zip;
EOF

cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
export LD_LIBRARY_PATH="${HERE}/usr/bin/lib:${HERE}/usr/lib:${LD_LIBRARY_PATH:-}"
exec "${HERE}/usr/bin/prism_archiver" "$@"
EOF
chmod 755 "${APPDIR}/AppRun"

mkdir -p "$(dirname "${OUT_APPIMAGE}")"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "${APPIMAGETOOL}" "${APPDIR}" "${OUT_APPIMAGE}"
chmod 755 "${OUT_APPIMAGE}"
echo "Built AppImage (${VERSION}): ${OUT_APPIMAGE}"
