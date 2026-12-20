package com.narrator.audio

import androidx.compose.foundation.Canvas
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

private fun mixC(a: Triple<Float, Float, Float>, b: Triple<Float, Float, Float>, t: Float): Triple<Float, Float, Float> =
    Triple(
        a.first + (b.first - a.first) * t,
        a.second + (b.second - a.second) * t,
        a.third + (b.third - a.third) * t
    )

private fun meshColor(
    v: MeshVariant,
    u: Float,
    zNorm: Float,
    heightBoost: Float,
    alpha: Float
): Color {
    val t = ((u + 1f) * 0.5f).coerceIn(0f, 1f)
    val base = if (t < 0.5f) {
        mixC(v.cLeft, v.cMid, t * 2f)
    } else {
        mixC(v.cMid, v.cRight, (t - 0.5f) * 2f)
    }
    val whiteLift = (heightBoost * 0.42f + max(0f, 0.38f - abs(zNorm)) * 0.25f).coerceIn(0f, 0.65f)
    val r = (base.first + (1f - base.first) * whiteLift).coerceIn(0f, 1f)
    val g = (base.second + (1f - base.second) * whiteLift).coerceIn(0f, 1f)
    val b = (base.third + (1f - base.third) * whiteLift).coerceIn(0f, 1f)
    return Color(r, g, b, alpha.coerceIn(0f, 1f))
}

