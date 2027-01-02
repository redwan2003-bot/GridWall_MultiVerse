#!/usr/bin/env python3
"""Generate GridMat app icons.

By default, preserves packaging/windows/gridmat.ico untouched and generates:
- store/google-play/icon-512x512.png (512x512 opaque 24-bit RGB, 1st-version teal blueprint + dome)
- packaging/macos/AppIcon-macos-1024.png (1024x1024 opaque 24-bit RGB, 1st-version teal blueprint + dome)
- mobile/ios/GridMat/Assets.xcassets/AppIcon.appiconset/AppIcon-1024.png (1024x1024 opaque 24-bit RGB, Swiss geometric arch)
- store/apple-app-store/AppIcon-1024x1024.png (copy of iOS 1024x1024 opaque 24-bit RGB)

Pass --regen-windows-ico to regenerate packaging/windows/gridmat.ico.
"""
import math
import pathlib
import struct
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[1]

TEAL_BG = (0x0D, 0x61, 0x82)
TEAL_GRID = (0x5A, 0xA8, 0xC6)
TEAL_SHADOW = (0x07, 0x48, 0x63)
WHITE = (0xFF, 0xFF, 0xFF)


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


def _draw_teal_blueprint_grid(col: list[float], nx: float, ny: float, grid_lines: list[float], half_w: float, aa: float) -> None:
    for g in grid_lines:
        dx = abs(nx - g)
        if dx < half_w + aa:
            a = max(0.0, min(1.0, (half_w + aa * 0.5 - dx) / aa))
            blend(col, TEAL_GRID, 0.90 * a)
        dy = abs(ny - g)
        if dy < half_w + aa:
            a = max(0.0, min(1.0, (half_w + aa * 0.5 - dy) / aa))
            blend(col, TEAL_GRID, 0.90 * a)


def _in_convex_quad(px: float, py: float, q: list[tuple[float, float]]) -> bool:
    sign = 0
    n = len(q)
    for i in range(n):
        x1, y1 = q[i]
        x2, y2 = q[(i + 1) % n]
        cross = (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1)
        if cross != 0:
            s = 1 if cross > 0 else -1
            if sign == 0:
                sign = s
            elif sign != s:
                return False
    return True


def _quad_shadow_alpha(px: float, py: float, q: list[tuple[float, float]], aa: float) -> float:
    inside = _in_convex_quad(px, py, q)
    min_d = min(
        dist_to_segment(px, py, q[i][0], q[i][1], q[(i + 1) % len(q)][0], q[(i + 1) % len(q)][1])
        for i in range(len(q))
    )
    signed_d = -min_d if inside else min_d
    return max(0.0, min(1.0, (aa * 0.5 - signed_d) / aa))


