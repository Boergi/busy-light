#!/usr/bin/env python3
"""Zeichnet das App-Icon (rote, leuchtende Lampe) ohne Fremdbibliotheken.

    python3 make_icon.py png  <größe> <datei.png>
    python3 make_icon.py ico  <datei.ico>        (16, 24, 32, 48, 64, 256 px)

Gezeichnet wird mit 4×4-Supersampling direkt in RGBA; PNG und ICO werden mit
zlib/struct geschrieben, damit weder Pillow noch ImageMagick nötig sind.
"""

import math
import struct
import sys
import zlib


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else hi if v > hi else v


def over(dst, src):
    """Alpha-Compositing (nicht vormultipliziert), Werte 0..1."""
    sr, sg, sb, sa = src
    dr, dg, db, da = dst
    oa = sa + da * (1 - sa)
    if oa <= 0:
        return (0.0, 0.0, 0.0, 0.0)
    f = da * (1 - sa)
    return ((sr * sa + dr * f) / oa, (sg * sa + dg * f) / oa, (sb * sa + db * f) / oa, oa)


def rounded_rect_inside(x, y, x0, y0, x1, y1, r):
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def shade(u, v):
    """Farbe an Punkt (u, v) in Einheitskoordinaten 0..1. Gibt RGBA 0..1 zurück."""
    px = (0.0, 0.0, 0.0, 0.0)

    # Hintergrund: dunkle, abgerundete Kachel (macOS-Raster: 824/1024 mit Rand)
    m = 100 / 1024
    if rounded_rect_inside(u, v, m, m, 1 - m, 1 - m, 0.18):
        t = (v - m) / (1 - 2 * m)
        g = 0.20 - 0.08 * t
        px = over(px, (g, g, g + 0.02, 1.0))

    # Leuchtschein hinter der Kuppel
    cx, cy, r = 0.5, 0.50, 0.25
    d = math.hypot(u - cx, v - cy)
    glow = clamp(1 - (d - r) / 0.17) ** 2 * 0.55 if d > r else 0.0
    if glow > 0:
        px = over(px, (1.0, 0.25, 0.2, glow))

    # Sockel
    if 0.30 <= u <= 0.70 and 0.66 <= v <= 0.76 and rounded_rect_inside(u, v, 0.30, 0.66, 0.70, 0.76, 0.03):
        g = 0.55 - 0.25 * (v - 0.66) / 0.10
        px = over(px, (g, g, g, 1.0))

    # Kuppel: Kreis mit Verlauf und Glanzlicht
    if d <= r:
        k = d / r
        base = (0.93 - 0.25 * k, 0.16 - 0.08 * k, 0.15 - 0.07 * k)
        hl = math.hypot(u - (cx - 0.09), v - (cy - 0.10))
        h = clamp(1 - hl / 0.10) ** 2 * 0.75
        col = tuple(c + (1 - c) * h for c in base)
        px = over(px, (*col, 1.0))
    return px


def render(size):
    ss = 4 if size <= 128 else 2
    out = bytearray()
    for y in range(size):
        for x in range(size):
            acc = [0.0, 0.0, 0.0, 0.0]
            for sy in range(ss):
                for sx in range(ss):
                    u = (x + (sx + 0.5) / ss) / size
                    v = (y + (sy + 0.5) / ss) / size
                    r, g, b, a = shade(u, v)
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
            n = ss * ss
            a = acc[3] / n
            if a > 0:
                rgb = [acc[i] / acc[3] for i in range(3)]
            else:
                rgb = [0, 0, 0]
            out += bytes(int(round(clamp(c) * 255)) for c in (*rgb, a))
    return bytes(out)


def png_bytes(size, rgba):
    raw = b"".join(b"\x00" + rgba[y * size * 4:(y + 1) * size * 4] for y in range(size))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9))
            + chunk(b"IEND", b""))


def dib_bytes(size, rgba):
    """32-bit-BMP für ICO-Einträge (unten nach oben, BGRA, plus leere AND-Maske)."""
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = []
    for y in reversed(range(size)):
        row = bytearray()
        for x in range(size):
            i = (y * size + x) * 4
            r, g, b, a = rgba[i:i + 4]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    mask_row = ((size + 31) // 32) * 4
    return header + b"".join(rows) + b"\x00" * (mask_row * size)


def ico_bytes(sizes):
    images = []
    for s in sizes:
        rgba = render(s)
        images.append((s, png_bytes(s, rgba) if s >= 256 else dib_bytes(s, rgba)))
    out = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for s, data in images:
        dim = 0 if s >= 256 else s
        out += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return out + b"".join(d for _, d in images)


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "png":
        size = int(sys.argv[2])
        with open(sys.argv[3], "wb") as f:
            f.write(png_bytes(size, render(size)))
    elif len(sys.argv) == 3 and sys.argv[1] == "ico":
        with open(sys.argv[2], "wb") as f:
            f.write(ico_bytes([16, 24, 32, 48, 64, 256]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
