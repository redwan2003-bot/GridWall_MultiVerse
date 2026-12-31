#!/usr/bin/env python3
"""Generate multi-resolution Windows ICO (16/32/48/256) and 24-bit RGB iOS 1024 icon."""
import math
import pathlib
import struct
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[1]


def png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def encode_png(width: int, height: int, pixels: bytes, has_alpha: bool) -> bytes:
    """Encode raw RGB (3 Bpp) or RGBA (4 Bpp) bytes into a lossless PNG."""
    bpp = 4 if has_alpha else 3
    stride = width * bpp
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # filter type 0 (None)
        raw.extend(pixels[y * stride : (y + 1) * stride])
    color_type = 6 if has_alpha else 2
    ihdr = struct.pack(">IIBBBBB", width, height, 8, color_type, 0, 0, 0)
    idat = zlib.compress(bytes(raw), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", idat)
        + png_chunk(b"IEND", b"")
    )


def dist_to_segment(px: float, py: float, x1: float, y1: float, x2: float, y2: float) -> float:
    dx, dy = x2 - x1, y2 - y1
    len_sq = dx * dx + dy * dy
    if len_sq == 0.0:
        return math.hypot(px - x1, py - y1)
    t = max(0.0, min(1.0, ((px - x1) * dx + (py - y1) * dy) / len_sq))
    return math.hypot(px - (x1 + t * dx), py - (y1 + t * dy))


def blend(dst: list[float], color: tuple[int, int, int], alpha: float) -> None:
    a = max(0.0, min(1.0, alpha))
    inv = 1.0 - a
    dst[0] = dst[0] * inv + color[0] * a
    dst[1] = dst[1] * inv + color[1] * a
    dst[2] = dst[2] * inv + color[2] * a


def render_gridmat_icon(size: int, rounded_alpha: bool) -> bytes:
    """Render GridMat's clean-room procedural cutting-mat emblem at `size x size`."""
    bg = (0x1A, 0x35, 0x2C)       # Classic Craft Green deep surface
    bg_corner = (0x14, 0x2B, 0x23)
    minor = (0x53, 0x86, 0x72)    # Subtle drafting grid
    diag = (0x7E, 0xB3, 0xA0)     # 45-degree diagonal guide
    major = (0xE8, 0xEF, 0xEA)    # Crisp off-white registration marks
    accent = (0xD9, 0x42, 0x26)   # Swiss Vermilion center dot

    s = float(size)
    inv_s = 1.0 / s
    margin = 0.22
    m0, m1 = margin, 1.0 - margin
    g1 = m0 + (m1 - m0) / 3.0
    g2 = m0 + 2.0 * (m1 - m0) / 3.0
    corner_r = 0.22 if rounded_alpha else 0.0
    aa = 1.25 / s

    def stroke_alpha(d: float, half_w: float) -> float:
        return max(0.0, min(1.0, (half_w + aa * 0.5 - d) / aa))

    out = bytearray(size * size * (4 if rounded_alpha else 3))
    idx = 0
    for y in range(size):
        ny = (y + 0.5) * inv_s
        for x in range(size):
            nx = (x + 0.5) * inv_s
            # Subtle radial studio vignette on cutting mat surface
            rad = math.hypot(nx - 0.5, ny - 0.5) * 1.35
            t_vig = max(0.0, min(1.0, rad * rad))
            col = [
                bg[0] * (1.0 - t_vig) + bg_corner[0] * t_vig,
                bg[1] * (1.0 - t_vig) + bg_corner[1] * t_vig,
                bg[2] * (1.0 - t_vig) + bg_corner[2] * t_vig,
            ]

            # Inner 3x3 cutting-mat grid lines
            if m0 <= nx <= m1 and m0 <= ny <= m1:
                w_minor = max(0.006, 0.55 / s)
                for g in (g1, g2):
                    blend(col, minor, 0.85 * stroke_alpha(abs(nx - g), w_minor))
                    blend(col, minor, 0.85 * stroke_alpha(abs(ny - g), w_minor))
                # 45-degree diagonal guide
                d_diag = dist_to_segment(nx, ny, m0, m1, m1, m0)
                blend(col, diag, 0.72 * stroke_alpha(d_diag, max(0.006, 0.55 / s)))

            # Outer cutting-mat border rectangle
            w_border = max(0.014, 1.05 / s)
            d_box = min(
                dist_to_segment(nx, ny, m0, m0, m1, m0),
                dist_to_segment(nx, ny, m1, m0, m1, m1),
                dist_to_segment(nx, ny, m1, m1, m0, m1),
                dist_to_segment(nx, ny, m0, m1, m0, m0),
            )
            blend(col, major, 0.96 * stroke_alpha(d_box, w_border))

            # Center precision crosshair + ring + Swiss Vermilion origin dot
            d_center = math.hypot(nx - 0.5, ny - 0.5)
            blend(col, major, 0.96 * stroke_alpha(abs(d_center - 0.095), max(0.011, 0.8 / s)))
            d_cross = min(
                dist_to_segment(nx, ny, 0.5, 0.35, 0.5, 0.65),
                dist_to_segment(nx, ny, 0.35, 0.5, 0.65, 0.5),
            )
            blend(col, major, 0.92 * stroke_alpha(d_cross, max(0.009, 0.65 / s)))
            if size >= 24:
                dot_a = max(0.0, min(1.0, (0.036 + aa * 0.5 - d_center) / aa))
                blend(col, accent, dot_a)

            # Corner registration L-brackets
            c0, c1, cl = 0.14, 0.86, 0.08
            w_reg = max(0.011, 0.75 / s)
            d_reg = min(
                dist_to_segment(nx, ny, c0, c0, c0 + cl, c0),
                dist_to_segment(nx, ny, c0, c0, c0, c0 + cl),
                dist_to_segment(nx, ny, c1, c0, c1 - cl, c0),
                dist_to_segment(nx, ny, c1, c0, c1, c0 + cl),
                dist_to_segment(nx, ny, c0, c1, c0 + cl, c1),
                dist_to_segment(nx, ny, c0, c1, c0, c1 - cl),
                dist_to_segment(nx, ny, c1, c1, c1 - cl, c1),
                dist_to_segment(nx, ny, c1, c1, c1, c1 - cl),
            )
            blend(col, major, 0.82 * stroke_alpha(d_reg, w_reg))

            r_i = int(max(0, min(255, round(col[0]))))
            g_i = int(max(0, min(255, round(col[1]))))
            b_i = int(max(0, min(255, round(col[2]))))
            out[idx] = r_i
            out[idx + 1] = g_i
            out[idx + 2] = b_i

            if rounded_alpha:
                # Rounded-square mask for Windows desktop icon aesthetics
                dx = max(abs(nx - 0.5) - (0.5 - corner_r), 0.0)
                dy = max(abs(ny - 0.5) - (0.5 - corner_r), 0.0)
                sdf = math.hypot(dx, dy) - corner_r
                alpha_f = max(0.0, min(1.0, (aa * 0.5 - sdf) / aa))
                out[idx + 3] = int(round(alpha_f * 255.0))
                idx += 4
            else:
                idx += 3
    return bytes(out)


