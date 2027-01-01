#!/usr/bin/env python3
"""Generate vector master logos (SVG) and crisp multi-platform raster icons
for PRISM Archiver (Flutter, Windows ICO, Linux hicolor PNG/SVG, Android Adaptive
& Legacy mipmaps, Google Play 512x512 opaque PNG, and brand lockups).

Uses headless Google Chrome for crisp SVG rendering + Pillow LANCZOS supersampling.
"""

import math
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent


def build_mark_svg(*, rounded: bool = True, size: int = 1024) -> str:
    """Master 1024x1024 PRISM Archiver app icon SVG.
    - rounded=True: squircle rx=224 with transparent outer corners (Desktop/Web/Brand).
    - rounded=False: full-bleed opaque square (Google Play Store 512x512 icon spec).
    """
    clip_rx = 224 if rounded else 0
    clip_block = (
        f'<clipPath id="badgeClip"><rect x="0" y="0" width="1024" height="1024" rx="{clip_rx}" ry="{clip_rx}"/></clipPath>'
        if rounded
        else '<clipPath id="badgeClip"><rect x="0" y="0" width="1024" height="1024"/></clipPath>'
    )
    rim_stroke = (
        f'<rect x="10" y="10" width="1004" height="1004" rx="{max(0, clip_rx - 8)}" ry="{max(0, clip_rx - 8)}" '
        'fill="none" stroke="url(#rimGrad)" stroke-width="10" opacity="0.65"/>'
        if rounded
        else '<rect x="6" y="6" width="1012" height="1012" fill="none" stroke="url(#rimGrad)" stroke-width="8" opacity="0.35"/>'
    )
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 1024 1024">
  <defs>
    {clip_block}
    <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#070D1F"/>
      <stop offset="52%" stop-color="#0D1935"/>
      <stop offset="100%" stop-color="#102042"/>
    </linearGradient>
    <radialGradient id="ambientGlow" cx="50%" cy="46%" r="52%">
      <stop offset="0%" stop-color="#38BDF8" stop-opacity="0.28"/>
      <stop offset="55%" stop-color="#6366F1" stop-opacity="0.12"/>
      <stop offset="100%" stop-color="#070D1F" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="rimGrad" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#7DD3FC"/>
      <stop offset="50%" stop-color="#818CF8"/>
      <stop offset="100%" stop-color="#38BDF8" stop-opacity="0.35"/>
    </linearGradient>
    <linearGradient id="beamIn" x1="0%" y1="50%" x2="100%" y2="50%">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.15"/>
      <stop offset="55%" stop-color="#E0F2FE" stop-opacity="0.92"/>
      <stop offset="100%" stop-color="#FFFFFF" stop-opacity="1"/>
    </linearGradient>
    <linearGradient id="facetLeft" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#E0F2FE" stop-opacity="0.95"/>
      <stop offset="45%" stop-color="#38BDF8" stop-opacity="0.88"/>
      <stop offset="100%" stop-color="#0284C7" stop-opacity="0.92"/>
    </linearGradient>
    <linearGradient id="facetRight" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#A5B4FC" stop-opacity="0.92"/>
      <stop offset="50%" stop-color="#6366F1" stop-opacity="0.88"/>
      <stop offset="100%" stop-color="#312E81" stop-opacity="0.96"/>
    </linearGradient>
    <linearGradient id="facetBase" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#0EA5E9" stop-opacity="0.9"/>
      <stop offset="50%" stop-color="#38BDF8" stop-opacity="0.72"/>
      <stop offset="100%" stop-color="#7C3AED" stop-opacity="0.9"/>
    </linearGradient>
    <linearGradient id="glassEdge" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#FFFFFF"/>
      <stop offset="50%" stop-color="#BAE6FD"/>
      <stop offset="100%" stop-color="#C4B5FD"/>
    </linearGradient>
    <linearGradient id="ray1" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="#FF5470"/><stop offset="100%" stop-color="#FF5470" stop-opacity="0.55"/></linearGradient>
    <linearGradient id="ray2" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="#FFB84D"/><stop offset="100%" stop-color="#FFB84D" stop-opacity="0.55"/></linearGradient>
    <linearGradient id="ray3" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="#34D399"/><stop offset="100%" stop-color="#34D399" stop-opacity="0.55"/></linearGradient>
    <linearGradient id="ray4" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="#38BDF8"/><stop offset="100%" stop-color="#38BDF8" stop-opacity="0.55"/></linearGradient>
    <linearGradient id="ray5" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="#A78BFA"/><stop offset="100%" stop-color="#A78BFA" stop-opacity="0.55"/></linearGradient>
    <filter id="softGlow" x="-25%" y="-25%" width="150%" height="150%">
      <feGaussianBlur stdDeviation="12" result="blur"/>
      <feMerge><feMergeNode in="blur"/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>
    <filter id="dropShadow" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="18" stdDeviation="20" flood-color="#020617" flood-opacity="0.65"/>
    </filter>
  </defs>

  <g clip-path="url(#badgeClip)">
    <!-- Deep obsidian-midnight gradient backdrop -->
    <rect width="1024" height="1024" fill="url(#bgGrad)"/>
    <rect width="1024" height="1024" fill="url(#ambientGlow)"/>

    <!-- Subtle geometric archival grid -->
    <g stroke="#38BDF8" stroke-opacity="0.06" stroke-width="2">
      <line x1="0" y1="256" x2="1024" y2="256"/>
      <line x1="0" y1="512" x2="1024" y2="512"/>
      <line x1="0" y1="768" x2="1024" y2="768"/>
      <line x1="256" y1="0" x2="256" y2="1024"/>
      <line x1="512" y1="0" x2="512" y2="1024"/>
      <line x1="768" y1="0" x2="768" y2="1024"/>
    </g>

    <!-- Incoming white light beam from left -->
    <g filter="url(#softGlow)">
      <polygon points="0,582 372,462 392,500 0,636" fill="url(#beamIn)"/>
    </g>

    <!-- 5 vibrant refracted spectral rays exiting right prism face -->
    <g filter="url(#softGlow)">
      <polygon points="616,422 1024,330 1024,386 632,456" fill="url(#ray1)"/>
      <polygon points="632,456 1024,412 1024,468 648,490" fill="url(#ray2)"/>
      <polygon points="648,490 1024,496 1024,552 664,524" fill="url(#ray3)"/>
      <polygon points="664,524 1024,580 1024,636 680,558" fill="url(#ray4)"/>
      <polygon points="680,558 1024,664 1024,720 696,592" fill="url(#ray5)"/>
    </g>

    <!-- 3D Faceted Glass Prism with internal compression chevron -->
    <g filter="url(#dropShadow)">
      <!-- Left crystal face -->
      <polygon points="512,162 204,782 512,664" fill="url(#facetLeft)"/>
      <!-- Right crystal face -->
      <polygon points="512,162 820,782 512,664" fill="url(#facetRight)"/>
      <!-- Bottom refractive base facet -->
      <polygon points="204,782 512,664 820,782" fill="url(#facetBase)"/>

      <!-- Internal glass dispersion highlight -->
      <polygon points="512,196 368,510 512,458" fill="#FFFFFF" opacity="0.22"/>
      <polygon points="512,196 656,510 512,458" fill="#E0E7FF" opacity="0.14"/>

      <!-- Minimal archival compression chevron (stacked layers converging inward) -->
      <g fill="none" stroke="#FFFFFF" stroke-linecap="round" stroke-linejoin="round" opacity="0.92">
        <path d="M446,472 L512,522 L578,472" stroke-width="20"/>
        <path d="M462,556 L512,596 L562,556" stroke-width="18" opacity="0.82"/>
      </g>

      <!-- Crisp prismatic specular outer & ridge edges -->
      <polygon points="512,162 204,782 820,782" fill="none" stroke="url(#glassEdge)" stroke-width="14" stroke-linejoin="round"/>
      <line x1="512" y1="162" x2="512" y2="664" stroke="#FFFFFF" stroke-width="7" stroke-opacity="0.72"/>
      <line x1="204" y1="782" x2="512" y2="664" stroke="#BAE6FD" stroke-width="6" stroke-opacity="0.58"/>
      <line x1="820" y1="782" x2="512" y2="664" stroke="#DDD6FE" stroke-width="6" stroke-opacity="0.58"/>

      <!-- Top apex specular glint -->
      <circle cx="512" cy="166" r="14" fill="#FFFFFF" opacity="0.95"/>
    </g>

    {rim_stroke}
  </g>
