# Antigravity Orchestrator Addition Specification: Swiss Typographic Calendar Engine for **GridMat**

> **Integration Target:** Additive module for our existing **GridMat** (Open-Source Procedural Cutting Mat Wallpaper Engine) monorepo and Antigravity Orchestrator workspace (`SPEC.md`).  
> **Source Concept Analyzed:** Robert McCombe — *2027 Calendar Wallpaper Pack* (Swiss Typography, 2 monthly layouts, multiple colorways, Flat "Light Pack" vs. Dappled Shadow "Full Pack", 21:9 / 5K / MacBook / iPad / iPhone / Foldable Duo).  
> **Clean-Room Rule:** 100% procedural typography, geometry, and shadow synthesis from original Rust code and SIL OFL fonts—zero bundled or traced assets from the commercial pack.

---

# 1. Macro Forensics: Complete Feature & Visual Matrix

## 1.1 Aesthetic & Rendering Parity (Sharing `cuttingmat-core` Pipeline)
- **Swiss International Typographic Language:** Clean light-to-regular neo-grotesque sans-serif (embedded SIL OFL **Inter** / **Inter Tight** or **Plus Jakarta Sans** TTF bytes—zero system font dependency), crisp typographic hierarchy, and generous negative space.
- **Flat ("Light Pack") vs. Dappled Shadow ("Full Pack") Modes:** Reuses `cuttingmat-core`'s existing toggleable shadow pass—adding a dedicated **Diagonal Dappled Window/Leaf Shadow** procedural mask (soft diagonal light/shadow bands with organic penumbra blur) alongside the clean flat surface.
- **Curated Swiss Colorways + Custom Hex:**
  - **Swiss Vermilion (Red-Orange):** `#D94226` surface, `#F7F5F0` off-white ink
  - **Forest / Olive Green:** `#1F3B2C` surface, `#F4F5F0` off-white ink
  - **Obsidian Black + Vermilion Accent:** `#111214` surface, `#F5F5F5` ink, `#D94226` oversized cropped geometric shapes
  - **Pure Minimal Black (OLED):** `#000000` surface, `#EAEAEA` ink
  - **Auto OS Dark/Light Sync & Cutting-Mat Hybrid Mode:** Users can run **Cutting Mat Mode**, **Swiss Calendar Mode**, or **Hybrid Mode** (cutting mat ruler frame + Swiss calendar overlay).

## 1.2 Perpetual Procedural Calendar Math (Not Hardcoded to 2027)
Computes everything deterministically from the device's local OS clock (`jiff` / `chrono` crate—100% offline, leap-year accurate across any year `1970–9999`):
- **Issue Badge:** `Issue 01 / 2027` … `Issue 12 / 2027` (auto-updates at month rollover).
- **Year Completion Progress:**
  - *Monthly Range Mode (Source Parity):* `0–8% of the / year complete` (Jan), `16–25% of the / year complete` (Mar), computed dynamically as `floor((month_start_doy / days_in_year) * 100)` to `round((month_end_doy / days_in_year) * 100)`.
  - *Live Exact Mode (Optional Toggle):* Shows exact live day progress (e.g., `21.4% of 2027 complete`).
- **Month Boundary & Counts:**
  - `Begins [Weekday] / Ends [Weekday]` (e.g., `Begins Friday / Ends Sunday`)
  - Day count in both **numeric** (`31 Days`) and **editorial spelled-out** (`Thirty-One / Days`) formats
  - Exact **weekend count** (`Four / Weekends` or `Five / Weekends`), with **configurable weekend days** (default `Sat–Sun`, plus `Fri–Sat` for Bangladesh/MENA locales or custom).
- **Inline Swiss Slash-Separated Date Stream (No 7-Column Grid):**
  - Renders sequential dates from the 1st of the month as a crisp wrapped text block at the bottom-left:
    `01, Friday/ 02, Saturday/ 03, Sunday/ ... 31, Sunday/`
  - **Live "Today" Highlight (Procedural Upgrade):** Optionally highlights the current day token in bold/accent color or subtle underline/pill, automatically advancing at `00:00:01` local time.