@Composable
fun VisualizerTabView(
    ctl: NarratorController,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color
) {
    val engine = remember { MeshGridEngine() }
    var activeVariant by remember { mutableIntStateOf(engine.variantIndex) }
    var frameTick by remember { mutableLongStateOf(0L) }
    var dragAccum by remember { mutableFloatStateOf(0f) }

    val playing by rememberUpdatedState(ctl.isPlaying)

    // ONLY animate when audio is actively playing! When paused, the 3D viz stays completely static.
    LaunchedEffect(playing) {
        if (!playing) {
            frameTick++ // Ensure one clean static draw when entering paused state
            return@LaunchedEffect
        }
        var lastNs = System.nanoTime()
        while (playing) {
            val nowNs = System.nanoTime()
            val dt = ((nowNs - lastNs) / 1_000_000_000f).coerceIn(0.008f, 0.06f)
            lastNs = nowNs
            engine.update(AudioEngineBridge.tap, true, dt)
            frameTick++
            delay(16L) // ~60 FPS native vector projection
        }
    }

    val v = MESH_VARIANTS[activeVariant]

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 14.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        // Variant selector row (1..16)
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            IconButton(
                onClick = {
                    engine.stepVariant(-1)
                    activeVariant = engine.variantIndex
                    frameTick++
                },
                modifier = Modifier.size(34.dp)
            ) {
                Icon(Icons.Default.ChevronLeft, "Previous variant", tint = preset.textColor)
            }

            LazyRow(
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                itemsIndexed(MESH_VARIANTS) { idx, item ->
                    val sel = idx == activeVariant
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = if (sel) accent else preset.surfaceColor,
                        border = androidx.compose.foundation.BorderStroke(
                            1.dp,
                            if (sel) accent else preset.borderColor
                        ),
                        modifier = Modifier.clickable {
                            engine.setVariant(idx)
                            activeVariant = idx
                            frameTick++
                        }
                    ) {
                        Text(
                            "${item.id}",
                            color = if (sel) onAccent else preset.textColor,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (sel) FontWeight.Bold else FontWeight.Medium,
                            modifier = Modifier.padding(horizontal = 11.dp, vertical = 6.dp)
                        )
                    }
                }
            }

            IconButton(
                onClick = {
                    engine.stepVariant(1)
                    activeVariant = engine.variantIndex
                    frameTick++
                },
                modifier = Modifier.size(34.dp)
            ) {
                Icon(Icons.Default.ChevronRight, "Next variant", tint = preset.textColor)
            }
        }

        // Full native-resolution vector 3D Mesh Grid Canvas
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = Color(0xFF06070B),
            border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .pointerInput(Unit) {
                    detectHorizontalDragGestures(
                        onDragStart = { dragAccum = 0f },
                        onHorizontalDrag = { _, dragAmount ->
                            dragAccum += dragAmount
                            if (dragAccum > 100f) {
                                engine.stepVariant(-1)
                                activeVariant = engine.variantIndex
                                frameTick++
                                dragAccum = 0f
                            } else if (dragAccum < -100f) {
                                engine.stepVariant(1)
                                activeVariant = engine.variantIndex
                                frameTick++
                                dragAccum = 0f
                            }
                        }
                    )
                }
        ) {
            Box(Modifier.fillMaxSize()) {
                Canvas(Modifier.fillMaxSize()) {
                    @Suppress("UNUSED_VARIABLE")
                    val tick = frameTick
                    val curV = engine.variant
                    val w = size.width
                    val h = size.height
                    val cx = w * 0.5f
                    val cy = h * 0.5f
                    val minDim = min(w, h)
                    val time = engine.time
                    val bass = engine.bass

                    // 1. Starfield background (with optional Echo Trails radial streaks)
                    val starDrift = if (playing) time * 0.08f else 0f
                    for (star in engine.stars) {
                        val sx = cx + star.x * w * 0.52f
                        val sy = cy + star.y * h * 0.52f
                        val twinkle = if (playing) {
                            (0.45f + 0.55f * sin(time * star.speed + star.phase)).coerceIn(0.15f, 1f)
                        } else {
                            0.55f
                        }
                        val alpha = twinkle * (0.35f + bass * 0.4f).coerceAtMost(0.9f)
                        val starColor = Color.White.copy(alpha = alpha)
                        if (curV.echoStreaks) {
                            val dx = sx - cx
                            val dy = sy - cy
                            val streakScale = 0.03f + bass * 0.035f
                            drawLine(
                                color = Color.White.copy(alpha = alpha * 0.55f),
                                start = Offset(sx - dx * streakScale, sy - dy * streakScale),
                                end = Offset(sx, sy),
                                strokeWidth = max(1f, star.size * 0.65f)
                            )
                        }
                        drawCircle(
                            color = starColor,
                            radius = star.size * (0.85f + starDrift * 0f),
                            center = Offset(sx, sy)
                        )
                    }

                    // 2. Build 3D grid geometry at native full-screen resolution
                    val cols = curV.cols
                    val rows = curV.rows
                    val count = (cols + 1) * (rows + 1)
                    val vx = FloatArray(count)
                    val vy = FloatArray(count)
                    val vz = FloatArray(count)
                    val vu = FloatArray(count)
                    val vh = FloatArray(count)
                    val valid = BooleanArray(count)

                    val orbitAngle = time * curV.autoOrbit
                    val cosO = cos(orbitAngle)
                    val sinO = sin(orbitAngle)
                    val cosP = cos(curV.pitch)
                    val sinP = sin(curV.pitch)
                    val halfW = 3.8f
                    val halfD = 2.6f

                    for (r in 0..rows) {
                        val vNorm = r.toFloat() / rows // 0..1 back-to-front
                        val zBase = (vNorm * 2f - 1f) * halfD
                        for (c in 0..cols) {
                            val uNorm = c.toFloat() / cols // 0..1 left-to-right
                            val xBase = (uNorm * 2f - 1f) * halfW
                            val idx = r * (cols + 1) + c

                            val nx = xBase / halfW
                            val nz = zBase / halfD
                            val distNorm = sqrt(nx * nx + nz * nz)

                            if (curV.circleShape && distNorm > 1.02f) {
                                valid[idx] = false
                                continue
                            }
                            valid[idx] = true

                            var px = xBase
                            var pz = zBase
                            var py = 0f

                            // Spectrum lookup (blend horizontal & radial)
                            val angle = atan2(nz, nx)
                            val radialT = distNorm.coerceIn(0f, 1f)
                            val spiralT = (radialT + (angle / (2f * PI.toFloat())) * curV.spiral)
                                .let { it - kotlin.math.floor(it) }
                            val specT = abs(nx) * (1f - curV.radialMix) +
                                (if (curV.spiral > 0.01f) spiralT else radialT) * curV.radialMix
                            val spec = engine.sampleSpectrum(specT, vNorm, curV.radialMix, curV.waterfall)

                            // Procedural wave displacement (frozen when paused)
                            val wFreq = curV.waveComplexity * 1.4f
                            val wave1 = sin(px * wFreq + time * curV.waveSpeed) * cos(pz * wFreq * 0.9f - time * curV.waveSpeed * 0.65f)
                            val jag = sin(px * 4.5f - pz * 3.8f + time * 1.7f) * curV.jagged * 0.45f
                            val rimFade = if (curV.circleShape) (1f - distNorm * distNorm * 0.35f).coerceAtLeast(0.15f) else 1f
                            val disp = (wave1 * 0.22f + jag + spec * 0.85f) * curV.waveHeight * rimFade

                            if (curV.sphereWrap > 0.01f) {
                                val theta = (uNorm * 2f - 1f) * PI.toFloat()
                                val phi = (vNorm - 0.5f) * PI.toFloat() * 0.92f
                                val rad = 1.65f + disp * 0.42f
                                val sx = rad * cos(phi) * sin(theta)
                                val sy = rad * sin(phi)
                                val sz = rad * cos(phi) * cos(theta)
                                val s = curV.sphereWrap
                                px = px * (1f - s) + sx * s
                                py = disp * (1f - s) + sy * s
                                pz = pz * (1f - s) + sz * s
                            } else {
                                py = disp + nx * nx * curV.bend * 1.4f
                            }

                            // Orbit rotation around Y axis
                            val rx = px * cosO - pz * sinO
                            val rz = px * sinO + pz * cosO
                            vx[idx] = rx
                            vy[idx] = py
                            vz[idx] = rz
                            vu[idx] = nx
                            vh[idx] = (spec + max(0f, disp * 0.4f)).coerceIn(0f, 1.4f)
                        }
                    }

                    // 3. Draw stacked layers (dim ghost discs above & below for #13, #9, #12, #16, #2, #7, #11)
                    val layers: List<Pair<Float, Float>> = when (curV.stackRows) {
                        3 -> listOf(
                            2.25f to curV.stackOpacity,
                            -2.25f to curV.stackOpacity,
                            0f to 1.0f
                        )
                        2 -> listOf(
                            1.55f to curV.stackOpacity,
                            -0.95f to 1.0f
                        )
                        else -> listOf(0f to 1.0f)
                    }

                    val pxArr = FloatArray(count)
                    val pyArr = FloatArray(count)
                    val visArr = BooleanArray(count)
                    val strokeW = (if (w > 900f) 1.55f else 1.25f)

                    for ((yOffset, layerAlpha) in layers) {
                        val isMain = layerAlpha >= 0.9f
                        for (i in 0 until count) {
                            if (!valid[i]) {
                                visArr[i] = false
                                continue
                            }
                            val wx = vx[i]
                            val wy = vy[i] + yOffset - curV.camHeight
                            val wz = vz[i]
                            // Pitch camera rotation around X axis
                            val ry = wy * cosP - wz * sinP
                            val rz = wy * sinP + wz * cosP + curV.camDist
                            if (rz <= 0.35f) {
                                visArr[i] = false
                                continue
                            }
                            val scale = (minDim * curV.fovScale * 0.46f) / rz
                            pxArr[i] = cx + wx * scale
                            pyArr[i] = cy - ry * scale
                            visArr[i] = true
                        }

                        val lineAlpha = (if (isMain) 0.92f else layerAlpha)
                        // Draw horizontal, vertical, and diagonal triangular wireframe lines
                        for (r in 0..rows) {
                            val zNorm = (r.toFloat() / rows) * 2f - 1f
                            for (c in 0..cols) {
                                val i = r * (cols + 1) + c
                                if (!visArr[i]) continue
                                val col = meshColor(curV, vu[i], zNorm, vh[i], lineAlpha)
                                val p1 = Offset(pxArr[i], pyArr[i])

                                if (c < cols) {
                                    val right = i + 1
                                    if (visArr[right]) {
                                        drawLine(col, p1, Offset(pxArr[right], pyArr[right]), strokeWidth = strokeW)
                                    }
                                }
                                if (r < rows) {
                                    val down = i + (cols + 1)
                                    if (visArr[down]) {
                                        drawLine(col, p1, Offset(pxArr[down], pyArr[down]), strokeWidth = strokeW)
                                    }
                                }
                                if (c < cols && r < rows) {
                                    val diag = i + (cols + 1) + 1
                                    if (visArr[diag]) {
                                        drawLine(
                                            col.copy(alpha = lineAlpha * 0.72f),
                                            p1,
                                            Offset(pxArr[diag], pyArr[diag]),
                                            strokeWidth = strokeW * 0.85f
                                        )
                                    }
                                }
                                if (isMain && curV.showDots && vh[i] > 0.32f && (c + r) % 2 == 0) {
                                    drawCircle(
                                        color = col.copy(alpha = 0.85f),
                                        radius = (1.8f + vh[i] * 2.2f),
                                        center = p1
                                    )
                                }
                            }
                        }
                    }
                }

                // HUD overlay
                Column(
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(14.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color.Black.copy(alpha = 0.48f))
                        .padding(horizontal = 12.dp, vertical = 6.dp)
                ) {
                    Text(
                        "Mesh Grid #${v.id} · ${v.name}",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Bold,
                        color = Color.White
                    )
                    Text(
                        if (ctl.isPlaying) "Swipe left/right for 16 variants" else "Paused — static preview (press Play to animate)",
                        style = MaterialTheme.typography.labelSmall,
                        color = Color.White.copy(alpha = 0.75f)
                    )
                }
            }
        }
    }
}
