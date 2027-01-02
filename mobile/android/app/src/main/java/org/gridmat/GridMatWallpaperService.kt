package org.gridmat

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.SharedPreferences
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.service.wallpaper.WallpaperService
import android.util.DisplayMetrics
import android.util.Log
import android.view.SurfaceHolder
import android.view.WindowInsets
import android.view.WindowManager
import uniffi.cuttingmat_ffi.FfiAlignmentMode
import uniffi.cuttingmat_ffi.FfiAppMode
import uniffi.cuttingmat_ffi.FfiCalendarConfig
import uniffi.cuttingmat_ffi.FfiCalendarStyle
import uniffi.cuttingmat_ffi.FfiDisplayGeometry
import uniffi.cuttingmat_ffi.FfiException
import uniffi.cuttingmat_ffi.FfiGridVariant
import uniffi.cuttingmat_ffi.FfiMatConfig
import uniffi.cuttingmat_ffi.FfiMeasurementSystem
import uniffi.cuttingmat_ffi.FfiOledShiftConfig
import uniffi.cuttingmat_ffi.FfiRenderStatus
import uniffi.cuttingmat_ffi.FfiRulerPlacement
import uniffi.cuttingmat_ffi.FfiRuntimeState
import uniffi.cuttingmat_ffi.FfiSafeInsets
import uniffi.cuttingmat_ffi.FfiShadowProfile
import uniffi.cuttingmat_ffi.FfiThemeMode
import uniffi.cuttingmat_ffi.FfiVisualMode
import uniffi.cuttingmat_ffi.FfiWeekendRule
import uniffi.cuttingmat_ffi.FfiYearProgressMode
import uniffi.cuttingmat_ffi.defaultMatConfig
import uniffi.cuttingmat_ffi.renderRgbaIfChanged
import java.nio.ByteBuffer
import java.util.Calendar
import java.util.TimeZone
import java.util.concurrent.CopyOnWriteArraySet
import kotlin.math.max
import kotlin.math.roundToInt

internal fun pruneTempCache(context: Context) {
    val dir = context.cacheDir ?: return
    val files = dir.listFiles() ?: return
    for (f in files) {
        if (f.isFile) {
            try {
                f.delete()
            } catch (_: SecurityException) {
                // Best-effort cleanup of stale temp files.
            }
        }
    }
}

internal object GridMatDisplayQueries {
    fun queryDisplayGeometry(
        context: Context,
        surfaceWidthOverride: Int = 0,
        surfaceHeightOverride: Int = 0,
    ): FfiDisplayGeometry? {
        val windowManager = context.getSystemService(WindowManager::class.java) ?: return null
        val metrics = DisplayMetrics()
        @Suppress("DEPRECATION")
        windowManager.defaultDisplay?.getRealMetrics(metrics)

        val boundsWidth: Int
        val boundsHeight: Int
        val safeInsets: FfiSafeInsets

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val windowMetrics = windowManager.currentWindowMetrics
            val rect = windowMetrics.bounds
            boundsWidth = rect.width()
            boundsHeight = rect.height()
            val insets = windowMetrics.windowInsets.getInsetsIgnoringVisibility(
                WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
            )
            safeInsets = FfiSafeInsets(
                top = insets.top.coerceAtLeast(0).toUInt(),
                right = insets.right.coerceAtLeast(0).toUInt(),
                bottom = insets.bottom.coerceAtLeast(0).toUInt(),
                left = insets.left.coerceAtLeast(0).toUInt(),
            )
        } else {
            boundsWidth = metrics.widthPixels
            boundsHeight = metrics.heightPixels
            safeInsets = FfiSafeInsets(top = 0u, right = 0u, bottom = 0u, left = 0u)
        }

        val width = max(if (surfaceWidthOverride > 0) surfaceWidthOverride else boundsWidth, 0)
        val height = max(if (surfaceHeightOverride > 0) surfaceHeightOverride else boundsHeight, 0)
        if (width <= 0 || height <= 0) return null

        val xdpi = metrics.xdpi.toDouble()
        val ydpi = metrics.ydpi.toDouble()
        val edidWidthMm = if (xdpi.isFinite() && xdpi in 40.0..800.0) {
            (width / xdpi) * 25.4
        } else {
            null
        }
        val edidHeightMm = if (ydpi.isFinite() && ydpi in 40.0..800.0) {
            (height / ydpi) * 25.4
        } else {
            null
        }