</svg>
"""


def build_foreground_svg() -> str:
    """432x432 Android Adaptive Icon Foreground SVG.
    Keeps prism & rays cleanly inside the central 66/108 (~264px) safe zone.
    """
    return """<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="432" height="432" viewBox="0 0 432 432">
  <defs>
    <linearGradient id="beamIn" x1="0%" y1="50%" x2="100%" y2="50%">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.05"/>
      <stop offset="55%" stop-color="#E0F2FE" stop-opacity="0.95"/>
      <stop offset="100%" stop-color="#FFFFFF" stop-opacity="1"/>
    </linearGradient>
    <linearGradient id="facetLeft" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#E0F2FE"/>
      <stop offset="48%" stop-color="#38BDF8"/>
      <stop offset="100%" stop-color="#0284C7"/>
    </linearGradient>
    <linearGradient id="facetRight" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#A5B4FC"/>
      <stop offset="52%" stop-color="#6366F1"/>
      <stop offset="100%" stop-color="#312E81"/>
    </linearGradient>
    <linearGradient id="facetBase" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#0EA5E9"/>
      <stop offset="50%" stop-color="#38BDF8"/>
      <stop offset="100%" stop-color="#7C3AED"/>
    </linearGradient>
    <linearGradient id="glassEdge" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#FFFFFF"/>
      <stop offset="50%" stop-color="#BAE6FD"/>
      <stop offset="100%" stop-color="#C4B5FD"/>
    </linearGradient>
    <filter id="fgGlow" x="-25%" y="-25%" width="150%" height="150%">
      <feGaussianBlur stdDeviation="4" result="blur"/>
      <feMerge><feMergeNode in="blur"/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>
  </defs>

  <!-- Centered inside 66/108 adaptive safe zone (x: 84..348, y: 84..348) -->
  <g transform="translate(216 216) scale(0.285) translate(-512 -500)">
    <g filter="url(#fgGlow)">
      <polygon points="40,575 372,462 392,500 40,625" fill="url(#beamIn)"/>
      <polygon points="616,422 984,344 984,394 632,456" fill="#FF5470"/>
      <polygon points="632,456 984,422 984,472 648,490" fill="#FFB84D"/>
      <polygon points="648,490 984,500 984,550 664,524" fill="#34D399"/>
      <polygon points="664,524 984,578 984,628 680,558" fill="#38BDF8"/>
      <polygon points="680,558 984,656 984,706 696,592" fill="#A78BFA"/>
    </g>
    <polygon points="512,162 204,782 512,664" fill="url(#facetLeft)"/>
    <polygon points="512,162 820,782 512,664" fill="url(#facetRight)"/>
    <polygon points="204,782 512,664 820,782" fill="url(#facetBase)"/>
    <polygon points="512,196 368,510 512,458" fill="#FFFFFF" opacity="0.22"/>
    <g fill="none" stroke="#FFFFFF" stroke-linecap="round" stroke-linejoin="round" opacity="0.94">
      <path d="M446,472 L512,522 L578,472" stroke-width="22"/>
      <path d="M462,556 L512,596 L562,556" stroke-width="20" opacity="0.82"/>
    </g>
    <polygon points="512,162 204,782 820,782" fill="none" stroke="url(#glassEdge)" stroke-width="16" stroke-linejoin="round"/>
    <line x1="512" y1="162" x2="512" y2="664" stroke="#FFFFFF" stroke-width="8" stroke-opacity="0.75"/>
    <circle cx="512" cy="166" r="15" fill="#FFFFFF"/>
  </g>