def render_teal_dome_icon(size: int) -> bytes:
    """Render the exact 1st-version GridMat mobile/macOS icon (24-bit opaque RGB).

    Matches adaptive icon geometry mapped from viewport [18..90] -> [0.0..1.0].
    """
    s = float(size)
    inv_s = 1.0 / s
    aa = 1.25 / s

    def map_vp(v: float) -> float:
        return (v - 18.0) / 72.0

    # 7 vertical & 7 horizontal grid lines across the safe view square
    grid_lines = [0.08 + i * ((0.92 - 0.08) / 6.0) for i in range(7)]
    grid_hw = 0.0055

    # Mascot dome coordinates mapped from (35.5..72.5, 60) centered at (54, 60), r=18.5
    cx = map_vp(54.0)
    cy = map_vp(60.0)
    r = 18.5 / 72.0
    lx = cx - r
    rx = cx + r

    # 45-degree diagonal drop shadow quad extending toward bottom-right
    shadow_quad = [
        (lx, cy),
        (rx, cy),
        (rx + 0.55, cy + 0.55),
        (lx + 0.55, cy + 0.55),
    ]

    # Rounded-cap antennas
    ant_l1 = (map_vp(43.2), map_vp(45.5))
    ant_l2 = (map_vp(37.8), map_vp(36.8))
    ant_r1 = (map_vp(64.8), map_vp(45.5))
    ant_r2 = (map_vp(70.2), map_vp(36.8))
    ant_r = (2.8 * 0.5) / 72.0

    # Eyes cut out in deep blueprint teal
    eye_l = (map_vp(45.5), map_vp(51.8))
    eye_r = (map_vp(62.5), map_vp(51.8))
    eye_r_px = 2.05 / 72.0

    out = bytearray(size * size * 3)
    idx = 0
    for y in range(size):
        ny = (y + 0.5) * inv_s
        for x in range(size):
            nx = (x + 0.5) * inv_s
            col = [float(TEAL_BG[0]), float(TEAL_BG[1]), float(TEAL_BG[2])]

            _draw_teal_blueprint_grid(col, nx, ny, grid_lines, grid_hw, aa)

            # 45-degree drop shadow
            if ny >= cy - aa and nx >= lx - aa:
                sa = _quad_shadow_alpha(nx, ny, shadow_quad, aa)
                if sa > 0.0:
                    blend(col, TEAL_SHADOW, 0.42 * sa)

            # Antennas
            dl = dist_to_segment(nx, ny, ant_l1[0], ant_l1[1], ant_l2[0], ant_l2[1])
            dr = dist_to_segment(nx, ny, ant_r1[0], ant_r1[1], ant_r2[0], ant_r2[1])
            d_ant = min(dl, dr)
            ant_a = max(0.0, min(1.0, (ant_r + aa * 0.5 - d_ant) / aa))
            if ant_a > 0.0:
                blend(col, WHITE, ant_a)

            # Semi-circular white dome (upper half of circle centered at (cx, cy))
            if ny <= cy + aa:
                d_circ = math.hypot(nx - cx, ny - cy) - r
                d_flat = ny - cy
                sdf_dome = max(d_circ, d_flat)
                dome_a = max(0.0, min(1.0, (aa * 0.5 - sdf_dome) / aa))
                if dome_a > 0.0:
                    blend(col, WHITE, dome_a)

            # Eyes cut out in deep teal
            de_l = math.hypot(nx - eye_l[0], ny - eye_l[1]) - eye_r_px
            de_r = math.hypot(nx - eye_r[0], ny - eye_r[1]) - eye_r_px
            d_eye = min(de_l, de_r)
            eye_a = max(0.0, min(1.0, (aa * 0.5 - d_eye) / aa))
            if eye_a > 0.0:
                blend(col, TEAL_BG, eye_a)

            out[idx] = int(max(0, min(255, round(col[0]))))
            out[idx + 1] = int(max(0, min(255, round(col[1]))))
            out[idx + 2] = int(max(0, min(255, round(col[2]))))
            idx += 3
    return bytes(out)


