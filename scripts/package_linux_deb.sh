#!/usr/bin/env bash
set -euo pipefail

# Build a standards-compliant Debian/Ubuntu .deb package for PRISM Archiver.
# Usage: scripts/package_linux_deb.sh <version> <bundle_dir> <cli_bin> <out_deb>

VERSION="${1:?version required (e.g. 1.0.0)}"
BUNDLE_DIR="${2:?flutter linux bundle dir required}"
CLI_BIN="${3:?prism-archiver-cli binary path required}"
OUT_DEB="${4:?output .deb path required}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

mkdir -p \
  "${STAGE_DIR}/DEBIAN" \
  "${STAGE_DIR}/opt/prism-archiver" \
  "${STAGE_DIR}/usr/bin" \
  "${STAGE_DIR}/usr/share/applications" \
  "${STAGE_DIR}/usr/share/mime/packages" \
  "${STAGE_DIR}/usr/share/icons/hicolor/64x64/apps" \
  "${STAGE_DIR}/usr/share/icons/hicolor/128x128/apps" \
  "${STAGE_DIR}/usr/share/icons/hicolor/256x256/apps" \
  "${STAGE_DIR}/usr/share/icons/hicolor/512x512/apps" \
  "${STAGE_DIR}/usr/share/icons/hicolor/scalable/apps"

cp -a "${BUNDLE_DIR}/." "${STAGE_DIR}/opt/prism-archiver/"
chmod 755 "${STAGE_DIR}/opt/prism-archiver/prism_archiver"

cp "${CLI_BIN}" "${STAGE_DIR}/usr/bin/prism-archiver-cli"
chmod 755 "${STAGE_DIR}/usr/bin/prism-archiver-cli"

cat > "${STAGE_DIR}/usr/bin/prism-archiver" <<'EOF'
#!/usr/bin/env bash
exec /opt/prism-archiver/prism_archiver "$@"
EOF
chmod 755 "${STAGE_DIR}/usr/bin/prism-archiver"

cp "${ROOT_DIR}/assets/icon/app_icon.png" \
  "${STAGE_DIR}/usr/share/icons/hicolor/512x512/apps/prism-archiver.png"
if [ -f "${ROOT_DIR}/logo/mark.svg" ]; then
  cp "${ROOT_DIR}/logo/mark.svg" \
    "${STAGE_DIR}/usr/share/icons/hicolor/scalable/apps/prism-archiver.svg"
fi
if command -v python3 >/dev/null 2>&1; then
  python3 - "${ROOT_DIR}/assets/icon/app_icon.png" "${STAGE_DIR}/usr/share/icons/hicolor" <<'PYEOF' || true
import sys
from pathlib import Path
try:
    from PIL import Image
except Exception:
    sys.exit(0)
src = Image.open(sys.argv[1]).convert("RGBA")
base = Path(sys.argv[2])
for sz in (64, 128, 256):
    src.resize((sz, sz), Image.Resampling.LANCZOS).save(base / f"{sz}x{sz}" / "apps" / "prism-archiver.png", optimize=True)
PYEOF
fi

cat > "${STAGE_DIR}/usr/share/applications/prism-archiver.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=PRISM Archiver
Name[ko]=PRISM 압축
Comment=Next-gen lossless archiver powered by PRISM (.prism / .prsm / .zip)
Comment[ko]=차세대 PRISM 무손실 압축 및 풀기 프로그램 (.prism / .prsm / .zip)
Exec=/usr/bin/prism-archiver %f
Icon=prism-archiver
Terminal=false
Categories=Utility;Archiving;Compression;
MimeType=application/x-prism-archive;application/x-prsm-stream;application/zip;
StartupWMClass=prism_archiver
EOF

cat > "${STAGE_DIR}/usr/share/mime/packages/prism-archiver.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-prism-archive">
    <comment>PRISM Compressed Archive</comment>
    <comment xml:lang="ko">PRISM 압축 아카이브</comment>
    <magic priority="80">
      <match value="PRMA" type="string" offset="0"/>
    </magic>
    <glob pattern="*.prism"/>
  </mime-type>
  <mime-type type="application/x-prsm-stream">
    <comment>PRISM Lossless Stream</comment>
    <comment xml:lang="ko">PRISM 무손실 스트림</comment>
    <magic priority="80">
      <match value="PRSM" type="string" offset="0"/>
    </magic>
    <glob pattern="*.prsm"/>
  </mime-type>
</mime-info>
EOF

INSTALLED_SIZE="$(du -sk "${STAGE_DIR}/opt" "${STAGE_DIR}/usr" | awk '{s+=$1} END {print s}')"

cat > "${STAGE_DIR}/DEBIAN/control" <<EOF
Package: prism-archiver
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_SIZE}
Depends: libgtk-3-0, libglib2.0-0
Maintainer: MinaryHub <https://github.com/MinaryHub/prism-archiver>
Homepage: https://github.com/MinaryHub/prism-archiver
Description: PRISM Archiver - Cross-platform lossless compression & extraction studio
 Next-generation lossless archive manager powered by MinaryHub/PRISM (prism-codec v1.1.0).
 Supports multi-file/folder .prism archives (Solid & Independent), AES-256-GCM encryption,
 single-file .prsm streams, and standard .zip archives, plus prism-archiver-cli.
EOF

cat > "${STAGE_DIR}/DEBIAN/postinst" <<'EOF'
#!/usr/bin/env bash
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
EOF
chmod 755 "${STAGE_DIR}/DEBIAN/postinst"

mkdir -p "$(dirname "${OUT_DEB}")"
dpkg-deb --build --root-owner-group "${STAGE_DIR}" "${OUT_DEB}"
echo "Built Debian package: ${OUT_DEB}"
