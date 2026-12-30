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
    val themeModeName: String = "AUTO_OS",
    val visualModeName: String = "FLAT",
    val shadowProfileName: String = "WINDOW_BLINDS",
    val shadowOpacity: Float = 0.28f,
    val grainOpacity: Float = 0.025f,
    val measurementSystemName: String = "METRIC",
    val alignmentModeName: String = "PIXEL_PERFECT_SYMMETRIC",
    val gridVariantName: String = "LINES",
    val targetCellPx: Int = 64,
    val oledShiftEnabled: Boolean = true,
    val oledMaxShiftPx: Int = 4,
    val creditCardWidthPx: Double = 0.0, // 0.0 disables manual override
    val cornerStamp: String = "",
    val lastHashHex: String = "",
) {
    companion object {
        const val DEFAULT_PALETTE_ID = "classic_craft_green"
    }
}

class PreferencesStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun load(): GridMatPrefs {
        return GridMatPrefs(
            paletteId = prefs.getString(KEY_PALETTE_ID, GridMatPrefs.DEFAULT_PALETTE_ID)
                ?: GridMatPrefs.DEFAULT_PALETTE_ID,
            lightPaletteId = prefs.getString(KEY_LIGHT_PALETTE_ID, "warm_studio_cream")
                ?: "warm_studio_cream",
            darkPaletteId = prefs.getString(KEY_DARK_PALETTE_ID, GridMatPrefs.DEFAULT_PALETTE_ID)
                ?: GridMatPrefs.DEFAULT_PALETTE_ID,
            themeModeName = prefs.getString(KEY_THEME_MODE, "AUTO_OS") ?: "AUTO_OS",
            visualModeName = prefs.getString(KEY_VISUAL_MODE, "FLAT") ?: "FLAT",
            shadowProfileName = prefs.getString(KEY_SHADOW_PROFILE, "WINDOW_BLINDS")
                ?: "WINDOW_BLINDS",
            shadowOpacity = prefs.getFloat(KEY_SHADOW_OPACITY, 0.28f).coerceIn(0f, 1f),
            grainOpacity = prefs.getFloat(KEY_GRAIN_OPACITY, 0.025f).coerceIn(0f, 0.04f),
            measurementSystemName = prefs.getString(KEY_MEASUREMENT_SYSTEM, "METRIC") ?: "METRIC",
            alignmentModeName = prefs.getString(KEY_ALIGNMENT_MODE, "PIXEL_PERFECT_SYMMETRIC")
                ?: "PIXEL_PERFECT_SYMMETRIC",
            gridVariantName = prefs.getString(KEY_GRID_VARIANT, "LINES") ?: "LINES",
            targetCellPx = prefs.getInt(KEY_TARGET_CELL_PX, 64).coerceIn(8, 512),
            oledShiftEnabled = prefs.getBoolean(KEY_OLED_SHIFT_ENABLED, true),
            oledMaxShiftPx = prefs.getInt(KEY_OLED_MAX_SHIFT_PX, 4).coerceIn(0, 6),
            creditCardWidthPx = java.lang.Double.longBitsToDouble(
                prefs.getLong(KEY_CARD_WIDTH_BITS, java.lang.Double.doubleToRawLongBits(0.0))
            ).let { if (it.isFinite() && it >= 0.0) it else 0.0 },
            cornerStamp = (prefs.getString(KEY_CORNER_STAMP, "") ?: "").take(64),
            lastHashHex = prefs.getString(KEY_LAST_HASH_HEX, "") ?: "",
        )
    }

    fun save(value: GridMatPrefs) {
        prefs.edit()
            .putString(KEY_PALETTE_ID, value.paletteId)
            .putString(KEY_LIGHT_PALETTE_ID, value.lightPaletteId)
            .putString(KEY_DARK_PALETTE_ID, value.darkPaletteId)
            .putString(KEY_THEME_MODE, value.themeModeName)
            .putString(KEY_VISUAL_MODE, value.visualModeName)
            .putString(KEY_SHADOW_PROFILE, value.shadowProfileName)
            .putFloat(KEY_SHADOW_OPACITY, value.shadowOpacity.coerceIn(0f, 1f))
            .putFloat(KEY_GRAIN_OPACITY, value.grainOpacity.coerceIn(0f, 0.04f))
            .putString(KEY_MEASUREMENT_SYSTEM, value.measurementSystemName)
            .putString(KEY_ALIGNMENT_MODE, value.alignmentModeName)
            .putString(KEY_GRID_VARIANT, value.gridVariantName)
            .putInt(KEY_TARGET_CELL_PX, value.targetCellPx.coerceIn(8, 512))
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
        private const val KEY_OLED_SHIFT_ENABLED = "oled_shift_enabled"
        private const val KEY_OLED_MAX_SHIFT_PX = "oled_max_shift_px"
        private const val KEY_CARD_WIDTH_BITS = "card_width_bits"
        private const val KEY_CORNER_STAMP = "corner_stamp"
        private const val KEY_LAST_HASH_HEX = "last_hash_hex"
    }
}
