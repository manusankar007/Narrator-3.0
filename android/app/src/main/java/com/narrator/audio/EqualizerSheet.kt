package com.narrator.audio

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DeleteOutline
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlin.math.roundToInt

private const val EQ_RANGE = 12f

private fun catmullRom(p0: Offset, p1: Offset, p2: Offset, p3: Offset, t: Float): Offset {
    val t2 = t * t
    val t3 = t2 * t
    fun interp(a: Float, b: Float, c: Float, d: Float): Float =
        0.5f * ((2f * b) + (-a + c) * t + (2f * a - 5f * b + 4f * c - d) * t2 + (-a + 3f * b - 3f * c + d) * t3)
    return Offset(interp(p0.x, p1.x, p2.x, p3.x), interp(p0.y, p1.y, p2.y, p3.y))
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EqualizerSheet(
    cfg: EqConfig,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onConfigChange: (EqConfig) -> Unit,
    onDismiss: () -> Unit
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var activeBand by remember { mutableStateOf<Int?>(null) }
    var newPresetName by remember { mutableStateOf("") }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = preset.baseColor,
        contentColor = preset.textColor
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp)
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    "10-Band Equalizer",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    color = preset.textColor
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (cfg.enabled) "On" else "Off",
                        style = MaterialTheme.typography.labelLarge,
                        color = if (cfg.enabled) accent else preset.secondaryColor
                    )
                    Spacer(Modifier.width(8.dp))
                    Switch(
                        checked = cfg.enabled,
                        onCheckedChange = { onConfigChange(cfg.copy(enabled = it)) }
                    )
                }
            }

            Spacer(Modifier.height(10.dp))

            // Presets row (built-in + custom)
            val allPresets = remember(cfg.customPresets) {
                EQ_BUILT_IN_PRESETS + cfg.customPresets
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(allPresets, key = { it.name }) { p ->
                    val selected = p.name == cfg.activeProfile
                    Surface(
                        shape = RoundedCornerShape(16.dp),
                        color = if (selected) accent else preset.surfaceColor,
                        border = androidx.compose.foundation.BorderStroke(
                            1.dp,
                            if (selected) accent else preset.borderColor
                        ),
                        modifier = Modifier.clickable {
                            onConfigChange(
                                cfg.copy(
                                    enabled = true,
                                    activeProfile = p.name,
                                    gains = p.gains
                                )
                            )
                        }
                    ) {
                        Text(
                            p.name,
                            color = if (selected) onAccent else preset.textColor,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp)
                        )
                    }
                }
            }

            Spacer(Modifier.height(14.dp))

            // Interactive 10-band Catmull-Rom curve
            val currentCfg by rememberUpdatedState(cfg)
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = preset.surfaceColor,
                border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(Modifier.padding(12.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(210.dp)
                    ) {
                        // Left dB labels
                        Column(
                            Modifier
                                .fillMaxHeight()
                                .padding(vertical = 8.dp),
                            verticalArrangement = Arrangement.SpaceBetween
                        ) {
                            listOf("+12", "+6", "0", "-6", "-12").forEach { lbl ->
                                Text(lbl, fontSize = 10.sp, color = preset.secondaryColor)
                            }
                        }

                        Canvas(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(start = 28.dp, top = 12.dp, end = 10.dp, bottom = 12.dp)
                                .pointerInput(Unit) {
                                    detectTapGestures(
                                        onDoubleTap = { offset ->
                                            val w = size.width.toFloat().coerceAtLeast(1f)
                                            val nearest = (0 until 10).minByOrNull { i ->
                                                abs(w * (i + 0.5f) / 10f - offset.x)
                                            } ?: 0
                                            val updated = currentCfg.gains.toMutableList()
                                            updated[nearest] = 0f
                                            onConfigChange(
                                                currentCfg.copy(
                                                    activeProfile = "Custom",
                                                    gains = updated
                                                )
                                            )
                                        },
                                        onTap = { offset ->
                                            val w = size.width.toFloat().coerceAtLeast(1f)
                                            val h = size.height.toFloat().coerceAtLeast(1f)
                                            val nearest = (0 until 10).minByOrNull { i ->
                                                abs(w * (i + 0.5f) / 10f - offset.x)
                                            } ?: 0
                                            val g = (((h / 2f - offset.y) / (h / 2f)) * EQ_RANGE)
                                                .coerceIn(-EQ_RANGE, EQ_RANGE)
                                            val rounded = (g * 10f).roundToInt() / 10f
                                            val updated = currentCfg.gains.toMutableList()
                                            updated[nearest] = rounded
                                            activeBand = nearest
                                            onConfigChange(
                                                currentCfg.copy(
                                                    enabled = true,
                                                    activeProfile = "Custom",
                                                    gains = updated
                                                )
                                            )
                                        }
                                    )
                                }
                                .pointerInput(Unit) {
                                    detectDragGestures(
                                        onDragStart = { offset ->
                                            val w = size.width.toFloat().coerceAtLeast(1f)
                                            activeBand = (0 until 10).minByOrNull { i ->
                                                abs(w * (i + 0.5f) / 10f - offset.x)
                                            }
                                        },
                                        onDragEnd = { activeBand = null },
                                        onDragCancel = { activeBand = null },
                                        onDrag = { change, _ ->
                                            change.consume()
                                            val band = activeBand ?: return@detectDragGestures
                                            val h = size.height.toFloat().coerceAtLeast(1f)
                                            val g = (((h / 2f - change.position.y) / (h / 2f)) * EQ_RANGE)
                                                .coerceIn(-EQ_RANGE, EQ_RANGE)
                                            val rounded = (g * 10f).roundToInt() / 10f
                                            val updated = currentCfg.gains.toMutableList()
                                            if (abs(updated[band] - rounded) > 0.01f) {
                                                updated[band] = rounded
                                                onConfigChange(
                                                    currentCfg.copy(
                                                        enabled = true,
                                                        activeProfile = "Custom",
                                                        gains = updated
                                                    )
                                                )
                                            }
                                        }
                                    )
                                }
                        ) {
                            val w = size.width
                            val h = size.height
                            fun bx(i: Int) = w * (i + 0.5f) / 10f
                            fun gy(g: Float) = h / 2f - (g / EQ_RANGE) * (h / 2f)

                            // Horizontal dB lines
                            listOf(12f, 6f, 0f, -6f, -12f).forEach { g ->
                                val y = gy(g)
                                drawLine(
                                    color = preset.textColor.copy(alpha = if (g == 0f) 0.28f else 0.09f),
                                    start = Offset(0f, y),
                                    end = Offset(w, y),
                                    strokeWidth = if (g == 0f) 2f else 1f
                                )
                            }
                            // Vertical band lines
                            for (i in 0 until 10) {
                                val x = bx(i)
                                drawLine(
                                    color = preset.textColor.copy(alpha = 0.07f),
                                    start = Offset(x, 0f),
                                    end = Offset(x, h),
                                    strokeWidth = 1f
                                )
                            }

                            val curveColor = if (cfg.enabled) accent else preset.secondaryColor
                            val pts = (0 until 10).map { i ->
                                Offset(bx(i), gy(cfg.gains.getOrElse(i) { 0f }))
                            }
                            fun at(i: Int) = pts[i.coerceIn(0, 9)]

                            val path = Path().apply {
                                moveTo(pts[0].x, pts[0].y)
                                for (seg in 0 until 9) {
                                    for (k in 1..14) {
                                        val q = catmullRom(at(seg - 1), at(seg), at(seg + 1), at(seg + 2), k / 14f)
                                        lineTo(q.x, q.y)
                                    }
                                }
                            }
                            drawPath(
                                path = path,
                                color = curveColor,
                                style = Stroke(width = 6f, cap = StrokeCap.Round)
                            )

                            pts.forEachIndexed { idx, pt ->
                                val rad = if (activeBand == idx) 15f else 11f
                                drawCircle(
                                    color = Color.Black.copy(alpha = 0.35f),
                                    radius = rad + 3f,
                                    center = pt
                                )
                                drawCircle(
                                    color = curveColor,
                                    radius = rad,
                                    center = pt
                                )
                            }
                        }
                    }

                    // Frequency labels row
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(start = 28.dp, end = 10.dp),
                        horizontalArrangement = Arrangement.SpaceAround
                    ) {
                        EQ_BAND_LABELS.forEach { lbl ->
                            Text(lbl, fontSize = 10.sp, color = preset.secondaryColor)
                        }
                    }
                }
            }

            Spacer(Modifier.height(8.dp))
            val hint = activeBand?.let { idx ->
                val g = cfg.gains.getOrElse(idx) { 0f }
                "${EQ_BAND_LABELS[idx]} Hz   ${"%+.1f".format(g)} dB"
            } ?: "Drag a point to shape the sound. Double-tap a point to reset it."
            Text(hint, style = MaterialTheme.typography.bodySmall, color = preset.secondaryColor)

            Spacer(Modifier.height(14.dp))

            // Save custom preset
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                OutlinedTextField(
                    value = newPresetName,
                    onValueChange = { newPresetName = it },
                    placeholder = { Text("New preset name") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.weight(1f)
                )
                Button(
                    onClick = {
                        val name = newPresetName.trim()
                        val isBuiltin = EQ_BUILT_IN_PRESETS.any { it.name.equals(name, ignoreCase = true) }
                        if (name.isNotEmpty() && !isBuiltin && !name.equals("custom", ignoreCase = true)) {
                            val list = cfg.customPresets.toMutableList()
                            val idx = list.indexOfFirst { it.name == name }
                            if (idx >= 0) {
                                list[idx] = EqPreset(name, cfg.gains)
                            } else {
                                list.add(EqPreset(name, cfg.gains))
                            }
                            newPresetName = ""
                            onConfigChange(cfg.copy(activeProfile = name, customPresets = list))
                        }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = onAccent)
                ) {
                    Text("Save")
                }
            }

            Spacer(Modifier.height(10.dp))

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val customIdx = cfg.customPresets.indexOfFirst { it.name == cfg.activeProfile }
                if (customIdx >= 0) {
                    OutlinedButton(onClick = {
                        val list = cfg.customPresets.toMutableList().apply { removeAt(customIdx) }
                        onConfigChange(cfg.copy(activeProfile = "Custom", customPresets = list))
                    }) {
                        Icon(Icons.Default.DeleteOutline, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Delete preset")
                    }
                }
                OutlinedButton(onClick = {
                    onConfigChange(
                        cfg.copy(
                            activeProfile = "Flat",
                            gains = List(10) { 0f }
                        )
                    )
                }) {
                    Text("Reset")
                }
                Spacer(Modifier.weight(1f))
                TextButton(onClick = onDismiss) { Text("Done") }
            }
        }
    }
}