        @Suppress("DEPRECATION")
        val displayId = windowManager.defaultDisplay?.displayId ?: 0
        val densityScale = metrics.density.coerceIn(0.25f, 8.0f)

        return FfiDisplayGeometry(
            monitorId = "android-display-$displayId",
            widthPx = width.toUInt(),
            heightPx = height.toUInt(),
            scaleFactor = densityScale,
            edidWidthMm = edidWidthMm,
            edidHeightMm = edidHeightMm,
            safeInsets = safeInsets,
            dpiOverride = null,
            isOled = true,
        )
    }
}

internal object GridMatConfigMapper {
    fun resolveAutoCellPx(density: Float): Int {
        val safeDensity = if (density.isFinite()) density.coerceIn(0.5f, 8.0f) else 2.625f
        return (48f * safeDensity).roundToInt().coerceIn(64, 256)
    }

    fun toFfiConfig(prefs: GridMatPrefs, density: Float): FfiMatConfig {
        val base = defaultMatConfig()
        val safeDensity = if (density.isFinite()) density.coerceIn(0.5f, 8.0f) else 2.625f
        val visualMode = when (prefs.visualModeName) {
            "FULL_SHADOW" -> FfiVisualMode.FULL_SHADOW
            else -> FfiVisualMode.FLAT
        }
        val shadowProfile = when (prefs.shadowProfileName) {
            "BOTANICAL_CANOPY" -> FfiShadowProfile.BOTANICAL_CANOPY
            "STUDIO_VIGNETTE" -> FfiShadowProfile.STUDIO_VIGNETTE
            "DIAGONAL_DAPPLED" -> FfiShadowProfile.DIAGONAL_DAPPLED
            else -> FfiShadowProfile.WINDOW_BLINDS
        }
        val appMode = when (prefs.appModeName) {
            "SWISS_CALENDAR" -> FfiAppMode.SWISS_CALENDAR
            "HYBRID" -> FfiAppMode.HYBRID
            else -> FfiAppMode.CUTTING_MAT
        }
        val calendarStyle = when (prefs.calendarStyleName) {
            "STYLE_1" -> FfiCalendarStyle.STYLE1_GEOMETRIC_CROP
            "STYLE_2" -> FfiCalendarStyle.STYLE2_EDITORIAL_RULED
            "PORTRAIT" -> FfiCalendarStyle.PORTRAIT_MOBILE
            "FOLDABLE" -> FfiCalendarStyle.FOLDABLE_TABLET
            else -> FfiCalendarStyle.AUTO
        }
        val weekendRule = when (prefs.weekendRuleName) {
            "FRI_SAT" -> FfiWeekendRule.FRI_SAT
            else -> FfiWeekendRule.SAT_SUN
        }
        val progressMode = when (prefs.progressModeName) {
            "LIVE_EXACT" -> FfiYearProgressMode.LIVE_EXACT
            else -> FfiYearProgressMode.MONTHLY_RANGE
        }
        val tzOffsetMinutes = (TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000)
            .coerceIn(-720, 840)
        val themeMode = if (prefs.themeModeName == GridMatPrefs.THEME_MODE_AUTO_OS) {
            FfiThemeMode.AUTO_OS
        } else {
            // In Manual mode, core's ThemeMode.Dark always resolves strictly from `paletteId`.
            FfiThemeMode.DARK
        }
        val alignmentMode = when (prefs.alignmentModeName) {
            "PHYSICAL_ONE_TO_ONE" -> FfiAlignmentMode.PHYSICAL_ONE_TO_ONE
            else -> FfiAlignmentMode.PIXEL_PERFECT_SYMMETRIC
        }
        val gridVariant = when (prefs.gridVariantName) {
            "CROSSHAIRS" -> FfiGridVariant.CROSSHAIRS
            "DOTS" -> FfiGridVariant.DOTS
            else -> FfiGridVariant.LINES
        }
        val measurementSystem = when (prefs.measurementSystemName) {
            "IMPERIAL" -> FfiMeasurementSystem.IMPERIAL
            else -> FfiMeasurementSystem.METRIC
        }
        val rulerPlacement = when (prefs.rulerPlacementName) {
            "TOP_LEFT" -> FfiRulerPlacement.TOP_LEFT
            "NONE" -> FfiRulerPlacement.NONE
            else -> FfiRulerPlacement.ALL_FOUR
        }
        val resolvedCellPx = if (prefs.targetCellPx > 0) {
            prefs.targetCellPx.coerceIn(8, 512)
        } else {
            resolveAutoCellPx(safeDensity)
        }
        val userPaddingPx = (14f * safeDensity).roundToInt().coerceIn(24, 72).toUInt()
        val stamp = prefs.cornerStamp.trim().takeIf { it.isNotEmpty() }
        val cardWidth = prefs.creditCardWidthPx.takeIf { it.isFinite() && it > 0.0 }

        return base.copy(
            visualMode = visualMode,
            shadowProfile = shadowProfile,
            shadowOpacity = prefs.shadowOpacity.coerceIn(0f, 1f),
            grainOpacity = prefs.grainOpacity.coerceIn(0f, 0.04f),
            paletteId = prefs.paletteId,
            lightPaletteId = prefs.lightPaletteId,
            darkPaletteId = if (themeMode == FfiThemeMode.AUTO_OS) prefs.darkPaletteId else prefs.paletteId,
            themeMode = themeMode,
            alignmentMode = alignmentMode,
            targetCellPx = resolvedCellPx.toUInt(),
            gridVariant = gridVariant,
            measurementSystem = measurementSystem,
            rulerPlacement = rulerPlacement,
            showAngleGuides = prefs.showAngleGuides,
            showCenterCrosshair = prefs.showCenterCrosshair,
            userPaddingPx = userPaddingPx,
            cornerStamp = stamp,
            oledShift = FfiOledShiftConfig(
                enabled = prefs.oledShiftEnabled,
                maxShiftPx = prefs.oledMaxShiftPx.coerceIn(0, 6).toUInt(),
                intervalSecs = 1800uL,
            ),
            creditCardWidthPx = cardWidth,
            dpiAwareChrome = true,
            appMode = appMode,
            calendar = FfiCalendarConfig(
                style = calendarStyle,
                weekendRule = weekendRule,
                showTodayHighlight = prefs.todayHighlight,
                showDateStreamOnTablet = false,
                progressMode = progressMode,
                tzOffsetMinutes = tzOffsetMinutes,
                showClock = prefs.showClock,
                clock24h = prefs.clock24h,
            ),
        )
    }
}