</svg>
"""


def build_lockup_svg(*, dark: bool, transparent: bool) -> str:
    """Horizontal 1280x360 brand lockup SVG (dark/light, opaque/transparent)."""
    bg_rect = ""
    if not transparent:
        bg_fill = "#070D1F" if dark else "#F8FAFC"
        bg_rect = f'<rect width="1280" height="360" rx="28" fill="{bg_fill}"/>'
    title_color = "#F8FAFC" if dark else "#0F172A"
    sub_color = "#94A3B8" if dark else "#475569"
    accent_color = "#38BDF8" if dark else "#0284C7"

    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="360" viewBox="0 0 1280 360">
  <defs>
    <linearGradient id="bgBadge" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#070D1F"/>
      <stop offset="100%" stop-color="#102042"/>
    </linearGradient>
    <linearGradient id="fL" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#E0F2FE"/>
      <stop offset="50%" stop-color="#38BDF8"/>
      <stop offset="100%" stop-color="#0284C7"/>
    </linearGradient>
    <linearGradient id="fR" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#A5B4FC"/>
      <stop offset="50%" stop-color="#6366F1"/>
      <stop offset="100%" stop-color="#312E81"/>
    </linearGradient>
    <linearGradient id="fB" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#0EA5E9"/>
      <stop offset="100%" stop-color="#7C3AED"/>
    </linearGradient>
    <linearGradient id="wordGrad" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="{accent_color}"/>
      <stop offset="55%" stop-color="#818CF8"/>
      <stop offset="100%" stop-color="#34D399"/>
    </linearGradient>
  </defs>
  {bg_rect}

  <!-- Icon Badge -->
  <g transform="translate(56, 48)">
    <rect width="264" height="264" rx="58" fill="url(#bgBadge)" stroke="#38BDF8" stroke-opacity="0.45" stroke-width="4"/>
    <g transform="scale(0.2578)">
      <polygon points="0,582 372,462 392,500 0,636" fill="#E0F2FE" opacity="0.9"/>
      <polygon points="616,422 1024,330 1024,386 632,456" fill="#FF5470"/>
      <polygon points="632,456 1024,412 1024,468 648,490" fill="#FFB84D"/>
      <polygon points="648,490 1024,496 1024,552 664,524" fill="#34D399"/>
      <polygon points="664,524 1024,580 1024,636 680,558" fill="#38BDF8"/>
      <polygon points="680,558 1024,664 1024,720 696,592" fill="#A78BFA"/>
      <polygon points="512,162 204,782 512,664" fill="url(#fL)"/>
      <polygon points="512,162 820,782 512,664" fill="url(#fR)"/>
      <polygon points="204,782 512,664 820,782" fill="url(#fB)"/>
      <path d="M446,472 L512,522 L578,472" fill="none" stroke="#FFFFFF" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M462,556 L512,596 L562,556" fill="none" stroke="#FFFFFF" stroke-width="18" stroke-linecap="round" stroke-linejoin="round" opacity="0.85"/>
      <polygon points="512,162 204,782 820,782" fill="none" stroke="#E0F2FE" stroke-width="14" stroke-linejoin="round"/>
    </g>
  </g>

  <!-- Wordmark -->
  <text x="366" y="176" font-family="'Noto Sans CJK KR', 'Inter', 'Segoe UI', sans-serif" font-size="108" font-weight="800" letter-spacing="-2">
    <tspan fill="url(#wordGrad)">PRISM</tspan>
    <tspan fill="{title_color}" dx="18" font-weight="700">Archiver</tspan>
  </text>
  <!-- Spectral underline bar -->
  <g transform="translate(368, 208)">
    <rect x="0" y="0" width="90" height="6" rx="3" fill="#FF5470"/>
    <rect x="98" y="0" width="90" height="6" rx="3" fill="#FFB84D"/>
    <rect x="196" y="0" width="90" height="6" rx="3" fill="#34D399"/>
    <rect x="294" y="0" width="90" height="6" rx="3" fill="#38BDF8"/>
    <rect x="392" y="0" width="90" height="6" rx="3" fill="#A78BFA"/>
  </g>
  <text x="368" y="266" font-family="'Noto Sans CJK KR', 'Inter', 'Segoe UI', sans-serif" font-size="24" font-weight="600" letter-spacing="2.2" fill="{sub_color}">
    LOSSLESS COMPRESSION STUDIO · .prism / .prsm / .zip
  </text>
</svg>
"""


