package org.gridmat

import android.app.WallpaperManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.cuttingmat_ffi.FfiDisplayGeometry
import uniffi.cuttingmat_ffi.FfiException
import uniffi.cuttingmat_ffi.FfiPaletteInfo
import uniffi.cuttingmat_ffi.FfiRenderStatus
import uniffi.cuttingmat_ffi.FfiRuntimeState
import uniffi.cuttingmat_ffi.FfiSafeInsets
import uniffi.cuttingmat_ffi.computeCreditCardPpi
import uniffi.cuttingmat_ffi.listCuratedPalettes
import uniffi.cuttingmat_ffi.listSwissPalettes
import uniffi.cuttingmat_ffi.renderRgbaIfChanged
import java.nio.ByteBuffer
import kotlin.math.roundToInt

private const val CARD_LONG_MM = 85.60f
private const val CARD_SHORT_MM = 53.98f

class GridMatConfigActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val store = PreferencesStore(this)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    GridMatConfiguratorScreen(
                        store = store,
                        onLaunchWallpaperPicker = {
                            val intent = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER).apply {
                                putExtra(
                                    WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT,
                                    ComponentName(
                                        this@GridMatConfigActivity,
                                        GridMatWallpaperService::class.java
                                    )
                                )
                            }
                            try {
                                startActivity(intent)
                            } catch (_: ActivityNotFoundException) {
                                startActivity(Intent(WallpaperManager.ACTION_LIVE_WALLPAPER_CHOOSER))
                            }
                        },
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class, ExperimentalMaterial3Api::class)
@Composable
private fun GridMatConfiguratorScreen(
    store: PreferencesStore,
    onLaunchWallpaperPicker: () -> Unit,
) {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    val scope = rememberCoroutineScope()
    val osDark =
        (configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    var prefs by remember { mutableStateOf(store.load()) }
    val cuttingMatPalettes: List<FfiPaletteInfo> = remember { listCuratedPalettes() }
    val swissPalettes: List<FfiPaletteInfo> = remember { listSwissPalettes() }
    val palettes: List<FfiPaletteInfo> = remember(prefs.appModeName) {
        if (prefs.appModeName == "SWISS_CALENDAR") swissPalettes + cuttingMatPalettes
        else cuttingMatPalettes + swissPalettes
    }
    var previewBitmap by remember { mutableStateOf<ImageBitmap?>(null) }
    var previousRawBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var lastPreviewHash by remember { mutableStateOf<ByteArray?>(null) }
    var hudTriggerSeq by remember { mutableIntStateOf(0) }
    var hudSubtitle by remember { mutableStateOf("") }
    var showGlassHud by remember { mutableStateOf(false) }
    var showApplySheet by remember { mutableStateOf(false) }
    var isApplyingStatic by remember { mutableStateOf(false) }
    var minuteTick by remember { mutableIntStateOf(0) }

    val displayMetrics = context.resources.displayMetrics
    val deviceDisplay = remember(
        configuration.screenWidthDp,
        configuration.screenHeightDp,
        configuration.orientation,
    ) {
        GridMatDisplayQueries.queryDisplayGeometry(context) ?: FfiDisplayGeometry(
            monitorId = "android-fallback",
            widthPx = 1080u,
            heightPx = 2400u,
            scaleFactor = displayMetrics.density.coerceIn(0.25f, 8.0f),
            edidWidthMm = 70.0,
            edidHeightMm = 155.0,
            safeInsets = FfiSafeInsets(top = 96u, right = 0u, bottom = 48u, left = 0u),
            dpiOverride = null,
            isOled = true,
        )
    }
    val realW = deviceDisplay.widthPx.toInt().coerceAtLeast(1)
    val realH = deviceDisplay.heightPx.toInt().coerceAtLeast(1)
    val autoCellPx = remember(deviceDisplay.scaleFactor) {
        GridMatConfigMapper.resolveAutoCellPx(deviceDisplay.scaleFactor)
    }

    val defaultCardWidthPx = remember(displayMetrics.xdpi) {
        val dpi = if (displayMetrics.xdpi in 40f..800f) displayMetrics.xdpi.toDouble() else 393.0
        (CARD_LONG_MM.toDouble() / 25.4) * dpi
    }
    val sliderCardWidth = if (prefs.creditCardWidthPx > 0.0) {
        prefs.creditCardWidthPx.toFloat()
    } else {
        defaultCardWidthPx.toFloat()
    }
    val calibratedPpi = remember(sliderCardWidth) {
        try {
            computeCreditCardPpi(sliderCardWidth.toDouble())
        } catch (_: FfiException) {
            null
        }
    }

    fun updatePrefs(next: GridMatPrefs) {
        prefs = next
        store.save(next)
        pruneTempCache(context)
        hudSubtitle = "${realW}×${realH} · 0 old versions saved"
        hudTriggerSeq += 1
    }

    fun applyStaticWallpaper(targetFlags: Int, targetLabel: String, reserveLockClock: Boolean) {
        if (isApplyingStatic) return
        isApplyingStatic = true
        showApplySheet = false
        val targetDisplay = if (reserveLockClock) {
            val minLockTop = (realH * 0.24f).roundToInt().toUInt()
            deviceDisplay.copy(
                safeInsets = deviceDisplay.safeInsets.copy(
                    top = maxOf(deviceDisplay.safeInsets.top, minLockTop),
                )
            )
        } else {
            deviceDisplay
        }
        val prefsSnap = prefs
        scope.launch {
            val ok = withContext(Dispatchers.Default) {
                var tempBmp: Bitmap? = null
                try {
                    val runtime = FfiRuntimeState(
                        osDarkMode = osDark,
                        timestampSecs = (System.currentTimeMillis() / 1000L).coerceAtLeast(0L).toULong(),
                        reducedMotion = false,
                        lowPowerMode = false,
                    )
                    val res = renderRgbaIfChanged(
                        display = targetDisplay,
                        config = GridMatConfigMapper.toFfiConfig(prefsSnap, targetDisplay.scaleFactor),
                        runtime = runtime,
                        lastHash = null,
                    )
                    if (res.status != FfiRenderStatus.RENDERED) return@withContext false
                    val bmp = Bitmap.createBitmap(
                        res.widthPx.toInt(),
                        res.heightPx.toInt(),
                        Bitmap.Config.ARGB_8888,
                    )
                    tempBmp = bmp
                    bmp.copyPixelsFromBuffer(ByteBuffer.wrap(res.pixelsOrPng))
                    val wm = WallpaperManager.getInstance(context)
                    wm.setBitmap(bmp, null, true, targetFlags)
                    true
                } catch (_: Throwable) {
                    false
                } finally {
                    if (tempBmp != null && !tempBmp.isRecycled) {
                        tempBmp.recycle()
                    }
                }
            }
            isApplyingStatic = false
            hudSubtitle = if (ok) {
                "Applied to $targetLabel"
            } else {
                "Could not apply to $targetLabel"
            }
            hudTriggerSeq += 1
        }
    }

    LaunchedEffect(prefs.showClock) {
        while (prefs.showClock) {
            val nowMs = System.currentTimeMillis()
            val waitMs = (60_000L - (nowMs % 60_000L)).coerceAtLeast(250L)
            delay(waitMs)
            minuteTick += 1
        }
    }

    LaunchedEffect(hudTriggerSeq) {
        if (hudTriggerSeq > 0) {
            showGlassHud = true
            delay(1600)
            showGlassHud = false
        }
    }

    // Render preview at the phone's EXACT native resolution & safe insets so borders,
    // rulers, font scale, and cell count match the live wallpaper 1:1 with zero cropping.
    LaunchedEffect(prefs, osDark, deviceDisplay, minuteTick) {
        delay(50)
        val rendered = withContext(Dispatchers.Default) {
            val runtime = FfiRuntimeState(
                osDarkMode = osDark,
                timestampSecs = (System.currentTimeMillis() / 1000L).coerceAtLeast(0L).toULong(),
                reducedMotion = false,
                lowPowerMode = false,
            )
            try {
                val res = renderRgbaIfChanged(
                    display = deviceDisplay,
                    config = GridMatConfigMapper.toFfiConfig(prefs, deviceDisplay.scaleFactor),
                    runtime = runtime,
                    lastHash = lastPreviewHash,
                )
                if (res.status == FfiRenderStatus.RENDERED) {
                    val bmp = Bitmap.createBitmap(
                        res.widthPx.toInt(),
                        res.heightPx.toInt(),
                        Bitmap.Config.ARGB_8888
                    )
                    bmp.copyPixelsFromBuffer(ByteBuffer.wrap(res.pixelsOrPng))
                    Pair(bmp, res.stateHash.copyOf())
                } else {
                    null
                }
            } catch (_: FfiException) {
                null
            }
        }
        if (rendered != null) {
            val (newBmp, newHash) = rendered
            val oldBmp = previousRawBitmap
            previousRawBitmap = newBmp
            previewBitmap = newBmp.asImageBitmap()
            lastPreviewHash = newHash
            if (oldBmp != null && oldBmp !== newBmp && !oldBmp.isRecycled) {
                oldBmp.recycle()
            }
        }
    }

    val activePaletteInfo = palettes.firstOrNull { it.id == prefs.paletteId }
    val activeSwatchColor = remember(activePaletteInfo?.surfaceHex) {
        val hex = activePaletteInfo?.surfaceHex?.removePrefix("#") ?: "1F4A3C"
        try {
            Color(android.graphics.Color.parseColor("#$hex"))
        } catch (_: IllegalArgumentException) {
            Color(0xFF1F4A3C)
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .systemBarsPadding()
            .displayCutoutPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = "GridMat",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = "100% offline procedural cutting-mat wallpaper · ${realW}×${realH} · zero idle loops.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        // True native-aspect full-frame preview (shows all 4 borders & rulers with zero crop)
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(340.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(Color(0xFF101214))
                .padding(vertical = 12.dp),
            contentAlignment = Alignment.Center,
        ) {
            val aspect = (realW.toFloat() / realH.toFloat()).coerceIn(0.35f, 2.0f)
            Box(
                modifier = Modifier
                    .fillMaxHeight()
                    .aspectRatio(aspect)
                    .clip(RoundedCornerShape(14.dp))
                    .border(
                        width = 1.5.dp,
                        color = Color.White.copy(alpha = 0.22f),
                        shape = RoundedCornerShape(14.dp),
                    )
                    .background(Color(0xFF181A1C)),
                contentAlignment = Alignment.Center,
            ) {
                val img = previewBitmap
                if (img != null) {
                    Image(
                        bitmap = img,
                        contentDescription = "Full-frame GridMat live wallpaper preview",
                        contentScale = ContentScale.Fit,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Text("Rendering…", style = MaterialTheme.typography.bodySmall)
                }
            }
        }

        Button(
            onClick = { showApplySheet = true },
            enabled = !isApplyingStatic,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(if (isApplyingStatic) "Applying…" else "Apply Wallpaper")
        }

        // Mode & Swiss Typographic Calendar
        SectionTitle("Mode")
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf(
                "CUTTING_MAT" to "Cutting Mat",
                "SWISS_CALENDAR" to "Swiss Calendar",
                "HYBRID" to "Hybrid",
            ).forEach { (id, label) ->
                FilterChip(
                    selected = prefs.appModeName == id,
                    onClick = {
                        val nextPalette = if (id == "SWISS_CALENDAR" &&
                            cuttingMatPalettes.any { it.id == prefs.paletteId }
                        ) {
                            "swiss_vermilion"
                        } else {
                            prefs.paletteId
                        }
                        updatePrefs(prefs.copy(appModeName = id, paletteId = nextPalette, darkPaletteId = nextPalette))
                    },
                    label = { Text(label) },
                )
            }
        }
        if (prefs.appModeName != "CUTTING_MAT") {
            SectionTitle("Swiss Calendar")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                listOf(
                    "AUTO" to "Auto",
                    "STYLE_1" to "Style 1",
                    "STYLE_2" to "Style 2",
                    "PORTRAIT" to "Portrait",
                    "FOLDABLE" to "Foldable",
                ).forEach { (id, label) ->
                    FilterChip(
                        selected = prefs.calendarStyleName == id,
                        onClick = { updatePrefs(prefs.copy(calendarStyleName = id)) },
                        label = { Text(label) },
                    )
                }
            }
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                FilterChip(
                    selected = prefs.weekendRuleName == "SAT_SUN",
                    onClick = { updatePrefs(prefs.copy(weekendRuleName = "SAT_SUN")) },
                    label = { Text("Sat–Sun") },
                )
                FilterChip(
                    selected = prefs.weekendRuleName == "FRI_SAT",
                    onClick = { updatePrefs(prefs.copy(weekendRuleName = "FRI_SAT")) },
                    label = { Text("Fri–Sat") },
                )
                FilterChip(
                    selected = prefs.progressModeName == "MONTHLY_RANGE",
                    onClick = { updatePrefs(prefs.copy(progressModeName = "MONTHLY_RANGE")) },
                    label = { Text("Range %") },
                )
                FilterChip(
                    selected = prefs.progressModeName == "LIVE_EXACT",
                    onClick = { updatePrefs(prefs.copy(progressModeName = "LIVE_EXACT")) },
                    label = { Text("Live %") },
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Live Today Highlight", style = MaterialTheme.typography.titleSmall)
                    Text(
                        "Updates once daily at 00:00:01 local time (off = 12 renders/year).",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = prefs.todayHighlight,
                    onCheckedChange = { updatePrefs(prefs.copy(todayHighlight = it)) },
                )
            }
        }

        // Offline Zero-Loop Swiss Typographic Clock
        SectionTitle("Clock")
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Show Clock", style = MaterialTheme.typography.titleSmall)
                Text(
                    "Zero-loop wall clock synced via ACTION_TIME_TICK while visible.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Switch(
                checked = prefs.showClock,
                onCheckedChange = { updatePrefs(prefs.copy(showClock = it)) },
            )
        }
        if (prefs.showClock) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(
                    selected = !prefs.clock24h,
                    onClick = { updatePrefs(prefs.copy(clock24h = false)) },
                    label = { Text("12-Hour (AM/PM)") },
                )
                FilterChip(
                    selected = prefs.clock24h,
                    onClick = { updatePrefs(prefs.copy(clock24h = true)) },
                    label = { Text("24-Hour") },
                )
            }
        }

        // Palette & Theme Mode
        SectionTitle("Palette")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = prefs.themeModeName != GridMatPrefs.THEME_MODE_AUTO_OS,
                onClick = { updatePrefs(prefs.copy(themeModeName = GridMatPrefs.THEME_MODE_MANUAL)) },
                label = { Text("Manual") },
            )
            FilterChip(
                selected = prefs.themeModeName == GridMatPrefs.THEME_MODE_AUTO_OS,
                onClick = { updatePrefs(prefs.copy(themeModeName = GridMatPrefs.THEME_MODE_AUTO_OS)) },
                label = { Text("Auto OS Dark/Light") },
            )
        }

        if (prefs.themeModeName != GridMatPrefs.THEME_MODE_AUTO_OS) {
            PaletteSwatchRow(
                palettes = palettes,
                selectedId = prefs.paletteId,
                onSelect = { id ->
                    updatePrefs(prefs.copy(paletteId = id, darkPaletteId = id))
                },
            )
        } else {
            Text(
                text = "Dark Mode Palette",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            PaletteSwatchRow(
                palettes = palettes,
                selectedId = prefs.darkPaletteId,
                onSelect = { id -> updatePrefs(prefs.copy(darkPaletteId = id)) },
            )
            Text(
                text = "Light Mode Palette",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            PaletteSwatchRow(
                palettes = palettes,
                selectedId = prefs.lightPaletteId,
                onSelect = { id -> updatePrefs(prefs.copy(lightPaletteId = id)) },
            )
        }

        // Visual Mode & Shadow Profile
        SectionTitle("Lighting & Shadow")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = prefs.visualModeName == "FLAT",
                onClick = { updatePrefs(prefs.copy(visualModeName = "FLAT")) },
                label = { Text("Flat") },
            )
            FilterChip(
                selected = prefs.visualModeName == "FULL_SHADOW",
                onClick = { updatePrefs(prefs.copy(visualModeName = "FULL_SHADOW")) },
                label = { Text("Full Shadow") },
            )
        }
        if (prefs.visualModeName == "FULL_SHADOW") {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                listOf(
                    "WINDOW_BLINDS" to "Blinds",
                    "BOTANICAL_CANOPY" to "Canopy",
                    "STUDIO_VIGNETTE" to "Vignette",
                    "DIAGONAL_DAPPLED" to "Dappled",
                ).forEach { (id, label) ->
                    FilterChip(
                        selected = prefs.shadowProfileName == id,
                        onClick = { updatePrefs(prefs.copy(shadowProfileName = id)) },
                        label = { Text(label) },
                    )
                }
            }
        }

        // Grid Style, Rulers & Guides
        SectionTitle("Grid & Guides")
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf(
                "LINES" to "Lines",
                "CROSSHAIRS" to "Crosshairs",
                "DOTS" to "Dots",
            ).forEach { (id, label) ->
                FilterChip(
                    selected = prefs.gridVariantName == id,
                    onClick = { updatePrefs(prefs.copy(gridVariantName = id)) },
                    label = { Text(label) },
                )
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf(
                "ALL_FOUR" to "All 4 Rulers",
                "TOP_LEFT" to "Top / Left",
                "NONE" to "No Rulers",
            ).forEach { (id, label) ->
                FilterChip(
                    selected = prefs.rulerPlacementName == id,
                    onClick = { updatePrefs(prefs.copy(rulerPlacementName = id)) },
                    label = { Text(label) },
                )
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            FilterChip(
                selected = prefs.showAngleGuides,
                onClick = { updatePrefs(prefs.copy(showAngleGuides = !prefs.showAngleGuides)) },
                label = { Text("30°/45°/60° Guides") },
            )
            FilterChip(
                selected = prefs.showCenterCrosshair,
                onClick = {
                    updatePrefs(prefs.copy(showCenterCrosshair = !prefs.showCenterCrosshair))
                },
                label = { Text("Center Crosshair") },
            )
        }

        // Scale & Units
        SectionTitle("Scale & Units")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = prefs.measurementSystemName == "METRIC",
                onClick = { updatePrefs(prefs.copy(measurementSystemName = "METRIC")) },
                label = { Text("Metric (cm)") },
            )
            FilterChip(
                selected = prefs.measurementSystemName == "IMPERIAL",
                onClick = { updatePrefs(prefs.copy(measurementSystemName = "IMPERIAL")) },
                label = { Text("Imperial (in)") },
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = prefs.alignmentModeName == "PIXEL_PERFECT_SYMMETRIC",
                onClick = {
                    updatePrefs(prefs.copy(alignmentModeName = "PIXEL_PERFECT_SYMMETRIC"))
                },
                label = { Text("Symmetric") },
            )
            FilterChip(
                selected = prefs.alignmentModeName == "PHYSICAL_ONE_TO_ONE",
                onClick = { updatePrefs(prefs.copy(alignmentModeName = "PHYSICAL_ONE_TO_ONE")) },
                label = { Text("1:1 Physical") },
            )
        }

        if (prefs.alignmentModeName == "PIXEL_PERFECT_SYMMETRIC") {
            val activeCellPx = if (prefs.targetCellPx > 0) prefs.targetCellPx else autoCellPx
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = if (prefs.targetCellPx == 0) {
                        "Cell Spacing: Auto ($activeCellPx px)"
                    } else {
                        "Cell Spacing: $activeCellPx px"
                    },
                    style = MaterialTheme.typography.bodySmall,
                )
                if (prefs.targetCellPx != 0) {
                    TextButton(onClick = { updatePrefs(prefs.copy(targetCellPx = 0)) }) {
                        Text("Reset Auto")
                    }
                }
            }
            Slider(
                value = activeCellPx.toFloat().coerceIn(64f, 240f),
                onValueChange = { v ->
                    updatePrefs(prefs.copy(targetCellPx = v.roundToInt().coerceIn(64, 240)))
                },
                valueRange = 64f..240f,
            )
        }

        // OLED Shift Toggle
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("OLED Burn-In Shift", style = MaterialTheme.typography.titleSmall)
                Text(
                    "Subtle deterministic Lissajous offset (±4 px).",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Switch(
                checked = prefs.oledShiftEnabled,
                onCheckedChange = { updatePrefs(prefs.copy(oledShiftEnabled = it)) },
            )
        }

        // True Physical 1:1 Portrait Credit-Card Calibration (short edge = 53.98 mm fits portrait phones!)
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            SectionTitle("Credit-Card 1:1 Calibration")
            if (prefs.alignmentModeName == "PHYSICAL_ONE_TO_ONE") {
                Text(
                    text = "Active",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        Text(
            text = "Hold a standard ID-1 credit card vertically (short edge = 53.98 mm) against the white frame below and slide until the left and right edges match. Adjusting automatically enables 1:1 Physical mode.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )

        // Draw using raw physical pixels so cardShortPx matches physical mm directly.
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(176.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color(0xFF1F2428)),
            contentAlignment = Alignment.Center,
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val cardShortPx = (sliderCardWidth * (CARD_SHORT_MM / CARD_LONG_MM))
                    .coerceIn(60f, size.width - 12f)
                val cardH = (size.height - 24f).coerceAtLeast(48f)
                val left = (size.width - cardShortPx) * 0.5f
                val top = (size.height - cardH) * 0.5f

                // Card outer outline (exact physical width = 53.98 mm when calibrated)
                drawRoundRect(
                    color = Color(0xFFE8EFEA),
                    topLeft = Offset(left, top),
                    size = Size(cardShortPx, cardH),
                    cornerRadius = CornerRadius(24f, 24f),
                    style = Stroke(width = 4f),
                )
                // Edge measurement tick marks along top border
                val tickY = top - 10f
                drawLine(
                    color = Color(0xFF9DCBB8),
                    start = Offset(left, tickY),
                    end = Offset(left, top + 12f),
                    strokeWidth = 3f,
                )
                drawLine(
                    color = Color(0xFF9DCBB8),
                    start = Offset(left + cardShortPx, tickY),
                    end = Offset(left + cardShortPx, top + 12f),
                    strokeWidth = 3f,
                )
                // Center dashed guide line
                val midX = size.width * 0.5f
                drawLine(
                    color = Color(0x55E8EFEA),
                    start = Offset(midX, top + 18f),
                    end = Offset(midX, top + cardH - 18f),
                    strokeWidth = 2f,
                )
            }
        }

        Slider(
            value = sliderCardWidth.coerceIn(500f, 2200f),
            onValueChange = { value ->
                updatePrefs(
                    prefs.copy(
                        creditCardWidthPx = value.roundToInt().toDouble(),
                        alignmentModeName = "PHYSICAL_ONE_TO_ONE",
                    )
                )
            },
            valueRange = 500f..2200f,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            val shortPx = (sliderCardWidth * (CARD_SHORT_MM / CARD_LONG_MM)).roundToInt()
            Text(
                text = "Short edge: $shortPx px (${sliderCardWidth.roundToInt()} px long)",
                style = MaterialTheme.typography.bodySmall,
            )
            Text(
                text = calibratedPpi?.let { "${"%.1f".format(it)} PPI" } ?: "Out of range",
                style = MaterialTheme.typography.bodySmall,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedButton(
                onClick = {
                    val next = (sliderCardWidth - 2f).coerceIn(500f, 2200f).roundToInt().toDouble()
                    updatePrefs(
                        prefs.copy(
                            creditCardWidthPx = next,
                            alignmentModeName = "PHYSICAL_ONE_TO_ONE",
                        )
                    )
                },
                modifier = Modifier.weight(1f),
            ) {
                Text("−2 px")
            }
            OutlinedButton(
                onClick = {
                    val next = (sliderCardWidth + 2f).coerceIn(500f, 2200f).roundToInt().toDouble()
                    updatePrefs(
                        prefs.copy(
                            creditCardWidthPx = next,
                            alignmentModeName = "PHYSICAL_ONE_TO_ONE",
                        )
                    )
                },
                modifier = Modifier.weight(1f),
            ) {
                Text("+2 px")
            }
            OutlinedButton(
                onClick = { updatePrefs(prefs.copy(creditCardWidthPx = 0.0)) },
                modifier = Modifier.weight(1.3f),
            ) {
                Text("Reset Auto")
            }
        }

        Spacer(modifier = Modifier.height(24.dp))
    }

    // Centered transparent glassmorphism live-update popup (zero history kept).
    AnimatedVisibility(
        visible = showGlassHud,
        enter = fadeIn(),
        exit = fadeOut(),
        modifier = Modifier.align(Alignment.Center),
    ) {
        val glassFill = Brush.linearGradient(
            colors = listOf(
                Color(0xD81B2028),
                Color(0xB8141820),
            )
        )
        val glassRim = Brush.linearGradient(
            colors = listOf(
                Color.White.copy(alpha = 0.62f),
                Color.White.copy(alpha = 0.16f),
            )
        )
        Row(
            modifier = Modifier
                .padding(horizontal = 24.dp)
                .clip(RoundedCornerShape(22.dp))
                .background(glassFill)
                .border(width = 1.dp, brush = glassRim, shape = RoundedCornerShape(22.dp))
                .padding(horizontal = 20.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(CircleShape)
                    .background(activeSwatchColor)
                    .border(1.5.dp, Color.White.copy(alpha = 0.85f), CircleShape),
            )
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "GRIDMAT · LIVE UPDATE",
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White.copy(alpha = 0.78f),
                )
                Text(
                    text = activePaletteInfo?.name ?: prefs.paletteId,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    color = Color.White,
                )
                Text(
                    text = hudSubtitle.ifEmpty { "${realW}×${realH} · 0 old versions saved" },
                    style = MaterialTheme.typography.bodySmall,
                    color = Color.White.copy(alpha = 0.72f),
                )
            }
        }
    }

    if (showApplySheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showApplySheet = false },
            sheetState = sheetState,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = "Set wallpaper on",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = "100% offline · ${realW}×${realH} native pixels",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(modifier = Modifier.height(6.dp))
                WallpaperTargetRow(
                    title = "Home screen",
                    subtitle = "Apply crisp static wallpaper to your launcher.",
                    onClick = {
                        applyStaticWallpaper(
                            targetFlags = WallpaperManager.FLAG_SYSTEM,
                            targetLabel = "Home screen",
                            reserveLockClock = false,
                        )
                    },
                )
                HorizontalDivider()
                WallpaperTargetRow(
                    title = "Lock screen",
                    subtitle = "Reserves top safe area so nothing overlaps the system clock.",
                    onClick = {
                        applyStaticWallpaper(
                            targetFlags = WallpaperManager.FLAG_LOCK,
                            targetLabel = "Lock screen",
                            reserveLockClock = true,
                        )
                    },
                )
                HorizontalDivider()
                WallpaperTargetRow(
                    title = "Home and Lock screens",
                    subtitle = "Applies to both screens in one tap.",
                    onClick = {
                        applyStaticWallpaper(
                            targetFlags = WallpaperManager.FLAG_SYSTEM or WallpaperManager.FLAG_LOCK,
                            targetLabel = "Home & Lock screens",
                            reserveLockClock = prefs.appModeName != "CUTTING_MAT" || prefs.showClock,
                        )
                    },
                )
                HorizontalDivider()
                WallpaperTargetRow(
                    title = "Live Wallpaper (Auto-Sync)",
                    subtitle = "Auto-updates clock, date & dark mode. System preview lets you choose Home or Home + Lock.",
                    onClick = {
                        showApplySheet = false
                        onLaunchWallpaperPicker()
                    },
                )
                Spacer(modifier = Modifier.height(20.dp))
            }
        }
    }
    }
}

@Composable
private fun WallpaperTargetRow(
    title: String,
    subtitle: String,
    onClick: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Medium,
        )
        Text(
            text = subtitle,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun PaletteSwatchRow(
    palettes: List<FfiPaletteInfo>,
    selectedId: String,
    onSelect: (String) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        palettes.forEach { palette ->
            val selected = selectedId == palette.id
            val swatchColor = parseHexColorOrDefault(palette.surfaceHex)
            val borderColor = if (selected) {
                MaterialTheme.colorScheme.primary
            } else {
                Color.White.copy(alpha = 0.28f)
            }
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(CircleShape)
                    .background(swatchColor)
                    .border(if (selected) 3.dp else 1.dp, borderColor, CircleShape)
                    .clickable { onSelect(palette.id) }
            )
        }
    }
    val activeName = palettes.firstOrNull { it.id == selectedId }?.name ?: selectedId
    Text(
        text = "Selected: $activeName",
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun SectionTitle(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.Medium,
    )
}

private fun parseHexColorOrDefault(hex: String): Color {
    return try {
        Color(android.graphics.Color.parseColor(hex))
    } catch (_: IllegalArgumentException) {
        Color(0xFF1F4A3C)
    }
}