def render_teal_ios_icon(size: int) -> bytes:
    """Render iOS App Store 1024x1024 opaque 24-bit RGB teal-grid icon.

    Uses the matching #0D6182 blueprint grid + 45-degree diagonal shadow + crisp white
    Swiss geometric arch and precision crosshair (no Android mascot per Guideline 2.3.10).
    """
    s = float(size)
    inv_s = 1.0 / s
    aa = 1.25 / s

    grid_lines = [0.08 + i * ((0.92 - 0.08) / 6.0) for i in range(7)]
    grid_hw = 0.0055

    cx = 0.50
    cy = 0.585
    r_outer = 0.255
    r_inner = 0.165
    lx = cx - r_outer
    rx = cx + r_outer

    # 45-degree diagonal drop shadow cast from the Swiss arch baseline
    shadow_quad = [
        (lx, cy),
        (rx, cy),
        (rx + 0.52, cy + 0.52),
        (lx + 0.52, cy + 0.52),
    ]

    # Small crosshair/registration mark sitting inside the arch base
    cross_cy = cy - 0.068
    cross_arm = 0.055
    cross_hw = 0.014

    out = bytearray(size * size * 3)
    idx = 0
    for y in range(size):
        ny = (y + 0.5) * inv_s
        for x in range(size):
            nx = (x + 0.5) * inv_s
            col = [float(TEAL_BG[0]), float(TEAL_BG[1]), float(TEAL_BG[2])]

            _draw_teal_blueprint_grid(col, nx, ny, grid_lines, grid_hw, aa)

            # 45-degree diagonal drop shadow
            if ny >= cy - aa and nx >= lx - aa:
                sa = _quad_shadow_alpha(nx, ny, shadow_quad, aa)
                if sa > 0.0:
                    blend(col, TEAL_SHADOW, 0.42 * sa)

            # White Swiss geometric arch (semi-annulus + clean baseline corners)
            if ny <= cy + aa:
                d_c = math.hypot(nx - cx, ny - cy)
                d_outer = d_c - r_outer
                d_inner = r_inner - d_c
                d_flat = ny - cy
                sdf_arch = max(d_outer, d_inner, d_flat)
                arch_a = max(0.0, min(1.0, (aa * 0.5 - sdf_arch) / aa))
                if arch_a > 0.0:
                    blend(col, WHITE, arch_a)

            # Precision registration crossbar (centered horizontal bar completing the drafting motif)
            d_base = dist_to_segment(nx, ny, lx + 0.012, cy - 0.012, rx - 0.012, cy - 0.012) - 0.012
            base_a = max(0.0, min(1.0, (aa * 0.5 - d_base) / aa))
            if base_a > 0.0:
                blend(col, WHITE, base_a)

            # Center precision crosshair dot/plus inside the arch opening
            dh = dist_to_segment(nx, ny, cx - cross_arm, cross_cy, cx + cross_arm, cross_cy) - cross_hw
            dv = dist_to_segment(nx, ny, cx, cross_cy - cross_arm, cx, cross_cy + cross_arm) - cross_hw
            d_cross = min(dh, dv)
            cross_a = max(0.0, min(1.0, (aa * 0.5 - d_cross) / aa))
            if cross_a > 0.0:
                blend(col, WHITE, cross_a)

            # Top registration tick directly above arch apex (drafting protractor cue)
            d_tick = dist_to_segment(nx, ny, cx, cy - r_outer - 0.068, cx, cy - r_outer - 0.028) - 0.014
            tick_a = max(0.0, min(1.0, (aa * 0.5 - d_tick) / aa))
            if tick_a > 0.0:
                blend(col, WHITE, tick_a)

            # 45-degree protractor ticks symmetrically angled off the arch shoulders
            for sign_x in (-1.0, 1.0):
                ang = math.radians(45.0)
                p1x = cx + sign_x * (r_outer + 0.026) * math.cos(ang)
                p1y = cy - (r_outer + 0.026) * math.sin(ang)
                p2x = cx + sign_x * (r_outer + 0.066) * math.cos(ang)
                p2y = cy - (r_outer + 0.066) * math.sin(ang)
                d_diag = dist_to_segment(nx, ny, p1x, p1y, p2x, p2y) - 0.013
                diag_a = max(0.0, min(1.0, (aa * 0.5 - d_diag) / aa))
                if diag_a > 0.0:
                    blend(col, WHITE, diag_a)

            out[idx] = int(max(0, min(255, round(col[0]))))
            out[idx + 1] = int(max(0, min(255, round(col[1]))))
            out[idx + 2] = int(max(0, min(255, round(col[2]))))
            idx += 3
    return bytes(out)


