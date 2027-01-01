#!/usr/bin/env python3
"""Compose store-ready app listing screenshots (EN & KO) and Google Play Feature Graphics
from live Flutter + Rust FFI raw captures.

Usage:
  python3 scripts/generate_store_screenshots.py /tmp/prism_raw_shots
"""

import base64
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageStat

ROOT = Path(__file__).resolve().parent.parent
SHOTS_DIR = ROOT / "screenshots"


SHOT_COPY = {
    "01-create-archive.png": {
        "en": (
            "Next-Gen Lossless Compression",
            "Create Solid .prism, SDK-compatible .prsm, and .zip archives with AES-256-GCM encryption",
            "PRISM ENGINE v1.1.0",
        ),
        "ko": (
            "차세대 PRISM 무손실 압축",
            "다중 파일·폴더 솔리드(.prism), SDK 호환(.prsm), 표준 .zip 및 AES-256-GCM 암호화",
            "PRISM 엔진 v1.1.0",
        ),
    },
    "02-browse-extract.png": {
        "en": (
            "Browse, Verify & Extract Selectively",
            "Inspect encrypted archives, verify per-file CRC32 + 64-bit hashes, and extract safely",
            "ZIP-SLIP PROTECTED",
        ),
        "ko": (
            "아카이브 탐색 · 무결성 검증 · 선택 풀기",
            "암호화 아카이브 열람, 파일별 CRC32·64-bit 해시 검사 및 Zip-Slip 보안 차단",
            "100% 무손실 검증",
        ),
    },
    "03-block-inspector.png": {
        "en": (
            "PRISM Block Telemetry Inspector",
            "Visualize ASTD structural transforms, CM-ARC / LZ-rANS entropy backends, and block BPB",
            "ASTD + CM-ARC TELEMETRY",
        ),
        "ko": (
            "PRISM 블록 텔레메트리 인스펙터",
            "블록별 구조 변환(ASTD), 엔트로피 백엔드(CM-ARC / LZ-rANS), BPB를 한눈에 분석",
            "실시간 블록 분석",
        ),
    },
    "04-benchmark-lab.png": {
        "en": (
            "PRISM vs ZIP Live Benchmark Lab",
            "Compare PRISM -1 / -3 / -9 against standard ZIP Deflate with 100% bit-exact verification",
            "LIVE BENCHMARK",
        ),
        "ko": (
            "PRISM vs ZIP 실시간 벤치마크 랩",
            "PRISM -1 / -3 / -9 프리셋과 표준 ZIP의 압축률·BPB·속도를 즉시 비교 검증",
            "성능 비교 실험실",
        ),
    },
    "05-version-autoupdate.png": {
        "en": (
            "Built-In Version Manager & Auto-Updater",
            "Check GitHub Releases, verify SHA-256 digests, and install OS-matched updates in one click",
            "SHA-256 VERIFIED UPDATES",
        ),
        "ko": (
            "버전관리 및 SHA-256 자동 업데이트",
            "GitHub Releases 최신 버전 확인, OS 맞춤 설치파일 다운로드 및 무결성 검증 지원",
            "원클릭 버전관리",
        ),
    },
}

PROFILES = [
    ("desktop-1920x1080", 1920, 1080, False),
    ("desktop-2880x1800", 2880, 1800, False),
    ("android-phone-1080x1920", 1080, 1920, True),
    ("android-tablet-1920x1200", 1920, 1200, False),
]


def find_chrome() -> str:
    for cand in ("/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"):
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    found = shutil.which("google-chrome") or shutil.which("chromium")
    if not found:
        raise RuntimeError("Headless Google Chrome is required for store screenshot composition.")
    return found


def b64_data_uri(path: Path) -> str:
    return "data:image/png;base64," + base64.b64encode(path.read_bytes()).decode("ascii")