def write_ico(path: pathlib.Path, sizes: list[int]) -> None:
    png_blobs = [encode_png(sz, sz, render_gridmat_icon(sz, True), True) for sz in sizes]
    header = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    entries = bytearray()
    for sz, blob in zip(sizes, png_blobs):
        w_byte = 0 if sz >= 256 else sz
        h_byte = 0 if sz >= 256 else sz
        entries.extend(struct.pack("<BBBBHHII", w_byte, h_byte, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(header + bytes(entries) + b"".join(png_blobs))


def main() -> int:
    ico_path = ROOT / "packaging" / "windows" / "gridmat.ico"
    write_ico(ico_path, [16, 32, 48, 256])
    print(f"Wrote {ico_path} ({ico_path.stat().st_size} bytes)")

    # iOS App Store 1024x1024 icon (strictly 24-bit opaque RGB PNG, zero alpha channel!)
    ios_icon_bytes = encode_png(1024, 1024, render_gridmat_icon(1024, False), False)
    ios_icon_path = ROOT / "mobile" / "ios" / "GridMat" / "Assets.xcassets" / "AppIcon.appiconset" / "AppIcon-1024.png"
    ios_icon_path.parent.mkdir(parents=True, exist_ok=True)
    ios_icon_path.write_bytes(ios_icon_bytes)
    print(f"Wrote {ios_icon_path} ({ios_icon_path.stat().st_size} bytes)")

    # Google Play Store 512x512 icon (opaque RGB PNG)
    play_icon_bytes = encode_png(512, 512, render_gridmat_icon(512, False), False)
    play_icon_path = ROOT / "store" / "google-play" / "icon-512x512.png"
    play_icon_path.parent.mkdir(parents=True, exist_ok=True)
    play_icon_path.write_bytes(play_icon_bytes)
    print(f"Wrote {play_icon_path} ({play_icon_path.stat().st_size} bytes)")

    # Copy exact 1024x1024 RGB icon to App Store launch kit
    appstore_icon_path = ROOT / "store" / "apple-app-store" / "AppIcon-1024x1024.png"
    appstore_icon_path.parent.mkdir(parents=True, exist_ok=True)
    appstore_icon_path.write_bytes(ios_icon_bytes)
    print(f"Wrote {appstore_icon_path} ({appstore_icon_path.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
