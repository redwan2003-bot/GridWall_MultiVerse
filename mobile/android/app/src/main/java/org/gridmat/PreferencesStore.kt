package org.gridmat

import android.content.Context
import android.content.SharedPreferences

/**
 * Persists user-selected GridMat preferences strictly inside app-private MODE_PRIVATE storage.
 * Zero backup, zero external storage, and zero network sync.
 */
data class GridMatPrefs(
    val paletteId: String = DEFAULT_PALETTE_ID,
    val lightPaletteId: String = "warm_studio_cream",
    val darkPaletteId: String = DEFAULT_PALETTE_ID,
    val themeModeName: String = THEME_MODE_MANUAL, // "MANUAL" or "AUTO_OS"
    val visualModeName: String = "FLAT",
    val shadowProfileName: String = "WINDOW_BLINDS",
    val shadowOpacity: Float = 0.28f,
    val grainOpacity: Float = 0.025f,
    val measurementSystemName: String = "METRIC",
    val alignmentModeName: String = "PIXEL_PERFECT_SYMMETRIC",
    val gridVariantName: String = "LINES",
    val targetCellPx: Int = 0, // 0 = auto density-scaled cell spacing
    val rulerPlacementName: String = "ALL_FOUR", // "ALL_FOUR", "TOP_LEFT", "NONE"
    val showAngleGuides: Boolean = true,
    val showCenterCrosshair: Boolean = true,
    val oledShiftEnabled: Boolean = true,
    val oledMaxShiftPx: Int = 4,
    val creditCardWidthPx: Double = 0.0, // 0.0 disables manual override
    val cornerStamp: String = "",
    val lastHashHex: String = "",
    val appModeName: String = "CUTTING_MAT", // "CUTTING_MAT", "SWISS_CALENDAR", "HYBRID"
    val calendarStyleName: String = "AUTO", // "AUTO", "STYLE_1", "STYLE_2", "PORTRAIT", "FOLDABLE"
    val weekendRuleName: String = "SAT_SUN", // "SAT_SUN", "FRI_SAT"
    val todayHighlight: Boolean = false,
    val progressModeName: String = "MONTHLY_RANGE", // "MONTHLY_RANGE", "LIVE_EXACT"
    val showClock: Boolean = false,
    val clock24h: Boolean = false,
) {
    companion object {
        const val DEFAULT_PALETTE_ID = "classic_craft_green"
        const val THEME_MODE_MANUAL = "MANUAL"
        const val THEME_MODE_AUTO_OS = "AUTO_OS"
    }
}

class PreferencesStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun load(): GridMatPrefs {
        val rawPalette = prefs.getString(KEY_PALETTE_ID, GridMatPrefs.DEFAULT_PALETTE_ID)
            ?: GridMatPrefs.DEFAULT_PALETTE_ID
        val rawLightPalette = prefs.getString(KEY_LIGHT_PALETTE_ID, "warm_studio_cream")
            ?: "warm_studio_cream"
        val rawDarkPalette = prefs.getString(KEY_DARK_PALETTE_ID, rawPalette) ?: rawPalette
        val rawThemeMode = prefs.getString(KEY_THEME_MODE, GridMatPrefs.THEME_MODE_MANUAL)
            ?: GridMatPrefs.THEME_MODE_MANUAL
        val rawTargetCell = prefs.getInt(KEY_TARGET_CELL_PX, 0)
        val schemaVersion = prefs.getInt(KEY_SCHEMA_VERSION, 1)

        // One-time v1 -> v2 migration: older installs stored AUTO_OS + dark_palette="classic_craft_green",
        // which caused palette swatch taps to appear stuck, and hardcoded tiny 64 px cells on HiDPI phones.
        val migratedThemeMode: String
        val migratedDarkPalette: String
        val migratedTargetCell: Int
        if (schemaVersion < CURRENT_SCHEMA_VERSION) {
            migratedThemeMode = GridMatPrefs.THEME_MODE_MANUAL
            migratedDarkPalette = rawPalette
            migratedTargetCell = if (rawTargetCell == 64) 0 else rawTargetCell
            prefs.edit()
                .putString(KEY_THEME_MODE, migratedThemeMode)
                .putString(KEY_DARK_PALETTE_ID, migratedDarkPalette)
                .putInt(KEY_TARGET_CELL_PX, migratedTargetCell)
                .putInt(KEY_SCHEMA_VERSION, CURRENT_SCHEMA_VERSION)
                .apply()
        } else {
            migratedThemeMode = if (rawThemeMode == GridMatPrefs.THEME_MODE_AUTO_OS) {
                GridMatPrefs.THEME_MODE_AUTO_OS
            } else {
                GridMatPrefs.THEME_MODE_MANUAL
            }
            migratedDarkPalette = rawDarkPalette
            migratedTargetCell = rawTargetCell
        }

