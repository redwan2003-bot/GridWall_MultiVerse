#!/usr/bin/env python3
"""Cross-verify GridMat's pure-Rust calendar math (2020-2040) against Python stdlib."""
import calendar
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]

WEEKDAY_NAMES = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
]

MONTH_NAMES = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
]


def expected_month(year: int, month: int, weekend_pair: tuple[int, int]) -> dict:
    days_in_year = 366 if calendar.isleap(year) else 365
    first_wd, days = calendar.monthrange(year, month)  # 0=Mon .. 6=Sun
    last_wd = (first_wd + days - 1) % 7

    # Start DOY is 0-indexed days elapsed before the 1st of month (Jan -> 0).
    start_doy = sum(calendar.monthrange(year, m)[1] for m in range(1, month))
    end_doy = start_doy + days
    start_pct = math.floor((start_doy / days_in_year) * 100.0)
    end_pct = int(math.floor((end_doy / days_in_year) * 100.0 + 0.5))

    # Count distinct weekend pairs touching this month (matches spec "Four/Five Weekends").
    w_a, w_b = weekend_pair
    weekend_blocks = 0
    in_weekend = False
    for day in range(1, days + 1):
        wd = (first_wd + day - 1) % 7
        is_we = wd in (w_a, w_b)
        if is_we and not in_weekend:
            weekend_blocks += 1
        in_weekend = is_we

    return {
        "year": year,
        "month": month,
        "issue": f"Issue {month:02d} / {year}",
        "month_name": MONTH_NAMES[month - 1],
        "days_in_month": days,
        "days_in_year": days_in_year,
        "first_weekday": WEEKDAY_NAMES[first_wd],
        "last_weekday": WEEKDAY_NAMES[last_wd],
        "start_pct": start_pct,
        "end_pct": end_pct,
        "weekend_count": weekend_blocks,
    }


def main() -> int:
    cmd = [
        "cargo",
        "run",
        "--quiet",
        "--locked",
        "-p",
        "cuttingmat-cli",
        "--",
        "calendar-dump",
        "--from-year",
        "2020",
        "--to-year",
        "2040",
    ]
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        print(f"FAIL: calendar-dump exited {res.returncode}:\n{res.stderr}", file=sys.stderr)
        return 1

    payload = json.loads(res.stdout)
    sat_sun_rows = payload.get("sat_sun", [])
    fri_sat_rows = payload.get("fri_sat", [])

    expected_count = (2040 - 2020 + 1) * 12
    if len(sat_sun_rows) != expected_count or len(fri_sat_rows) != expected_count:
        print(
            f"FAIL: expected {expected_count} entries per weekend rule, "
            f"got sat_sun={len(sat_sun_rows)}, fri_sat={len(fri_sat_rows)}",
            file=sys.stderr,
        )
        return 1

    mismatches = 0
    for rule_name, rows, pair in (
        ("sat_sun", sat_sun_rows, (5, 6)),
        ("fri_sat", fri_sat_rows, (4, 5)),
    ):
        idx = 0
        for year in range(2020, 2041):
            for month in range(1, 13):
                got = rows[idx]
                exp = expected_month(year, month, pair)
                idx += 1
                for key, exp_val in exp.items():
                    if got.get(key) != exp_val:
                        print(
                            f"MISMATCH [{rule_name} {year}-{month:02d}] {key}: "
                            f"got={got.get(key)!r} expected={exp_val!r}",
                            file=sys.stderr,
                        )
                        mismatches += 1
                        if mismatches >= 20:
                            return 1

    if mismatches > 0:
        return 1
    print(
        f"PASS: verified {expected_count} months (2020-2040) x 2 weekend rules "
        f"({expected_count * 2} total) against Python calendar stdlib with 0 mismatches."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