## 1.3 Two Desktop Typographic Styles + Auto-Adaptive Mobile & Foldable Layouts
Instead of forcing users to pick fixed PNGs (`5120×2160`, `5120×2880`, `3456×2234`, `2732×2248`, `1320×2868`, `2670×1878`), the layout engine **automatically selects the optimal Swiss composition** based on live `DisplayGeometry` aspect ratio (`aspect = width_px / height_px`) and `safe_insets`:

| Layout Variant | Auto-Trigger Geometry | Background Grid & Graphics | Exact Spatial Composition |
| :--- | :--- | :--- | :--- |
| **Style 1: Geometric Crop** (Desktop / Laptop / Ultrawide) | `aspect >= 1.25` (user-selectable Style 1) | Faint full Swiss grid + oversized cropped geometric shapes/numerals bleeding off top-right & bottom-center (translucent light grey/white OR contrasting accent on black) | Top-left `Issue XX / YYYY`; top-left-center `X-Y% of the / year complete`; mid-left large month title (`January`); right-center `Begins ... / Ends ...`, spelled-out `Thirty-One / Days`, `Five / Weekends`, stacked `01- / 2027`; bottom-left 5–6 line inline date stream padded above Dock/Taskbar. |
| **Style 2: Editorial Ruled** (Studio Display / 21:9 Ultrawide) | `aspect >= 1.25` (user-selectable Style 2) | Faint horizontal ruled lines only (no cropped background shapes) | Top 3-column metadata row (`30 Days / 4 Weekends` \| `Begins Monday / Ends Tuesday` \| `Issue 11 / 2027`); mid-left large month title (`November`); bottom-right large upright uncropped month numeral (`11`, `12`); bottom-left 5-line inline date stream. |
| **Portrait Mobile** (iPhone / Android Lock & Home) | `aspect < 0.78` | Subtle ruled lines or clean matte + diagonal shadow | **Date stream omitted** to stay uncluttered behind icons/clock. Automatically padded below Lock Screen clock & Dynamic Island/Cutout. Smart Swiss hyphenated two-line month display for long names (`Jan- / uary`, `Dec- / ember`) or single-line (`March`); left `31 Days / 5 Weekends`, right `Issue XX / YYYY`. |
| **Foldable & Tablet** (`iPhone Duo` / Foldables / iPad) | `0.78 <= aspect < 1.25` or foldable dual-state | Faint horizontal ruled lines + diagonal shadow | Cover screen: compact `Jan- / uary` lower-left + `31 Days / 5 Weekends` + `% complete`. Unfolded landscape / iPad: adds `Issue XX / YYYY` and optional toggle for compact date stream. |

---

# 2. Unbreakable Temporal & Display Sync Architecture (Addition)

Our existing **GridMat** sync daemon reacts to display hot-plug, DPI, rotation, and dark mode. Adding the Swiss Calendar module introduces **Temporal Synchronization**—ensuring the wallpaper never gets stuck on yesterday's date or last month's calendar after sleep, hibernation, or travel across timezones.

## 2.1 Zero-Polling Temporal Trigger Matrix

| Platform | Midnight / Date-Change Trigger | Sleep / Wake & Timezone Recovery |
| :--- | :--- | :--- |
| **Windows** | Single-shot waitable timer (`CreateWaitableTimerExW`) scheduled to exact next local `00:00:01` | `WM_TIMECHANGE` (clock/timezone/DST edit) + `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`) immediately recalculates `LocalDate` and triggers `blake3` diff check. |
| **macOS** | `DispatchSourceTimer` aligned to `Calendar.current.nextDate(after:matching: 00:00:01)` | `NSCalendarDayChanged`, `NSSystemTimeZoneDidChange`, and `NSWorkspace.didWakeNotification` trigger immediate check + `_a`/`_b` cache-busting apply. |
| **Linux** | `timerfd_create(CLOCK_REALTIME, TFD_CLOEXEC)` with `TFD_TIMER_CANCEL_ON_SET` (fires automatically on NTP/timezone jumps!) | D-Bus `org.freedesktop.login1.Manager.PrepareForSleep(false)` triggers immediate wake reconciliation. |
| **Android** | `WallpaperService.Engine`: register dynamic `BroadcastReceiver` for `ACTION_DATE_CHANGED`, `ACTION_TIME_CHANGED`, `ACTION_TIMEZONE_CHANGED` | Also check `LocalDate.now() != lastRenderedDate` inside `onVisibilityChanged(true)` (screen unlock) — guarantees 0% background wake locks and 100% instant accuracy on unlock. |
| **iOS** | Native **Apple Shortcuts** Time-of-Day Automation (`00:01` daily or 1st of month) calling GridMat's `AppIntent` `RenderCurrentWallpaperIntent` | Instant update when opened in foreground + Shortcut automation for unattended daily/monthly refresh. |

