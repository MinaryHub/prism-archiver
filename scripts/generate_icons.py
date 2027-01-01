#!/usr/bin/env python3
"""Generate PRISM Archiver icons for Flutter assets, Windows ICO, and Android mipmaps.
Uses pure Python (zlib + struct) so it works without external image libraries.
"""

import math
import os
import struct
import zlib


def clamp(v: float, lo: float = 0.0, hi: float = 255.0) -> int:
    return int(max(lo, min(hi, v)))


def point_in_triangle(px, py, ax, ay, bx, by, cx, cy):
    def sign(x1, y1, x2, y2, x3, y3):
        return (x1 - x3) * (y2 - y3) - (x2 - x3) * (y1 - y3)

    d1 = sign(px, py, ax, ay, bx, by)
    d2 = sign(px, py, bx, by, cx, cy)
    d3 = sign(px, py, cx, cy, ax, ay)
    has_neg = (d1 < 0) or (d2 < 0) or (d3 < 0)
    has_pos = (d1 > 0) or (d2 > 0) or (d3 > 0)
    return not (has_neg and has_pos)


def dist_seg(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    c1 = vx * wx + vy * wy
    if c1 <= 0:
        return math.hypot(px - ax, py - ay)
    c2 = vx * vx + vy * vy
    if c2 <= c1:
        return math.hypot(px - bx, py - by)
    t = c1 / c2
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))


def render_prism_rgba(size: int) -> bytes:
    """Render a crisp dark-slate rounded icon with a glowing spectral PRISM triangle."""
    buf = bytearray(size * size * 4)
    # Triangle vertices in normalized [0, 1] space
    ax, ay = 0.50, 0.16
    bx, by = 0.19, 0.78
    cx, cy = 0.81, 0.78

    # Spectral rays exiting right face of prism
    ray_colors = [
        (0.42, (255, 82, 112)),   # coral red
        (0.48, (255, 184, 77)),   # amber
        (0.54, (74, 222, 128)),   # emerald
        (0.60, (56, 189, 248)),   # cyan
        (0.66, (167, 139, 250)),  # violet
    ]

    for y in range(size):
        ny = (y + 0.5) / size
        for x in range(size):
            nx = (x + 0.5) / size

            # Rounded square mask (radius 0.22)
            rad = 0.22
            dx = max(abs(nx - 0.5) - (0.5 - rad), 0.0)
            dy = max(abs(ny - 0.5) - (0.5 - rad), 0.0)
            corner_d = math.hypot(dx, dy) - rad
            if corner_d > 1.0 / size:
                alpha = 0
            elif corner_d > 0:
                alpha = clamp((1.0 - corner_d * size) * 255.0)
            else:
                alpha = 255

            if alpha == 0:
                idx = (y * size + x) * 4
                buf[idx : idx + 4] = b"\x00\x00\x00\x00"
                continue

            # Deep obsidian-indigo radial gradient background
            dist_center = math.hypot(nx - 0.5, ny - 0.48)
            r = 15.0 + max(0.0, 1.0 - dist_center * 1.4) * 20.0
            g = 23.0 + max(0.0, 1.0 - dist_center * 1.4) * 26.0
            b = 42.0 + max(0.0, 1.0 - dist_center * 1.2) * 44.0

            # Incoming white light beam from left to prism left edge
            d_in = dist_seg(nx, ny, 0.05, 0.56, 0.36, 0.48)
            if d_in < 0.032:
                glow = max(0.0, 1.0 - d_in / 0.032) ** 1.7
                r = r * (1 - glow) + 240 * glow
                g = g * (1 - glow) + 248 * glow
                b = b * (1 - glow) + 255 * glow

            # Outgoing refracted spectral rays on the right
            if nx > 0.54:
                for target_y, (cr, cg, cb) in ray_colors:
                    d_ray = dist_seg(nx, ny, 0.62, 0.46, 0.95, target_y)
                    if d_ray < 0.030:
                        glow = (max(0.0, 1.0 - d_ray / 0.030) ** 1.8) * 0.92
                        r = r * (1 - glow) + cr * glow
                        g = g * (1 - glow) + cg * glow
                        b = b * (1 - glow) + cb * glow

            # Prism glass triangle interior & edges
            inside = point_in_triangle(nx, ny, ax, ay, bx, by, cx, cy)
            e1 = dist_seg(nx, ny, ax, ay, bx, by)
            e2 = dist_seg(nx, ny, bx, by, cx, cy)
            e3 = dist_seg(nx, ny, cx, cy, ax, ay)
            edge_d = min(e1, e2, e3)

            if inside:
                # Faceted glass shading
                if nx < 0.50:
                    r = r * 0.40 + 56 * 0.60
                    g = g * 0.40 + 189 * 0.60
                    b = b * 0.40 + 248 * 0.60
                else:
                    r = r * 0.42 + 129 * 0.58
                    g = g * 0.42 + 140 * 0.58
                    b = b * 0.42 + 248 * 0.58
                # Inner highlight along top-left facet
                hl = max(0.0, 1.0 - abs((nx - 0.48) * 3.0) - (ny - 0.25)) * 0.35
                r += 180 * hl
                g += 220 * hl
                b += 255 * hl

            # Crisp bright border on triangle edges
            if edge_d < 0.022:
                eg = max(0.0, 1.0 - edge_d / 0.022) ** 1.3
                r = r * (1 - eg) + 236 * eg
                g = g * (1 - eg) + 248 * eg
                b = b * (1 - eg) + 255 * eg

            # Subtle outer rim highlight
            if abs(corner_d) < 0.015 and corner_d <= 0:
                rim = (1.0 - abs(corner_d) / 0.015) * 0.28
                r += 100 * rim
                g += 180 * rim
                b += 255 * rim

            idx = (y * size + x) * 4
            buf[idx] = clamp(r)
            buf[idx + 1] = clamp(g)
            buf[idx + 2] = clamp(b)
            buf[idx + 3] = alpha
    return bytes(buf)


def encode_png(size: int, rgba: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw_rows = bytearray()
    stride = size * 4
    for y in range(size):
        raw_rows.append(0)  # Filter type None
        raw_rows.extend(rgba[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw_rows), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", idat)
        + chunk(b"IEND", b"")
    )


def write_png(path: str, size: int) -> bytes:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    png = encode_png(size, render_prism_rgba(size))
    with open(path, "wb") as f:
        f.write(png)
    return png


def write_ico(path: str, sizes=(16, 32, 48, 256)) -> None:
    """Write a standard multi-resolution ICO with PNG-compressed frames (supported on Windows Vista+)."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    images = [(s, encode_png(s, render_prism_rgba(s))) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(images))
    dir_entries = bytearray()
    offset = 6 + 16 * len(images)
    for s, data in images:
        w = 0 if s >= 256 else s
        h = 0 if s >= 256 else s
        dir_entries.extend(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header)
        f.write(dir_entries)
        for _, data in images:
            f.write(data)


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    print("Generating PRISM Archiver icons...")
    write_png(os.path.join(root, "assets", "icon", "app_icon.png"), 512)
    write_ico(os.path.join(root, "windows", "runner", "resources", "app_icon.ico"))

    android_sizes = {
        "mipmap-mdpi": 48,
        "mipmap-hdpi": 72,
        "mipmap-xhdpi": 96,
        "mipmap-xxhdpi": 144,
        "mipmap-xxxhdpi": 192,
    }
    for folder, sz in android_sizes.items():
        out = os.path.join(root, "android", "app", "src", "main", "res", folder, "ic_launcher.png")
        write_png(out, sz)
    print("Done generating icons.")


if __name__ == "__main__":
    main()