def find_chrome() -> str | None:
    for cand in ("/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"):
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return shutil.which("google-chrome") or shutil.which("chromium")


def render_svg_chrome(chrome: str, svg_path: Path, out_png: Path, width: int, height: int, opaque_bg: str | None = None) -> None:
    """Render an SVG cleanly via headless Google Chrome at exact dimensions."""
    out_png.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        html_path = Path(td) / "render.html"
        svg_text = svg_path.read_text(encoding="utf-8")
        bg_css = opaque_bg if opaque_bg else "transparent"
        html_path.write_text(
            f"""<!doctype html>
<html><head><meta charset="utf-8"><style>
html, body {{ margin:0; padding:0; width:{width}px; height:{height}px; overflow:hidden; background:{bg_css}; }}
svg {{ display:block; width:{width}px; height:{height}px; }}
</style></head><body>{svg_text}</body></html>""",
            encoding="utf-8",
        )
        raw_shot = Path(td) / "shot.png"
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
        ]
        if not opaque_bg:
            cmd.append("--default-background-color=00000000")
        cmd.append(f"file://{html_path}")
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        img = Image.open(raw_shot)
        if img.size != (width, height):
            img = img.resize((width, height), Image.Resampling.LANCZOS)
        if opaque_bg:
            img = img.convert("RGB")
        else:
            img = img.convert("RGBA")
        img.save(out_png, format="PNG", optimize=True)