## 2.2 State Hashing Extension
Extend `cuttingmat-core`'s `blake3` state fingerprint to include:
`blake3(display_geometry, active_mode, calendar_config, local_year, local_month, local_day_if_today_highlight_enabled, weekend_rule, oled_shift_offset)`
- If `today_highlight == false`, the hash changes **only 12 times per year** (on month rollover)—meaning 0 renders on normal days!
- If `today_highlight == true`, the hash changes once per day at `00:00:01` local time.

---

# 3. Monorepo & Antigravity Orchestrator Additions

Add these exact modules, rules, and skills into the existing **GridMat** workspace without breaking existing Cutting Mat paths:

## 3.1 New Code Modules
```text
crates/cuttingmat-core/src/
├── modes/
│   ├── cutting_mat.rs          # Existing procedural cutting mat renderer
│   └── swiss_calendar.rs       # NEW: Swiss Style 1, Style 2, Portrait, Foldable layout engine
├── calendar/
│   ├── math.rs                 # Pure Rust perpetual calendar math (days, weekends, % year, hyphenation)
│   └── locale.rs               # Bounded weekday/month strings + weekend-day config (Sat-Sun / Fri-Sat)
└── typography/
    └── wrap.rs                 # Deterministic greedy/balanced line-wrapper for inline `01, Friday/` stream
```

## 3.2 New Antigravity Rule (`.agents/rules/calendar-engine.md`)
Flat file inside `.agents/rules/` with YAML frontmatter `trigger`:
- Pure offline calendar math only (zero network NTP or external calendar API calls).
- Zero `unwrap()` on date arithmetic (handle leap years `2028-02-29`, DST 23h/25h transitions, and negative clock jumps gracefully).
- Mandatory safe-area clearance: bottom-left date stream must sit at least `max(safe_insets.bottom, 24px)` above the taskbar/dock; mobile title must clear Lock Screen clock top-inset.
- Hard glyph & string length caps (`<= 32 chars` per custom label) to prevent layout overflow or text-shaping DoS.

## 3.3 New Antigravity Specialist Skill (`.agents/skills/swiss-calendar-designer/SKILL.md`)
- **Trigger Scope:** Implementing or tuning Swiss Calendar Style 1, Style 2, Portrait Mobile, Foldable layouts, hyphenation rules (`Jan- / uary`), oversized cropped numeral geometry, inline date-stream wrapping, and temporal midnight/wake triggers.
- **Bundled Assets:**
  - `references/swiss-grid-ratios.md` (exact typographic scale ratios, line-height metrics, and margin grids across 21:9, 5K, 16:10, iPad, iPhone, and Foldable ratios)
  - `scripts/verify_calendar_dates.py` (cross-checks Rust `calendar/math.rs` outputs across 2024–2035 against Python `calendar` stdlib for zero off-by-one errors)

---

# 4. Debugging, Chaos QA & Security Hardening (Calendar Sector)

## 4.1 Automated Calendar & Visual Regression Matrix
- **Date Math Property Tests (`proptest`):** Verify every month from `2020` to `2040` for exact day counts, leap-year February (`29 Days`), accurate start/end weekday strings, accurate `Sat–Sun` and `Fri–Sat` weekend counts, and monotonic year-completion percentages.
- **Golden-Image Calendar Suite (`tests/golden/calendar/`):** Render and pixel-diff all 6 target form factors (`5120×2160` 21:9, `5120×2880` 5K, `3456×2234` MacBook, `2732×2248` iPad, `1320×2868` iPhone w/ Dynamic Island, `2670×1878` Foldable Duo) in both Style 1 and Style 2, Flat and Shadowed.
- **Temporal Chaos Tests (`tests/chaos/calendar/`):**
  - Simulated laptop sleep on `2027-01-31 23:55` → wake on `2027-02-01 08:15` (asserts instant rollover to `Issue 02 / 2027` within 300 ms of wake event).
  - Simulated DST spring-forward (23-hour day) and fall-back (25-hour day) — asserts midnight timer never double-fires or misses a day.
  - Simulated hostile system clock jump (`1970-01-01` or `2099-12-31`) — asserts zero panic and valid render.