/**
 * Strictly event-driven Android WallpaperService.
 *
 * Redraws occur solely on surface/size/visibility transitions, display topology
 * changes (foldable inner/cover switch or DPI change), configuration changes
 * (dark mode, orientation, power-saver state), and user preference edits.
 * Zero idle animation loops or periodic timers run in the background.
 */
class GridMatWallpaperService : WallpaperService() {

    private val activeEngines = CopyOnWriteArraySet<GridMatEngine>()

    override fun onCreateEngine(): Engine = GridMatEngine()

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        for (engine in activeEngines) {
            engine.markDirtyAndRedrawIfVisible("config_changed")
        }
    }

    inner class GridMatEngine : Engine() {
        private lateinit var prefsStore: PreferencesStore
        private lateinit var displayManager: DisplayManager
        private lateinit var powerManager: PowerManager

        private var reusableBitmap: Bitmap? = null
        private var lastHash: ByteArray? = null
        private var lastRenderedDateKey: Int = 0
        private var lastRenderedMinuteKey: Long = -1L
        private var timeTickRegistered: Boolean = false
        private var surfaceWidth: Int = 0
        private var surfaceHeight: Int = 0
        private var isVisibleState: Boolean = false
        private var isDirty: Boolean = true
        private val blitPaint = Paint()

        private val timeTickReceiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                if (intent?.action == Intent.ACTION_TIME_TICK) {
                    markDirtyAndRedrawIfVisible("time_tick")
                }
            }
        }

        private fun syncTimeTickRegistration(wantClock: Boolean) {
            val shouldRegister = isVisibleState && wantClock
            if (shouldRegister && !timeTickRegistered) {
                val filter = IntentFilter(Intent.ACTION_TIME_TICK)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    registerReceiver(timeTickReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
                } else {
                    registerReceiver(timeTickReceiver, filter)
                }
                timeTickRegistered = true
            } else if (!shouldRegister && timeTickRegistered) {
                try {
                    unregisterReceiver(timeTickReceiver)
                } catch (_: IllegalArgumentException) {
                    // Already unregistered during teardown.
                }
                timeTickRegistered = false
            }
        }

        private val dateChangeReceiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                val action = intent?.action ?: return
                if (action == Intent.ACTION_DATE_CHANGED
                    || action == Intent.ACTION_TIME_CHANGED
                    || action == Intent.ACTION_TIMEZONE_CHANGED
                ) {
                    markDirtyAndRedrawIfVisible("temporal_$action")
                }
            }
        }

        private fun currentLocalDateKey(): Int {
            val cal = Calendar.getInstance()
            return cal.get(Calendar.YEAR) * 10_000 +
                (cal.get(Calendar.MONTH) + 1) * 100 +
                cal.get(Calendar.DAY_OF_MONTH)
        }

        private val displayListener = object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) {
                markDirtyAndRedrawIfVisible("display_added")
            }

            override fun onDisplayRemoved(displayId: Int) {
                // No-op for removed secondary display.
            }

            override fun onDisplayChanged(displayId: Int) {
                markDirtyAndRedrawIfVisible("display_changed")
            }
        }

        private val prefListener = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
            // Ignore our own hash persistence to avoid a redundant second redraw pass.
            if (key == PreferencesStore.KEY_LAST_HASH_HEX) {
                return@OnSharedPreferenceChangeListener
            }
            syncTimeTickRegistration(prefsStore.load().showClock)
            markDirtyAndRedrawIfVisible("prefs_updated")
        }

        override fun onCreate(surfaceHolder: SurfaceHolder) {
            super.onCreate(surfaceHolder)
            prefsStore = PreferencesStore(applicationContext)
            displayManager = getSystemService(DisplayManager::class.java)
            powerManager = getSystemService(PowerManager::class.java)

            displayManager.registerDisplayListener(displayListener, null)
            prefsStore.registerListener(prefListener)
            val dateFilter = IntentFilter().apply {
                addAction(Intent.ACTION_DATE_CHANGED)
                addAction(Intent.ACTION_TIME_CHANGED)
                addAction(Intent.ACTION_TIMEZONE_CHANGED)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(dateChangeReceiver, dateFilter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                registerReceiver(dateChangeReceiver, dateFilter)
            }
            activeEngines.add(this)
            isDirty = true
            Log.i(TAG, "engine_created")
        }

        override fun onDestroy() {
            activeEngines.remove(this)
            displayManager.unregisterDisplayListener(displayListener)
            prefsStore.unregisterListener(prefListener)
            syncTimeTickRegistration(false)
            try {
                unregisterReceiver(dateChangeReceiver)
            } catch (_: IllegalArgumentException) {
                // Already unregistered during teardown.
            }
            reusableBitmap?.recycle()
            reusableBitmap = null
            super.onDestroy()
        }

        override fun onSurfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            super.onSurfaceChanged(holder, format, width, height)
            if (width > 0 && height > 0) {
                surfaceWidth = width
                surfaceHeight = height
                isDirty = true
                renderIfNeeded("surface_changed")
            }
        }

        override fun onDesiredSizeChanged(desiredWidth: Int, desiredHeight: Int) {
            super.onDesiredSizeChanged(desiredWidth, desiredHeight)
            isDirty = true
            if (isVisibleState) {
                renderIfNeeded("desired_size_changed")
            }
        }

        override fun onVisibilityChanged(visible: Boolean) {
            super.onVisibilityChanged(visible)
            isVisibleState = visible
            val prefs = prefsStore.load()
            syncTimeTickRegistration(prefs.showClock)
            if (visible) {
                // Guarantee 0% wake locks and instant accuracy on unlock across midnight/travel/minute ticks.
                val nowMinute = System.currentTimeMillis() / 60_000L
                if (currentLocalDateKey() != lastRenderedDateKey ||
                    (prefs.showClock && nowMinute != lastRenderedMinuteKey)
                ) {
                    isDirty = true
                }
                if (isDirty) {
                    renderIfNeeded("visibility_dirty")
                }
            }
        }

        override fun onOffsetsChanged(
            xOffset: Float,
            yOffset: Float,
            xOffsetStep: Float,
            yOffsetStep: Float,
            xPixelOffset: Int,
            yPixelOffset: Int,
        ) {
            // Intentionally ignored unless dirty to maintain zero idle redraws.
            if (isVisibleState && isDirty) {
                renderIfNeeded("offsets_dirty")
            }
        }

        fun markDirtyAndRedrawIfVisible(reason: String) {
            isDirty = true
            if (isVisibleState) {
                renderIfNeeded(reason)
            }
        }

        private fun renderIfNeeded(reason: String) {
            val holder = surfaceHolder ?: return
            val metrics = GridMatDisplayQueries.queryDisplayGeometry(
                context = applicationContext,
                surfaceWidthOverride = surfaceWidth,
                surfaceHeightOverride = surfaceHeight,
            ) ?: return
            val prefs = prefsStore.load()
            syncTimeTickRegistration(prefs.showClock)
            val config = GridMatConfigMapper.toFfiConfig(prefs, metrics.scaleFactor)
            val runtime = queryRuntimeState()

            val result = try {
                renderRgbaIfChanged(
                    display = metrics,
                    config = config,
                    runtime = runtime,
                    lastHash = lastHash,
                )
            } catch (err: FfiException) {
                Log.w(TAG, "render_error reason=$reason kind=${err.javaClass.simpleName}")
                return
            }

            if (result.status == FfiRenderStatus.UNCHANGED) {
                isDirty = false
                if (reusableBitmap != null) {
                    drawBitmap(holder, reusableBitmap)
                }
                return
            }

            val width = result.widthPx.toInt()
            val height = result.heightPx.toInt()
            val expectedBytes = width.toLong() * height.toLong() * 4L
            if (width <= 0 || height <= 0 || result.pixelsOrPng.size.toLong() != expectedBytes) {
                Log.w(TAG, "render_buffer_mismatch reason=$reason")
                return
            }

            val bitmap = ensureBitmap(width, height)
            val buffer = ByteBuffer.wrap(result.pixelsOrPng)
            bitmap.copyPixelsFromBuffer(buffer)

            lastHash = result.stateHash.copyOf()
            lastRenderedDateKey = currentLocalDateKey()
            lastRenderedMinuteKey = System.currentTimeMillis() / 60_000L
            prefsStore.saveLastHash(lastHash)
            pruneTempCache(applicationContext)
            isDirty = false

            drawBitmap(holder, bitmap)
            Log.i(
                TAG,
                "frame_rendered reason=$reason dims=${width}x${height} time_us=${result.renderTimeUs}"
            )
        }

        private fun ensureBitmap(width: Int, height: Int): Bitmap {
            val current = reusableBitmap
            if (current != null && !current.isRecycled && current.width == width && current.height == height) {
                return current
            }
            current?.recycle()
            val created = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            reusableBitmap = created
            return created
        }

        private fun drawBitmap(holder: SurfaceHolder, bitmap: Bitmap?) {
            if (bitmap == null || bitmap.isRecycled) return
            val canvas: Canvas = try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    holder.lockHardwareCanvas()
                } else {
                    holder.lockCanvas()
                }
            } catch (_: Throwable) {
                holder.lockCanvas()
            } ?: return

            try {
                val dst = Rect(0, 0, canvas.width, canvas.height)
                canvas.drawBitmap(bitmap, null, dst, blitPaint)
            } finally {
                holder.unlockCanvasAndPost(canvas)
            }
        }

        private fun queryRuntimeState(): FfiRuntimeState {
            val nightMode =
                (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
            val lowPower = powerManager.isPowerSaveMode
            val animScale = try {
                Settings.Global.getFloat(
                    contentResolver,
                    Settings.Global.ANIMATOR_DURATION_SCALE,
                    1.0f
                )
            } catch (_: Throwable) {
                1.0f
            }
            return FfiRuntimeState(
                osDarkMode = nightMode,
                timestampSecs = (System.currentTimeMillis() / 1000L).coerceAtLeast(0L).toULong(),
                reducedMotion = animScale == 0.0f,
                lowPowerMode = lowPower,
            )
        }
    }

    companion object {
        private const val TAG = "GridMatSync"
    }
}
