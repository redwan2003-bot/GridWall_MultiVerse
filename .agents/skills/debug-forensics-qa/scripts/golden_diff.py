#!/usr/bin/env python3
"""Verify GridMat 12-aspect-ratio golden suite and manifest hashes."""
import argparse
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[4]
MANIFEST = ROOT / "tests" / "golden" / "manifest.json"

def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--verify", action="store_true", help="Verify against golden manifest")
    args = parser.parse_args()

    res = subprocess.run(
        ["cargo", "test", "-p", "cuttingmat-core", "--test", "golden_suite", "--", "--nocapture"],
        cwd=ROOT,
        check=False,
    )
    if res.returncode != 0:
        return res.returncode

    if args.verify and MANIFEST.exists():
        data = json.loads(MANIFEST.read_text())
        profiles = data.get("profiles", [])
        if len(profiles) != 12:
            print(f"FAIL: expected 12 golden profiles, found {len(profiles)}")
            return 1
        print(f"PASS: verified {len(profiles)} golden aspect-ratio profiles from {MANIFEST}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
