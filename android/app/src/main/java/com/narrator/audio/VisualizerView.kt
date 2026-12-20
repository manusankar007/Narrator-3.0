package com.narrator.audio

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

@Composable
fun VisualizerTabView(
    ctl: NarratorController,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color
) {
    val engine = remember { VisualizerEngine() }
    var activeMode by remember { mutableIntStateOf(0) }
    var frameBitmap by remember { mutableStateOf<ImageBitmap?>(null) }
    var frameTick by remember { mutableLongStateOf(0L) }
    var canvasSize by remember { mutableStateOf(IntSize(640, 480)) }
    var dragAccum by remember { mutableFloatStateOf(0f) }

    val playing by rememberUpdatedState(ctl.isPlaying)
    val accentState by rememberUpdatedState(accent)

    LaunchedEffect(Unit) {
        var lastNs = System.nanoTime()
        while (true) {
            val nowNs = System.nanoTime()
            val dt = ((nowNs - lastNs) / 1_000_000_000f).coerceIn(0.005f, 0.1f)
            lastNs = nowNs

            engine.update(AudioEngineBridge.tap, playing, dt)
            val w = canvasSize.width.coerceAtLeast(120).toFloat()
            val h = canvasSize.height.coerceAtLeast(120).toFloat()
            val acc = accentState
            val bmp = engine.renderBitmap(w, h, acc.red, acc.green, acc.blue)
            frameBitmap = bmp.asImageBitmap()
            frameTick++

            delay(if (playing) 24L else 85L)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        // Mode selector strip
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            IconButton(onClick = {
                engine.stepMode(-1)
                activeMode = engine.mode
            }) {
                Icon(Icons.Default.ChevronLeft, "Previous mode", tint = preset.textColor)
            }

            LazyRow(
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                itemsIndexed(VIZ_SHORT) { idx, shortName ->
                    val sel = idx == activeMode
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = if (sel) accent else preset.surfaceColor,
                        border = androidx.compose.foundation.BorderStroke(
                            1.dp,
                            if (sel) accent else preset.borderColor
                        ),
                        modifier = Modifier.clickable {
                            engine.setMode(idx)
                            activeMode = idx
                        }
                    ) {
                        Text(
                            shortName,
                            color = if (sel) onAccent else preset.textColor,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Medium,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp)
                        )
                    }
                }
            }

            IconButton(onClick = {
                engine.stepMode(1)
                activeMode = engine.mode
            }) {
                Icon(Icons.Default.ChevronRight, "Next mode", tint = preset.textColor)
            }
        }

        // Main 3D / procedural shader canvas
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = Color(0xFF07090F),
            border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .onSizeChanged { canvasSize = it }
                .pointerInput(Unit) {
                    detectHorizontalDragGestures(
                        onDragStart = { dragAccum = 0f },
                        onHorizontalDrag = { _, dragAmount ->
                            dragAccum += dragAmount
                            if (dragAccum > 120f) {
                                engine.stepMode(-1)
                                activeMode = engine.mode
                                dragAccum = 0f
                            } else if (dragAccum < -120f) {
                                engine.stepMode(1)
                                activeMode = engine.mode
                                dragAccum = 0f
                            }
                        }
                    )
                }
        ) {
            Box(Modifier.fillMaxSize()) {
                frameBitmap?.let { img ->
                    Image(
                        bitmap = img,
                        contentDescription = VIZ_MODES[activeMode],
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                }

                // Mode title + hint overlay
                Column(
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(14.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color.Black.copy(alpha = 0.42f))
                        .padding(horizontal = 12.dp, vertical = 6.dp)
                ) {
                    Text(
                        VIZ_MODES[activeMode],
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Bold,
                        color = Color.White
                    )
                    Text(
                        if (ctl.isPlaying) "Swipe left/right to switch mode" else "Play an audiobook to drive the visualizer",
                        style = MaterialTheme.typography.labelSmall,
                        color = Color.White.copy(alpha = 0.72f)
                    )
                }

                // Subtle 32-band live spectrum footer
                Canvas(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .height(34.dp)
                        .padding(horizontal = 16.dp, vertical = 8.dp)
                ) {
                    @Suppress("UNUSED_VARIABLE")
                    val tick = frameTick
                    val count = VisualizerEngine.BANDS
                    val slotW = size.width / count
                    val barW = (slotW * 0.62f).coerceAtLeast(2f)
                    for (i in 0 until count) {
                        val v = (engine.bands[i] / 1.2f).coerceIn(0.04f, 1f)
                        val bh = size.height * v
                        drawRoundRect(
                            color = accent.copy(alpha = 0.75f),
                            topLeft = Offset(i * slotW + (slotW - barW) / 2f, size.height - bh),
                            size = Size(barW, bh),
                            cornerRadius = CornerRadius(3f, 3f)
                        )
                    }
                }
            }
        }
    }
}
