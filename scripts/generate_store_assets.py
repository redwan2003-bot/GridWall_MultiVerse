#!/usr/bin/env python3
"""Render Google Play Store & Apple App Store graphic assets from target/release/gridmat.exe."""
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def find_gridmat() -> pathlib.Path:
    for candidate in (
        ROOT / "target" / "release" / "gridmat.exe",
        ROOT / "target" / "release" / "gridmat",
    ):
        if candidate.is_file():
            return candidate
    raise FileNotFoundError("Build target/release/gridmat first!")


def render(bin_path: pathlib.Path, out_path: pathlib.Path, args: list[str]) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [str(bin_path), "render", *args, "--grain-opacity", "0.0", "--output", str(out_path)]
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(f"Failed rendering {out_path}:\n{res.stderr}")
    print(f"RENDERED {out_path.relative_to(ROOT)} ({out_path.stat().st_size:,} bytes)")


def main() -> int:
    bin_path = find_gridmat()

    # Google Play Store assets
    render(
        bin_path,
        ROOT / "store" / "google-play" / "feature-graphic-1024x500.png",
        [
            "--width", "1024", "--height", "500",
            "--app-mode", "hybrid", "--calendar-style", "style2",
            "--palette", "swiss-vermilion", "--mode", "shadow", "--shadow-profile", "diagonal-dappled",
            "--date", "2027-01-15", "--today-highlight", "--hud-preview",
        ],
    )
    render(
        bin_path,
        ROOT / "store" / "google-play" / "screenshots" / "phone-1-swiss-vermilion.png",
        [
            "--width", "1080", "--height", "2400", "--scale", "2.625",
            "--safe-top", "112", "--safe-bottom", "63",
            "--app-mode", "swiss-calendar", "--calendar-style", "portrait",
            "--palette", "swiss-vermilion", "--mode", "shadow", "--shadow-profile", "diagonal-dappled",
            "--date", "2027-01-15", "--today-highlight", "--hud-preview",
        ],
    )
    render(
        bin_path,
        ROOT / "store" / "google-play" / "screenshots" / "phone-2-cutting-mat-green.png",
        [
            "--width", "1080", "--height", "2400", "--scale", "2.625",
            "--safe-top", "112", "--safe-bottom", "63",
            "--app-mode", "cutting-mat", "--palette", "green",
            "--mode", "shadow", "--shadow-profile", "blinds",
        ],
    )
    render(
        bin_path,
        ROOT / "store" / "google-play" / "screenshots" / "tablet-1-hybrid-oled.png",
        [
            "--width", "2560", "--height", "1600", "--scale", "2.0",
            "--app-mode", "hybrid", "--calendar-style", "style2",
            "--palette", "swiss-oled", "--date", "2027-02-28", "--today-highlight",
        ],
    )

    # Apple App Store screenshots
    render(
        bin_path,
        ROOT / "store" / "apple-app-store" / "screenshots" / "iphone-6.9in-1-swiss-forest.png",
        [
            "--width", "1320", "--height", "2868", "--scale", "3.0",
            "--safe-top", "177", "--safe-bottom", "102",
            "--app-mode", "swiss-calendar", "--calendar-style", "portrait",
            "--palette", "swiss-forest", "--mode", "shadow", "--shadow-profile", "diagonal-dappled",
            "--date", "2027-01-01", "--today-highlight", "--hud-preview",
        ],
    )
    render(
        bin_path,
        ROOT / "store" / "apple-app-store" / "screenshots" / "ipad-13in-1-swiss-obsidian.png",
        [
            "--width", "2064", "--height", "2752", "--scale", "2.0",
            "--app-mode", "swiss-calendar", "--calendar-style", "foldable",
            "--palette", "swiss-obsidian", "--mode", "shadow", "--shadow-profile", "diagonal-dappled",
            "--date", "2027-11-12", "--today-highlight",
        ],
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
