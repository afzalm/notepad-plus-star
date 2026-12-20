#!/usr/bin/env python3
"""Generate the Notes++ application icon as a PNG (pure stdlib, no deps).

Usage: gen_icon.py OUT.png [size]
"""
import struct
import sys
import zlib


def chunk(tag: bytes, data: bytes) -> bytes:
    out = struct.pack(">I", len(data)) + tag + data
    out += struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    return out


def write_png(path: str, size: int, pixel_fn) -> None:
    w = h = size
    raw = bytearray()
    for y in range(h):
        raw.append(0)  # filter type 0 (None)
        for x in range(w):
            r, g, b, a = pixel_fn(x, y)
            raw.extend((r, g, b, a))
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def main() -> None:
    out = sys.argv[1] if len(sys.argv) > 1 else "icon.png"
    size = int(sys.argv[2]) if len(sys.argv) > 2 else 1024
    s = size

    # Palette
    bg_top = (46, 51, 78)
    bg_bot = (27, 31, 50)
    plus = (240, 161, 60)
    plus_hi = (255, 205, 120)

    radius = int(s * 0.20)
    arm = s * 0.16
    thick = s * 0.052

    def in_round_rect(x: int, y: int) -> bool:
        r = radius
        if x < r and y < r:
            return (x - r) ** 2 + (y - r) ** 2 <= r * r
        if x >= s - r and y < r:
            return (x - (s - r - 1)) ** 2 + (y - r) ** 2 <= r * r
        if x < r and y >= s - r:
            return (x - r) ** 2 + (y - (s - r - 1)) ** 2 <= r * r
        if x >= s - r and y >= s - r:
            return (x - (s - r - 1)) ** 2 + (y - (s - r - 1)) ** 2 <= r * r
        return True

    def in_plus(x: float, y: float, cx: float, cy: float) -> bool:
        dx = abs(x - cx)
        dy = abs(y - cy)
        return (dx <= arm and dy <= thick) or (dy <= arm and dx <= thick)

    c1 = s * 0.385
    c2 = s * 0.615
    cy = s * 0.50

    def pixel(x: int, y: int) -> tuple:
        if not in_round_rect(x, y):
            return (0, 0, 0, 0)  # transparent outside rounded rect
        # vertical gradient background
        t = y / (s - 1)
        r = int(bg_top[0] + (bg_bot[0] - bg_top[0]) * t)
        g = int(bg_top[1] + (bg_bot[1] - bg_top[1]) * t)
        b = int(bg_top[2] + (bg_bot[2] - bg_top[2]) * t)

        # subtle highlight near the top of each plus
        for cx, top in ((c1, True), (c2, True)):
            if in_plus(x, y, cx, cy):
                use_hi = abs(y - (cy - arm)) < thick * 1.4
                if use_hi:
                    r, g, b = plus_hi
                else:
                    r, g, b = plus
                return (r, g, b, 255)

        return (r, g, b, 255)

    write_png(out, size, pixel)
    print(f"wrote {out} ({size}x{size})")


if __name__ == "__main__":
    main()
