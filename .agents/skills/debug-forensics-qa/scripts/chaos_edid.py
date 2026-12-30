#!/usr/bin/env python3
"""Exercise malformed EDID cases via gridmat CLI and verify safe fallback."""
import json
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[4]

CASES = [
    ("zero_edid", "0", "0"),
    ("max_u16_edid", "65535", "65535"),
    ("aspect_stub_160x90", "160", "90"),
    ("negative_edid", "-100", "300"),
]

def main() -> int:
    with tempfile.TemporaryDirectory() as td:
        for name, w_mm, h_mm in CASES:
            out = pathlib.Path(td) / f"{name}.png"
            cmd = [
                "cargo", "run", "--release", "-p", "cuttingmat-cli", "--",
                "render", "--width", "1920", "--height", "1080",
                "--edid-width-mm", w_mm, "--edid-height-mm", h_mm,
                "--physical-1to1", "--output", str(out),
            ]
            res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
            if res.returncode != 0:
                print(f"FAIL [{name}]: {res.stderr}")
                return 1
            if not out.exists() or out.stat().st_size == 0:
                print(f"FAIL [{name}]: output PNG missing or empty")
                return 1
            print(f"PASS [{name}]: fallback rendered ({out.stat().st_size} bytes)")
        diag_out = pathlib.Path(td) / "diag.json"
        res = subprocess.run(
            ["cargo", "run", "--release", "-p", "cuttingmat-cli", "--", "diag", "--export", str(diag_out)],
            cwd=ROOT, capture_output=True, text=True, check=False,
        )
        if res.returncode != 0:
            print(f"FAIL [diag]: {res.stderr}")
            return 1
        data = json.loads(diag_out.read_text())
        assert "events" in data and len(data["events"]) <= 50
        print("PASS [diag]: sanitized diagnostics exported cleanly")
    return 0

if __name__ == "__main__":
    sys.exit(main())
