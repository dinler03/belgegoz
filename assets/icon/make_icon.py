#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""Uygulama ikonunu üretir (yalnızca standart kütüphane): PNG, ICO ve SVG.
Çalıştırma: python3 assets/icon/make_icon.py"""
import struct, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
RED, PAPER, FOLD, INK, GREY = "#b3171f", "#ffffff", "#e3b9bb", "#1b2430", "#c5cad1"

# 256 birimlik tuvalde şekiller (arkadan öne)
SHAPES = [
    ("round", RED, (8, 8, 248, 248, 52)),
    ("poly", PAPER, [(58, 34), (160, 34), (200, 74), (200, 222), (58, 222)]),
    ("poly", FOLD, [(160, 34), (200, 74), (160, 74)]),
    ("line", INK, [(110, 100), (82, 126), (110, 152)], 13),
    ("line", INK, [(148, 100), (176, 126), (148, 152)], 13),
    ("line", RED, [(137, 92), (121, 160)], 12),
    ("line", GREY, [(84, 180), (174, 180)], 10),
    ("line", GREY, [(84, 200), (140, 200)], 10),
]

def seg_dist2(px, py, a, b):
    ax, ay = a; bx, by = b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return (px - ax - t * dx) ** 2 + (py - ay - t * dy) ** 2

def inside(shape, x, y):
    kind = shape[0]
    if kind == "round":
        x0, y0, x1, y1, r = shape[2]
        cx, cy = min(max(x, x0 + r), x1 - r), min(max(y, y0 + r), y1 - r)
        return (x - cx) ** 2 + (y - cy) ** 2 <= r * r
    pts = shape[2]
    if kind == "line":
        h = (shape[3] / 2) ** 2
        return any(seg_dist2(x, y, a, b) <= h for a, b in zip(pts, pts[1:]))
    hit = False
    for (ax, ay), (bx, by) in zip(pts, pts[1:] + pts[:1]):
        if (ay > y) != (by > y) and x < ax + (y - ay) * (bx - ax) / (by - ay):
            hit = not hit
    return hit

def bbox(shape):
    if shape[0] == "round":
        return shape[2][:4]
    pad = shape[3] / 2 if shape[0] == "line" else 0
    xs, ys = [p[0] for p in shape[2]], [p[1] for p in shape[2]]
    return (min(xs) - pad, min(ys) - pad, max(xs) + pad, max(ys) + pad)

def rgb(c):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5))

def png(size, ss=4):
    prepared = [(s, bbox(s), rgb(s[1])) for s in SHAPES]
    k = 256 / (size * ss)
    rows = bytearray()
    for py in range(size):
        rows.append(0)
        for px in range(size):
            r = g = b = n = 0
            for sy in range(ss):
                for sx in range(ss):
                    x, y = (px * ss + sx + 0.5) * k, (py * ss + sy + 0.5) * k
                    for s, (x0, y0, x1, y1), c in reversed(prepared):
                        if x0 <= x <= x1 and y0 <= y <= y1 and inside(s, x, y):
                            r += c[0]; g += c[1]; b += c[2]; n += 1
                            break
            rows += bytes((r // n, g // n, b // n, 255 * n // (ss * ss))) if n else bytes(4)
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))

def ico(images):
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = data = b""
    for size, blob in images:
        d = size if size < 256 else 0
        entries += struct.pack("<BBBBHHII", d, d, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob); data += blob
    return head + entries + data

def svg():
    out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">']
    for s in SHAPES:
        if s[0] == "round":
            x0, y0, x1, y1, r = s[2]
            out.append(f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" rx="{r}" fill="{s[1]}"/>')
        else:
            pts = " ".join(f"{x},{y}" for x, y in s[2])
            if s[0] == "poly":
                out.append(f'<polygon points="{pts}" fill="{s[1]}"/>')
            else:
                out.append(f'<polyline points="{pts}" fill="none" stroke="{s[1]}" stroke-width="{s[3]}" stroke-linecap="round" stroke-linejoin="round"/>')
    return "\n".join(out + ["</svg>\n"])

if __name__ == "__main__":
    images = {n: png(n) for n in (16, 24, 32, 48, 64, 128, 256)}
    (HERE / "icon.png").write_bytes(images[256])
    (HERE / "icon.ico").write_bytes(ico(list(images.items())))
    (HERE / "icon.svg").write_text(svg())