def render_gridmat_icon(size: int, rounded_alpha: bool) -> bytes:
    """Render GridMat's classic green cutting-mat emblem (used only for Windows .ico)."""
    bg = (0x1A, 0x35, 0x2C)
    bg_corner = (0x14, 0x2B, 0x23)
    minor = (0x53, 0x86, 0x72)
    diag = (0x7E, 0xB3, 0xA0)
    major = (0xE8, 0xEF, 0xEA)
    accent = (0xD9, 0x42, 0x26)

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
            rad = math.hypot(nx - 0.5, ny - 0.5) * 1.35
            t_vig = max(0.0, min(1.0, rad * rad))
            col = [
                bg[0] * (1.0 - t_vig) + bg_corner[0] * t_vig,
                bg[1] * (1.0 - t_vig) + bg_corner[1] * t_vig,
                bg[2] * (1.0 - t_vig) + bg_corner[2] * t_vig,
            ]

            if m0 <= nx <= m1 and m0 <= ny <= m1:
                w_minor = max(0.006, 0.55 / s)
                for g in (g1, g2):
                    blend(col, minor, 0.85 * stroke_alpha(abs(nx - g), w_minor))
                    blend(col, minor, 0.85 * stroke_alpha(abs(ny - g), w_minor))
                d_diag = dist_to_segment(nx, ny, m0, m1, m1, m0)
                blend(col, diag, 0.72 * stroke_alpha(d_diag, max(0.006, 0.55 / s)))

            w_border = max(0.014, 1.05 / s)
            d_box = min(
                dist_to_segment(nx, ny, m0, m0, m1, m0),
                dist_to_segment(nx, ny, m1, m0, m1, m1),
                dist_to_segment(nx, ny, m1, m1, m0, m1),
                dist_to_segment(nx, ny, m0, m1, m0, m0),
            )
            blend(col, major, 0.96 * stroke_alpha(d_box, w_border))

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

            out[idx] = int(max(0, min(255, round(col[0]))))
            out[idx + 1] = int(max(0, min(255, round(col[1]))))
            out[idx + 2] = int(max(0, min(255, round(col[2]))))

            if rounded_alpha:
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
    if "--regen-windows-ico" in sys.argv[1:]:
        ico_path = ROOT / "packaging" / "windows" / "gridmat.ico"
        write_ico(ico_path, [16, 32, 48, 256])
        print(f"Wrote {ico_path} ({ico_path.stat().st_size} bytes)")
    else:
        print("Preserved packaging/windows/gridmat.ico unchanged")

    # 1st-version teal blueprint + white dome icon for Google Play & macOS
    play_icon_bytes = encode_png(512, 512, render_teal_dome_icon(512), False)
    play_icon_path = ROOT / "store" / "google-play" / "icon-512x512.png"
    play_icon_path.parent.mkdir(parents=True, exist_ok=True)
    play_icon_path.write_bytes(play_icon_bytes)
    print(f"Wrote {play_icon_path} ({play_icon_path.stat().st_size} bytes)")

    mac_icon_bytes = encode_png(1024, 1024, render_teal_dome_icon(1024), False)
    mac_icon_path = ROOT / "packaging" / "macos" / "AppIcon-macos-1024.png"
    mac_icon_path.parent.mkdir(parents=True, exist_ok=True)
    mac_icon_path.write_bytes(mac_icon_bytes)
    print(f"Wrote {mac_icon_path} ({mac_icon_path.stat().st_size} bytes)")

    # iOS App Store 1024x1024 opaque 24-bit RGB icon (matching teal blueprint + Swiss geometric arch)
    ios_icon_bytes = encode_png(1024, 1024, render_teal_ios_icon(1024), False)
    ios_icon_path = ROOT / "mobile" / "ios" / "GridMat" / "Assets.xcassets" / "AppIcon.appiconset" / "AppIcon-1024.png"
    ios_icon_path.parent.mkdir(parents=True, exist_ok=True)
    ios_icon_path.write_bytes(ios_icon_bytes)
    print(f"Wrote {ios_icon_path} ({ios_icon_path.stat().st_size} bytes)")

    appstore_icon_path = ROOT / "store" / "apple-app-store" / "AppIcon-1024x1024.png"
    appstore_icon_path.parent.mkdir(parents=True, exist_ok=True)
    appstore_icon_path.write_bytes(ios_icon_bytes)
    print(f"Wrote {appstore_icon_path} ({appstore_icon_path.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