def render_html_to_png(chrome: str, html: str, out_png: Path, width: int, height: int) -> None:
    out_png.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        html_path = Path(td) / "page.html"
        raw_shot = Path(td) / "out.png"
        html_path.write_text(html, encoding="utf-8")
        cmd = [
            chrome,
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--disable-dev-shm-usage",
            "--hide-scrollbars",
            "--force-device-scale-factor=1",
            f"--window-size={width},{height}",
            f"--screenshot={raw_shot}",
            f"file://{html_path}",
        ]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        im = Image.open(raw_shot).convert("RGB")
        if im.size != (width, height):
            im = im.resize((width, height), Image.Resampling.LANCZOS)
        im.save(out_png, format="PNG", optimize=True)


def compose_store_shot_html(
    *,
    raw_img_uri: str,
    icon_uri: str,
    title: str,
    subtitle: str,
    badge: str,
    width: int,
    height: int,
    is_phone: bool,
) -> str:
    if is_phone:
        pad_x = 58
        header_h = 330
        title_px = 50
        sub_px = 26
        badge_px = 20
        frame_radius = 44
        frame_border = 8
    else:
        scale = width / 1920.0
        pad_x = int(76 * scale)
        header_h = int(172 * scale)
        title_px = int(42 * scale)
        sub_px = int(21 * scale)
        badge_px = int(15 * scale)
        frame_radius = int(20 * scale)
        frame_border = max(3, int(4 * scale))

    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: {width}px; height: {height}px; overflow: hidden;
  font-family: 'Noto Sans CJK KR', 'Inter', 'Segoe UI', sans-serif;
  background: radial-gradient(circle at 18% 12%, #132852 0%, #091228 45%, #050915 100%);
  color: #F8FAFC;
}}
.wrap {{
  width: 100%; height: 100%;
  display: flex; flex-direction: column;
  padding: {'52px' if is_phone else f'{int(28 * (width/1920.0))}px'} {pad_x}px {'48px' if is_phone else f'{int(32 * (width/1920.0))}px'};
}}
.header {{
  height: {header_h}px;
  display: flex; flex-direction: column;
  justify-content: center;
  align-items: {'center' if is_phone else 'flex-start'};
  text-align: {'center' if is_phone else 'left'};
  gap: {'14px' if is_phone else f'{int(10 * (width/1920.0))}px'};
}}
.top-row {{
  display: flex; align-items: center; gap: 14px;
}}
.app-icon {{
  width: {'50px' if is_phone else f'{int(42 * (width/1920.0))}px'};
  height: {'50px' if is_phone else f'{int(42 * (width/1920.0))}px'};
  border-radius: 11px;
  box-shadow: 0 6px 20px rgba(56, 189, 248, 0.3);
}}
.badge {{
  font-size: {badge_px}px; font-weight: 700; letter-spacing: 1.6px;
  padding: {'7px 16px' if is_phone else f'{int(5*(width/1920.0))}px {int(14*(width/1920.0))}px'};
  border-radius: 999px;
  background: rgba(56, 189, 248, 0.16);
  border: 1px solid rgba(56, 189, 248, 0.45);
  color: #7DD3FC;
}}
.title {{
  font-size: {title_px}px; font-weight: 800; line-height: 1.18;
  letter-spacing: -0.5px;
  background: linear-gradient(90deg, #FFFFFF 0%, #BAE6FD 65%, #C4B5FD 100%);
  -webkit-background-clip: text; -webkit-text-fill-color: transparent;
}}
.subtitle {{
  font-size: {sub_px}px; font-weight: 500; line-height: 1.4;
  color: #CBD5E1;
  max-width: {'940px' if is_phone else '95%'};
}}
.spectrum {{
  display: flex; gap: 6px; margin-top: 2px;
}}
.spectrum span {{
  display: block; height: 4px; width: {'44px' if is_phone else f'{int(42*(width/1920.0))}px'}; border-radius: 2px;
}}
.stage {{
  flex: 1; min-height: 0;
  display: flex; align-items: center; justify-content: center;
  margin-top: {'24px' if is_phone else f'{int(14 * (width/1920.0))}px'};
}}
.frame {{
  width: 100%; height: 100%;
  border-radius: {frame_radius}px;
  border: {frame_border}px solid rgba(148, 163, 184, 0.34);
  background: #0B1120;
  overflow: hidden;
  box-shadow: 0 30px 90px rgba(0, 0, 0, 0.72), 0 0 0 1px rgba(56, 189, 248, 0.22);
  display: flex; align-items: center; justify-content: center;
}}
.frame img {{
  width: 100%; height: 100%; object-fit: cover; object-position: top center; display: block;
}}
</style>
</head>
<body>
  <div class="wrap">
    <div class="header">
      <div class="top-row">
        <img class="app-icon" src="{icon_uri}" alt="">
        <div class="badge">{badge}</div>
      </div>
      <div class="title">{title}</div>
      <div class="subtitle">{subtitle}</div>
      <div class="spectrum">
        <span style="background:#FF5470"></span>
        <span style="background:#FFB84D"></span>
        <span style="background:#34D399"></span>
        <span style="background:#38BDF8"></span>
        <span style="background:#A78BFA"></span>
      </div>
    </div>
    <div class="stage">
      <div class="frame">
        <img src="{raw_img_uri}" alt="">
      </div>
    </div>
  </div>
</body>
</html>
"""


def compose_feature_graphic_html(
    *,
    icon_uri: str,
    preview_uri: str,
    korean: bool,
) -> str:
    if korean:
        eyebrow = "MINARYHUB · 차세대 무손실 압축 프로그램"
        title = "PRISM 압축"
        tagline = "더 작게, 100% 무손실로, 안전하게."
        chips = [".prism 솔리드", "AES-256-GCM", ".prsm / .zip", "Win · Linux · Android"]
    else:
        eyebrow = "MINARYHUB · NEXT-GEN LOSSLESS ARCHIVER"
        title = "PRISM Archiver"
        tagline = "Smaller Archives. 100% Bit-Exact. Encrypted."
        chips = [".prism Solid", "AES-256-GCM", ".prsm / .zip", "Win · Linux · Android"]

    chips_html = "".join(f'<span class="chip">{c}</span>' for c in chips)
    return f"""<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
html, body {{
  width: 1024px; height: 500px; overflow: hidden;
  font-family: 'Noto Sans CJK KR', 'Inter', 'Segoe UI', sans-serif;
  background: radial-gradient(circle at 22% 30%, #152C5B 0%, #0A1329 52%, #050914 100%);
  color: #F8FAFC;
}}
.container {{
  width: 1024px; height: 500px;
  display: flex; align-items: center; justify-content: space-between;
  padding: 42px 46px; gap: 34px; position: relative;
}}
.glow {{
  position: absolute; right: -60px; top: -80px; width: 520px; height: 520px;
  background: radial-gradient(circle, rgba(56,189,248,0.22) 0%, rgba(167,139,250,0.08) 45%, transparent 70%);
  pointer-events: none;
}}
.left {{
  width: 510px; display: flex; flex-direction: column; gap: 16px; z-index: 2;
}}
.brand-row {{
  display: flex; align-items: center; gap: 18px;
}}
.icon {{
  width: 94px; height: 94px; border-radius: 22px;
  box-shadow: 0 14px 36px rgba(56, 189, 248, 0.35);
}}
.eyebrow {{
  font-size: 13px; font-weight: 700; letter-spacing: 1.5px; color: #7DD3FC;
}}
.title {{
  font-size: 48px; font-weight: 900; line-height: 1.1; margin-top: 4px;
  background: linear-gradient(90deg, #FFFFFF 0%, #BAE6FD 65%, #A78BFA 100%);
  -webkit-background-clip: text; -webkit-text-fill-color: transparent;
}}
.tagline {{
  font-size: 22px; font-weight: 600; color: #E2E8F0; line-height: 1.35;
}}
.spectrum {{
  display: flex; gap: 6px;
}}
.spectrum span {{
  width: 52px; height: 5px; border-radius: 3px;
}}
.chips {{
  display: flex; flex-wrap: wrap; gap: 8px; margin-top: 4px;
}}
.chip {{
  font-size: 13px; font-weight: 700; color: #E0F2FE;
  padding: 6px 12px; border-radius: 999px;
  background: rgba(15, 23, 42, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.42);
}}
.right {{
  width: 410px; height: 396px; z-index: 2;
  border-radius: 18px; overflow: hidden;
  border: 3px solid rgba(148, 163, 184, 0.35);
  box-shadow: 0 24px 70px rgba(0, 0, 0, 0.72), 0 0 0 1px rgba(56, 189, 248, 0.25);
  transform: perspective(1000px) rotateY(-6deg) rotateX(2deg);
}}
.right img {{
  width: 100%; height: 100%; object-fit: cover; object-position: top left; display: block;
}}
</style>
</head>
<body>
  <div class="container">
    <div class="glow"></div>
    <div class="left">
      <div class="brand-row">
        <img class="icon" src="{icon_uri}" alt="">
        <div>
          <div class="eyebrow">{eyebrow}</div>
          <div class="title">{title}</div>
        </div>
      </div>
      <div class="spectrum">
        <span style="background:#FF5470"></span>
        <span style="background:#FFB84D"></span>
        <span style="background:#34D399"></span>
        <span style="background:#38BDF8"></span>
        <span style="background:#A78BFA"></span>
      </div>
      <div class="tagline">{tagline}</div>
      <div class="chips">{chips_html}</div>
    </div>
    <div class="right">
      <img src="{preview_uri}" alt="">
    </div>
  </div>
</body>
</html>
"""


def verify_png(path: Path, expected_w: int, expected_h: int) -> None:
    im = Image.open(path)
    assert im.size == (expected_w, expected_h), f"{path}: expected {(expected_w, expected_h)}, got {im.size}"
    stat = ImageStat.Stat(im.convert("RGB"))
    mean_std = statistics.mean(stat.stddev)
    assert mean_std > 12.0, f"{path}: image appears blank or flat (stddev={mean_std:.2f})"


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: generate_store_screenshots.py <raw_captures_dir>", file=sys.stderr)
        return 1

    raw_root = Path(sys.argv[1])
    if not raw_root.is_dir():
        print(f"Raw capture dir not found: {raw_root}", file=sys.stderr)
        return 1

    chrome = find_chrome()
    icon_uri = b64_data_uri(ROOT / "assets" / "icon" / "app_icon.png")

    total = 0
    for lang in ("en", "ko"):
        lang_subdir = Path("ko") if lang == "ko" else Path(".")
        for prof_name, w, h, is_phone in PROFILES:
            for fname, copy_map in SHOT_COPY.items():
                raw_path = raw_root / lang_subdir / prof_name / fname
                if not raw_path.is_file():
                    raise FileNotFoundError(f"Missing raw capture: {raw_path}")
                title, subtitle, badge = copy_map[lang]
                html = compose_store_shot_html(
                    raw_img_uri=b64_data_uri(raw_path),
                    icon_uri=icon_uri,
                    title=title,
                    subtitle=subtitle,
                    badge=badge,
                    width=w,
                    height=h,
                    is_phone=is_phone,
                )
                out_path = SHOTS_DIR / lang_subdir / prof_name / fname
                render_html_to_png(chrome, html, out_path, w, h)
                verify_png(out_path, w, h)
                total += 1
                print(f"OK [{w}x{h}] {out_path.relative_to(ROOT)}")

        # Feature graphic (1024x500) using real live Benchmark/Inspector capture
        preview_src = raw_root / lang_subdir / "desktop-1920x1080" / "03-block-inspector.png"
        fg_html = compose_feature_graphic_html(
            icon_uri=icon_uri,
            preview_uri=b64_data_uri(preview_src),
            korean=(lang == "ko"),
        )
        fg_out = SHOTS_DIR / lang_subdir / "play-feature-graphic-1024x500.png"
        render_html_to_png(chrome, fg_html, fg_out, 1024, 500)
        verify_png(fg_out, 1024, 500)
        total += 1
        print(f"OK [1024x500] {fg_out.relative_to(ROOT)}")

    print(f"All {total} store screenshots & feature graphics generated and verified!")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