- **Diagnostic Dump (`gridmat diag --export`):** Extend output with `active_mode`, `local_date`, `timezone_offset`, `next_midnight_timer_utc`, `calendar_style`, and `weekend_rule`.

## 4.2 Security & Vulnerability Hardening (Calendar Addition)
- **Zero Format-String Injection:** Never pass user-editable strings into `strftime`-style formatters; use typed enum templates only (`DateFormat::SlashInline`, `MonthLabel::Full`, `MonthLabel::Hyphenated`).
- **Text-Shaping / Glyph Cache DoS Prevention:** Clamp custom font sizes (`8px..=420px`), cap custom locale strings to `<= 32` UTF-8 scalar values, and strip control/bidi-override characters (`U+202A..U+202E`, `U+2066..U+2069`) before rasterizing.
- **Zero Calendar/PII Permission Creep:** Never request OS Calendar (`READ_CALENDAR` / `EKEventStore`) or Location permissions—all date math runs 100% locally from standard OS wall-clock time.

---

# 5. Ready-to-Paste Antigravity Orchestrator Addition Prompt

Paste this directly into your existing **GridMat** Antigravity conversation (after `SPEC.md` is loaded) with this file saved as `SPEC_CALENDAR_ADDITION.md`:

```text
Add the **Swiss Typographic Calendar Engine** defined in `SPEC_CALENDAR_ADDITION.md` as a first-class mode inside our existing **GridMat** project without breaking any existing Cutting Mat features, resource budgets, or security invariants.

Execute in verified phases:

1. **Governance & Skill Addition:**
   - Create `.agents/rules/calendar-engine.md` (flat rule with YAML `trigger` frontmatter) and `.agents/skills/swiss-calendar-designer/SKILL.md` (with `references/swiss-grid-ratios.md` and `scripts/verify_calendar_dates.py`).

2. **Core Perpetual Calendar & Swiss Renderer (`cuttingmat-core`):**
   - Implement `calendar/math.rs`, `calendar/locale.rs` (supporting `Sat–Sun` and `Fri–Sat` weekend rules), `typography/wrap.rs`, and `modes/swiss_calendar.rs` (`#![forbid(unsafe_code)]`).
   - Support Style 1 (Geometric Crop + full faint grid), Style 2 (Editorial Ruled + large upright bottom-right month numeral), Portrait Mobile (hyphenated `Jan- / uary`, lock-screen clock safe-area, no date stream), and Foldable/Tablet adaptive layouts, plus Flat vs. Diagonal Dappled Shadow modes, Swiss Vermilion / Forest Green / Black+Accent / OLED Black palettes, and optional Live Today Highlight.
   - Extend `blake3` state hashing to include calendar state so static-month mode renders at most 12 times/year.

3. **Unbreakable Midnight, Timezone & Wake Sync (`cuttingmat-desktop`, `mobile/android`, `mobile/ios`):**
   - Add zero-polling midnight timers and sleep/wake/timezone listeners: Windows (`CreateWaitableTimerExW` + `WM_TIMECHANGE` + `PBT_APMRESUMEAUTOMATIC`), macOS (`DispatchSourceTimer` + `NSCalendarDayChanged` + `didWakeNotification`), Linux (`timerfd` with `TFD_TIMER_CANCEL_ON_SET` + `login1` wake), Android (`ACTION_DATE_CHANGED` / `ACTION_TIMEZONE_CHANGED` + `onVisibilityChanged` check), and iOS (`AppIntent` for `00:01` Shortcuts automation).

4. **Verification, Chaos & Security Audit:**
   - Cross-verify 2020–2040 calendar math via `scripts/verify_calendar_dates.py`, pass golden-image tests across all 6 form factors (21:9, 5K, MacBook, iPad, iPhone, Foldable Duo), pass sleep-across-month-rollover and DST chaos tests, and confirm zero new dangerous permissions, zero `unsafe` in core, and 4K render latency < 60 ms.
```