def make_circular_icon(src_img: Image.Image, size: int) -> Image.Image:
    """Create a smooth circular-masked icon for Android ic_launcher_round.png."""
    ss = size * 4
    base = src_img.convert("RGBA").resize((ss, ss), Image.Resampling.LANCZOS)
    mask = Image.new("L", (ss, ss), 0)
    draw = ImageDraw.Draw(mask)
    draw.ellipse((0, 0, ss - 1, ss - 1), fill=255)
    out = Image.new("RGBA", (ss, ss), (0, 0, 0, 0))
    out.paste(base, (0, 0), mask)
    return out.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    logo_dir = ROOT / "logo"
    logo_png_dir = logo_dir / "png"
    logo_dir.mkdir(parents=True, exist_ok=True)
    logo_png_dir.mkdir(parents=True, exist_ok=True)

    # 1. Write vector master SVGs
    svgs = {
        logo_dir / "mark.svg": build_mark_svg(rounded=True, size=1024),
        logo_dir / "mark-playstore.svg": build_mark_svg(rounded=False, size=1024),
        logo_dir / "mark-foreground.svg": build_foreground_svg(),
        logo_dir / "logo-dark.svg": build_lockup_svg(dark=True, transparent=False),
        logo_dir / "logo-dark-transparent.svg": build_lockup_svg(dark=True, transparent=True),
        logo_dir / "logo-light.svg": build_lockup_svg(dark=False, transparent=False),
        logo_dir / "logo-light-transparent.svg": build_lockup_svg(dark=False, transparent=True),
    }
    for path, content in svgs.items():
        path.write_text(content, encoding="utf-8")
        print(f"Wrote SVG: {path.relative_to(ROOT)}")

    chrome = find_chrome()
    if not chrome:
        raise RuntimeError("Headless Google Chrome/Chromium is required to rasterize master SVGs.")

    # 2. Render master high-res PNGs via Chrome (supersampled 2048 -> downsampled cleanly)
    tmp_dir = Path(tempfile.mkdtemp(prefix="prism_icon_render_"))
    try:
        mark_2048 = tmp_dir / "mark_2048.png"
        play_2048 = tmp_dir / "play_2048.png"
        fg_864 = tmp_dir / "fg_864.png"

        render_svg_chrome(chrome, logo_dir / "mark.svg", mark_2048, 2048, 2048)
        render_svg_chrome(chrome, logo_dir / "mark-playstore.svg", play_2048, 2048, 2048, opaque_bg="#070D1F")
        render_svg_chrome(chrome, logo_dir / "mark-foreground.svg", fg_864, 864, 864)

        mark_img = Image.open(mark_2048).convert("RGBA")
        play_img = Image.open(play_2048).convert("RGB")
        fg_img = Image.open(fg_864).convert("RGBA")

        # Brand PNGs
        mark_img.resize((1024, 1024), Image.Resampling.LANCZOS).save(logo_png_dir / "mark-1024.png", optimize=True)
        mark_512 = mark_img.resize((512, 512), Image.Resampling.LANCZOS)
        mark_512.save(logo_png_dir / "mark-512.png", optimize=True)

        play_512 = play_img.resize((512, 512), Image.Resampling.LANCZOS)
        play_512.save(logo_png_dir / "mark-playstore-512.png", optimize=True)
        fg_img.resize((432, 432), Image.Resampling.LANCZOS).save(logo_png_dir / "mark-foreground-432.png", optimize=True)

        # Horizontal lockup PNGs
        for name, opaque in [
            ("logo-dark", "#070D1F"),
            ("logo-dark-transparent", None),
            ("logo-light", "#F8FAFC"),
            ("logo-light-transparent", None),
        ]:
            render_svg_chrome(chrome, logo_dir / f"{name}.svg", logo_png_dir / f"{name}.png", 1280, 360, opaque_bg=opaque)

        # 3. Google Play Store 512x512 opaque icon
        (ROOT / "screenshots").mkdir(parents=True, exist_ok=True)
        play_512.save(ROOT / "screenshots" / "app-icon-512.png", optimize=True)

        # 4. Flutter & Linux icons
        (ROOT / "assets" / "icon").mkdir(parents=True, exist_ok=True)
        mark_512.save(ROOT / "assets" / "icon" / "app_icon.png", optimize=True)
        mark_img.resize((1024, 1024), Image.Resampling.LANCZOS).save(
            ROOT / "assets" / "icon" / "app_icon_1024.png", optimize=True
        )
        (ROOT / "linux" / "runner" / "assets").mkdir(parents=True, exist_ok=True)
        mark_512.save(ROOT / "linux" / "runner" / "assets" / "app_icon.png", optimize=True)

        # 5. Windows multi-size ICO (16, 24, 32, 48, 64, 128, 256)
        ico_path = ROOT / "windows" / "runner" / "resources" / "app_icon.ico"
        ico_path.parent.mkdir(parents=True, exist_ok=True)
        ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
        mark_img.resize((256, 256), Image.Resampling.LANCZOS).save(
            ico_path, format="ICO", sizes=ico_sizes
        )

        # 6. Android Adaptive & Legacy mipmaps
        res_dir = ROOT / "android" / "app" / "src" / "main" / "res"
        legacy_sizes = {
            "mipmap-mdpi": (48, 108),
            "mipmap-hdpi": (72, 162),
            "mipmap-xhdpi": (96, 216),
            "mipmap-xxhdpi": (144, 324),
            "mipmap-xxxhdpi": (192, 432),
        }
        for folder, (leg_sz, fg_sz) in legacy_sizes.items():
            d = res_dir / folder
            d.mkdir(parents=True, exist_ok=True)
            mark_img.resize((leg_sz, leg_sz), Image.Resampling.LANCZOS).save(
                d / "ic_launcher.png", optimize=True
            )
            make_circular_icon(play_img, leg_sz).save(
                d / "ic_launcher_round.png", optimize=True
            )
            fg_img.resize((fg_sz, fg_sz), Image.Resampling.LANCZOS).save(
                d / "ic_launcher_foreground.png", optimize=True
            )

        print("Successfully generated all SVG logos, brand PNGs, Play Store 512 icon, Windows ICO, Linux PNG, and Android Adaptive mipmaps.")
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    main()
