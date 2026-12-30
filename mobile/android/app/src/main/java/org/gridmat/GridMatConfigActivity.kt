package org.gridmat

import android.app.WallpaperManager
import android.content.ComponentName
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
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
import kotlinx.coroutines.withContext
import uniffi.cuttingmat_ffi.FfiDisplayGeometry
import uniffi.cuttingmat_ffi.FfiException
import uniffi.cuttingmat_ffi.FfiPaletteInfo
import uniffi.cuttingmat_ffi.FfiRenderStatus
import uniffi.cuttingmat_ffi.FfiRuntimeState
import uniffi.cuttingmat_ffi.FfiSafeInsets
import uniffi.cuttingmat_ffi.computeCreditCardPpi
import uniffi.cuttingmat_ffi.listCuratedPalettes
import uniffi.cuttingmat_ffi.renderRgbaIfChanged
import java.nio.ByteBuffer
import kotlin.math.roundToInt

class GridMatConfigActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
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
                            startActivity(intent)
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun GridMatConfiguratorScreen(
    store: PreferencesStore,
    onLaunchWallpaperPicker: () -> Unit,
) {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    val osDark = (configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    var prefs by remember { mutableStateOf(store.load()) }
    val palettes: List<FfiPaletteInfo> = remember { listCuratedPalettes() }
    var previewBitmap by remember { mutableStateOf<ImageBitmap?>(null) }

    val displayMetrics = context.resources.displayMetrics
    val defaultCardWidthPx = remember(displayMetrics.xdpi) {
        val dpi = if (displayMetrics.xdpi in 40f..800f) displayMetrics.xdpi.toDouble() else 420.0
        (85.60 / 25.4) * dpi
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
    }

    LaunchedEffect(prefs, osDark) {
        val rendered = withContext(Dispatchers.Default) {
            val previewDisplay = FfiDisplayGeometry(
                monitorId = "android-preview",
                widthPx = 540u,
                heightPx = 960u,
                scaleFactor = displayMetrics.density.coerceIn(0.25f, 8.0f),
                edidWidthMm = 70.0,
                edidHeightMm = 124.0,
                safeInsets = FfiSafeInsets(top = 48u, right = 0u, bottom = 36u, left = 0u),
                dpiOverride = null,
                isOled = true,
            )
            val runtime = FfiRuntimeState(
                osDarkMode = osDark,
                timestampSecs = (System.currentTimeMillis() / 1000L).coerceAtLeast(0L).toULong(),
                reducedMotion = false,
                lowPowerMode = false,
            )
            try {
                val res = renderRgbaIfChanged(
                    display = previewDisplay,
                    config = GridMatConfigMapper.toFfiConfig(prefs),
                    runtime = runtime,
                    lastHash = null,
                )
                if (res.status == FfiRenderStatus.RENDERED) {
                    val bmp = Bitmap.createBitmap(
                        res.widthPx.toInt(),
                        res.heightPx.toInt(),
                        Bitmap.Config.ARGB_8888
                    )
                    bmp.copyPixelsFromBuffer(ByteBuffer.wrap(res.pixelsOrPng))
                    bmp.asImageBitmap()
                } else {
                    null
                }
            } catch (_: FfiException) {
                null
            }
        }
        if (rendered != null) {
            previewBitmap = rendered
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "GridMat",
            style = MaterialTheme.typography.headlineMedium,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = "100% offline procedural cutting-mat wallpaper. Zero idle loops.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )

        // Live preview card
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(9f / 12f)
                .clip(RoundedCornerShape(16.dp))
                .background(Color(0xFF181A1C)),
            contentAlignment = Alignment.Center,
        ) {
            val img = previewBitmap
            if (img != null) {
                Image(
                    bitmap = img,
                    contentDescription = "GridMat live wallpaper preview",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Text("Rendering preview…", style = MaterialTheme.typography.bodyMedium)
            }
        }

        // Primary CTA
        Button(
            onClick = onLaunchWallpaperPicker,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Set Live Wallpaper")
        }

        // Curated palettes
        SectionTitle("Palette")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            palettes.forEach { palette ->
                val selected = prefs.paletteId == palette.id
                val swatchColor = parseHexColorOrDefault(palette.surfaceHex)
                val borderColor = if (selected) MaterialTheme.colorScheme.primary else Color.White.copy(alpha = 0.25f)
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .background(swatchColor)
                        .border(if (selected) 3.dp else 1.dp, borderColor, CircleShape)
                        .clickable { updatePrefs(prefs.copy(paletteId = palette.id)) }
                )
            }
        }
        val activeName = palettes.firstOrNull { it.id == prefs.paletteId }?.name ?: prefs.paletteId
        Text(
            text = "Selected: $activeName",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )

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
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(
                    "WINDOW_BLINDS" to "Blinds",
                    "BOTANICAL_CANOPY" to "Canopy",
                    "STUDIO_VIGNETTE" to "Vignette",
                ).forEach { (id, label) ->
                    FilterChip(
                        selected = prefs.shadowProfileName == id,
                        onClick = { updatePrefs(prefs.copy(shadowProfileName = id)) },
                        label = { Text(label) },
                    )
                }
            }
        }

        // Measurement System & Alignment Mode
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
                onClick = { updatePrefs(prefs.copy(alignmentModeName = "PIXEL_PERFECT_SYMMETRIC")) },
                label = { Text("Symmetric") },
            )
            FilterChip(
                selected = prefs.alignmentModeName == "PHYSICAL_ONE_TO_ONE",
                onClick = { updatePrefs(prefs.copy(alignmentModeName = "PHYSICAL_ONE_TO_ONE")) },
                label = { Text("1:1 Physical") },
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

        // ISO/IEC 7810 ID-1 Credit-Card Calibration Slider
        SectionTitle("Credit-Card 1:1 Calibration (85.60 × 53.98 mm)")
        Text(
            text = "Hold a standard ISO/IEC 7810 ID-1 card against the frame below and slide until widths match.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(100.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color(0xFF1F2428)),
            contentAlignment = Alignment.Center,
        ) {
            val fraction = ((sliderCardWidth - 400f) / 1400f).coerceIn(0.2f, 0.92f)
            Canvas(modifier = Modifier.fillMaxSize()) {
                val cardW = size.width * fraction
                val cardH = (cardW * (53.98f / 85.60f)).coerceAtMost(size.height * 0.82f)
                val left = (size.width - cardW) * 0.5f
                val top = (size.height - cardH) * 0.5f
                drawRoundRect(
                    color = Color(0xFFE8EFEA),
                    topLeft = Offset(left, top),
                    size = Size(cardW, cardH),
                    cornerRadius = CornerRadius(12f, 12f),
                    style = Stroke(width = 3f),
                )
            }
        }
        Slider(
            value = sliderCardWidth.coerceIn(400f, 1800f),
            onValueChange = { value ->
                updatePrefs(prefs.copy(creditCardWidthPx = value.roundToInt().toDouble()))
            },
            valueRange = 400f..1800f,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Width: ${sliderCardWidth.roundToInt()} px",
                style = MaterialTheme.typography.bodySmall,
            )
            Text(
                text = calibratedPpi?.let { "Calibrated: ${"%.1f".format(it)} PPI" }
                    ?: "Out of 40–600 PPI range",
                style = MaterialTheme.typography.bodySmall,
            )
        }
        Spacer(modifier = Modifier.height(16.dp))
    }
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
