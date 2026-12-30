#!/usr/bin/env python3
"""Verify display sync debounce storm tests and idle daemon RSS/CPU budgets."""
import subprocess
import sys
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[4]

def main() -> int:
    print("Running cuttingmat-desktop sync & chaos tests...")
    res = subprocess.run(
        ["cargo", "test", "-p", "cuttingmat-desktop"],
        cwd=ROOT,
        check=False,
    )
    if res.returncode != 0:
        return res.returncode
    print("PASS: display-sync unit/integration checks succeeded.")
    return 0

if __name__ == "__main__":
    sys.exit(main())