        val clampedCell = if (migratedTargetCell <= 0) 0 else migratedTargetCell.coerceIn(8, 512)

        return GridMatPrefs(
            paletteId = rawPalette,
            lightPaletteId = rawLightPalette,
            darkPaletteId = migratedDarkPalette,
            themeModeName = migratedThemeMode,
            visualModeName = prefs.getString(KEY_VISUAL_MODE, "FLAT") ?: "FLAT",
            shadowProfileName = prefs.getString(KEY_SHADOW_PROFILE, "WINDOW_BLINDS")
                ?: "WINDOW_BLINDS",
            shadowOpacity = prefs.getFloat(KEY_SHADOW_OPACITY, 0.28f).coerceIn(0f, 1f),
            grainOpacity = prefs.getFloat(KEY_GRAIN_OPACITY, 0.025f).coerceIn(0f, 0.04f),
            measurementSystemName = prefs.getString(KEY_MEASUREMENT_SYSTEM, "METRIC") ?: "METRIC",
            alignmentModeName = prefs.getString(KEY_ALIGNMENT_MODE, "PIXEL_PERFECT_SYMMETRIC")
                ?: "PIXEL_PERFECT_SYMMETRIC",
            gridVariantName = prefs.getString(KEY_GRID_VARIANT, "LINES") ?: "LINES",
            targetCellPx = clampedCell,
            rulerPlacementName = prefs.getString(KEY_RULER_PLACEMENT, "ALL_FOUR") ?: "ALL_FOUR",
            showAngleGuides = prefs.getBoolean(KEY_SHOW_ANGLE_GUIDES, true),
            showCenterCrosshair = prefs.getBoolean(KEY_SHOW_CENTER_CROSSHAIR, true),
            oledShiftEnabled = prefs.getBoolean(KEY_OLED_SHIFT_ENABLED, true),
            oledMaxShiftPx = prefs.getInt(KEY_OLED_MAX_SHIFT_PX, 4).coerceIn(0, 6),
            creditCardWidthPx = java.lang.Double.longBitsToDouble(
                prefs.getLong(KEY_CARD_WIDTH_BITS, java.lang.Double.doubleToRawLongBits(0.0))
            ).let { if (it.isFinite() && it >= 0.0) it else 0.0 },
            cornerStamp = (prefs.getString(KEY_CORNER_STAMP, "") ?: "").take(64),
            lastHashHex = prefs.getString(KEY_LAST_HASH_HEX, "") ?: "",
            appModeName = prefs.getString(KEY_APP_MODE, "CUTTING_MAT") ?: "CUTTING_MAT",
            calendarStyleName = prefs.getString(KEY_CALENDAR_STYLE, "AUTO") ?: "AUTO",
            weekendRuleName = prefs.getString(KEY_WEEKEND_RULE, "SAT_SUN") ?: "SAT_SUN",
            todayHighlight = prefs.getBoolean(KEY_TODAY_HIGHLIGHT, false),
            progressModeName = prefs.getString(KEY_PROGRESS_MODE, "MONTHLY_RANGE")
                ?: "MONTHLY_RANGE",
            showClock = prefs.getBoolean(KEY_SHOW_CLOCK, false),
            clock24h = prefs.getBoolean(KEY_CLOCK_24H, false),
        )
    }

    fun save(value: GridMatPrefs) {
        val normalizedCell = if (value.targetCellPx <= 0) 0 else value.targetCellPx.coerceIn(8, 512)
        prefs.edit()
            .putInt(KEY_SCHEMA_VERSION, CURRENT_SCHEMA_VERSION)
            .putString(KEY_PALETTE_ID, value.paletteId)
            .putString(KEY_LIGHT_PALETTE_ID, value.lightPaletteId)
            .putString(KEY_DARK_PALETTE_ID, value.darkPaletteId)
            .putString(
                KEY_THEME_MODE,
                if (value.themeModeName == GridMatPrefs.THEME_MODE_AUTO_OS) {
                    GridMatPrefs.THEME_MODE_AUTO_OS
                } else {
                    GridMatPrefs.THEME_MODE_MANUAL
                }
            )
            .putString(KEY_VISUAL_MODE, value.visualModeName)
            .putString(KEY_SHADOW_PROFILE, value.shadowProfileName)
            .putFloat(KEY_SHADOW_OPACITY, value.shadowOpacity.coerceIn(0f, 1f))
            .putFloat(KEY_GRAIN_OPACITY, value.grainOpacity.coerceIn(0f, 0.04f))
            .putString(KEY_MEASUREMENT_SYSTEM, value.measurementSystemName)
            .putString(KEY_ALIGNMENT_MODE, value.alignmentModeName)
            .putString(KEY_GRID_VARIANT, value.gridVariantName)
            .putInt(KEY_TARGET_CELL_PX, normalizedCell)
            .putString(KEY_RULER_PLACEMENT, value.rulerPlacementName)
            .putBoolean(KEY_SHOW_ANGLE_GUIDES, value.showAngleGuides)
            .putBoolean(KEY_SHOW_CENTER_CROSSHAIR, value.showCenterCrosshair)
            .putBoolean(KEY_OLED_SHIFT_ENABLED, value.oledShiftEnabled)
            .putInt(KEY_OLED_MAX_SHIFT_PX, value.oledMaxShiftPx.coerceIn(0, 6))
            .putLong(
                KEY_CARD_WIDTH_BITS,
                java.lang.Double.doubleToRawLongBits(
                    if (value.creditCardWidthPx.isFinite() && value.creditCardWidthPx >= 0.0) {
                        value.creditCardWidthPx
                    } else {
                        0.0
                    }
                )
            )
            .putString(KEY_CORNER_STAMP, value.cornerStamp.take(64))
            .putString(KEY_LAST_HASH_HEX, value.lastHashHex)
            .putString(KEY_APP_MODE, value.appModeName)
            .putString(KEY_CALENDAR_STYLE, value.calendarStyleName)
            .putString(KEY_WEEKEND_RULE, value.weekendRuleName)
            .putBoolean(KEY_TODAY_HIGHLIGHT, value.todayHighlight)
            .putString(KEY_PROGRESS_MODE, value.progressModeName)
            .putBoolean(KEY_SHOW_CLOCK, value.showClock)
            .putBoolean(KEY_CLOCK_24H, value.clock24h)
            .apply()
    }

    fun registerListener(listener: SharedPreferences.OnSharedPreferenceChangeListener) {
        prefs.registerOnSharedPreferenceChangeListener(listener)
    }

    fun unregisterListener(listener: SharedPreferences.OnSharedPreferenceChangeListener) {
        prefs.unregisterOnSharedPreferenceChangeListener(listener)
    }

    fun saveLastHash(bytes: ByteArray?) {
        val hex = bytes?.joinToString("") { "%02x".format(it) } ?: ""
        prefs.edit().putString(KEY_LAST_HASH_HEX, hex).apply()
    }

    companion object {
        const val PREFS_NAME = "gridmat_prefs"
        private const val CURRENT_SCHEMA_VERSION = 2
        private const val KEY_SCHEMA_VERSION = "prefs_schema_version"
        private const val KEY_PALETTE_ID = "palette_id"
        private const val KEY_LIGHT_PALETTE_ID = "light_palette_id"
        private const val KEY_DARK_PALETTE_ID = "dark_palette_id"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_VISUAL_MODE = "visual_mode"
        private const val KEY_SHADOW_PROFILE = "shadow_profile"
        private const val KEY_SHADOW_OPACITY = "shadow_opacity"
        private const val KEY_GRAIN_OPACITY = "grain_opacity"
        private const val KEY_MEASUREMENT_SYSTEM = "measurement_system"
        private const val KEY_ALIGNMENT_MODE = "alignment_mode"
        private const val KEY_GRID_VARIANT = "grid_variant"
        private const val KEY_TARGET_CELL_PX = "target_cell_px"
        private const val KEY_RULER_PLACEMENT = "ruler_placement"
        private const val KEY_SHOW_ANGLE_GUIDES = "show_angle_guides"
        private const val KEY_SHOW_CENTER_CROSSHAIR = "show_center_crosshair"
        private const val KEY_OLED_SHIFT_ENABLED = "oled_shift_enabled"
        private const val KEY_OLED_MAX_SHIFT_PX = "oled_max_shift_px"
        private const val KEY_CARD_WIDTH_BITS = "card_width_bits"
        private const val KEY_CORNER_STAMP = "corner_stamp"
        internal const val KEY_LAST_HASH_HEX = "last_hash_hex"
        private const val KEY_APP_MODE = "app_mode"
        private const val KEY_CALENDAR_STYLE = "calendar_style"
        private const val KEY_WEEKEND_RULE = "weekend_rule"
        private const val KEY_TODAY_HIGHLIGHT = "today_highlight"
        private const val KEY_PROGRESS_MODE = "progress_mode"
        private const val KEY_SHOW_CLOCK = "show_clock"
        private const val KEY_CLOCK_24H = "clock_24h"
    }
}
