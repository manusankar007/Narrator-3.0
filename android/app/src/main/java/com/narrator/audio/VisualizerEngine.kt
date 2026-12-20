package com.narrator.audio

import android.graphics.Bitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

val VIZ_MODES = listOf(
    "Audio Orb",
    "Cyber Terrain",
    "Warp Tunnel",
    "Spectrum Halo",
    "Gyroid Lattice",
    "Frequency Starfield"
)

val VIZ_SHORT = listOf("Orb", "Terrain", "Tunnel", "Halo", "Gyroid", "Stars")

class VisualizerEngine {
    companion object {
        const val BANDS = 32
        private const val BUDGET_MS = 34f
        private const val MIN_H = 84f
        private const val MAX_H = 160f
    }

    var mode = 0
        private set
    val bands = FloatArray(BANDS)
    var bass = 0f
        private set
    var time = 0f
        private set
    var renderH = 112f
        private set
    var msAvg = 0f
        private set

    private val hann = FloatArray(AudioTap.FFT_SIZE) { i ->
        (0.5 * (1.0 - cos(2.0 * PI * i / (AudioTap.FFT_SIZE - 1)))).toFloat()
    }
    private val re = FloatArray(AudioTap.FFT_SIZE)
    private val im = FloatArray(AudioTap.FFT_SIZE)

    fun setMode(newMode: Int) {
        mode = ((newMode % VIZ_MODES.size) + VIZ_MODES.size) % VIZ_MODES.size
    }

    fun stepMode(delta: Int) {
        setMode(mode + delta)
    }

    fun update(tap: AudioTap, playing: Boolean, dt: Float) {
        time += dt
        if (!playing) {
            for (i in 0 until BANDS) bands[i] *= 0.88f
            bass *= 0.88f
            return
        }

        tap.snapshot(re)
        im.fill(0f)
        for (i in 0 until AudioTap.FFT_SIZE) {
            re[i] *= hann[i]
        }
        fftInPlace(re, im)

        val half = AudioTap.FFT_SIZE / 2
        for (b in 0 until BANDS) {
            val f0 = (b.toFloat() / BANDS).pow(2.1f)
            val f1 = ((b + 1).toFloat() / BANDS).pow(2.1f)
            val i0 = 1 + (f0 * (half - 1)).toInt()
            val i1 = (1 + (f1 * (half - 1)).toInt()).coerceAtLeast(i0 + 1).coerceAtMost(half)
            var sum = 0f
            for (i in i0 until i1) {
                sum += sqrt(re[i] * re[i] + im[i] * im[i])
            }
            val mag = (sum / (i1 - i0).toFloat()) / (AudioTap.FFT_SIZE * 0.022f)
            val target = sqrt(mag.coerceAtLeast(0f)).coerceIn(0f, 1.5f)
            bands[b] = bands[b] * 0.68f + target * 0.32f
        }

        val bassTarget = (bands[0] + bands[1] + bands[2]) / 3f
        bass = bass * 0.75f + bassTarget * 0.25f
    }

    private fun fftInPlace(re: FloatArray, im: FloatArray) {
        val n = AudioTap.FFT_SIZE
        var j = 0
        for (i in 1 until n) {
            var bit = n shr 1
            while ((j and bit) != 0) {
                j = j xor bit
                bit = bit shr 1
            }
            j = j xor bit
            if (i < j) {
                val tr = re[i]; re[i] = re[j]; re[j] = tr
                val ti = im[i]; im[i] = im[j]; im[j] = ti
            }
        }
        var len = 2
        while (len <= n) {
            val ang = (-2.0 * PI / len).toFloat()
            val wlenRe = cos(ang)
            val wlenIm = sin(ang)
            var i = 0
            while (i < n) {
                var wRe = 1f
                var wIm = 0f
                val halfLen = len / 2
                for (k in 0 until halfLen) {
                    val idx1 = i + k
                    val idx2 = idx1 + halfLen
                    val uRe = re[idx1]
                    val uIm = im[idx1]
                    val vRe = re[idx2] * wRe - im[idx2] * wIm
                    val vIm = re[idx2] * wIm + im[idx2] * wRe
                    re[idx1] = uRe + vRe
                    im[idx1] = uIm + vIm
                    re[idx2] = uRe - vRe
                    im[idx2] = uIm - vIm
                    val nextRe = wRe * wlenRe - wIm * wlenIm
                    wIm = wRe * wlenIm + wIm * wlenRe
                    wRe = nextRe
                }
                i += len
            }
            len = len shl 1
        }
    }

    private class Rot(a: Float) {
        val s = sin(a)
        val c = cos(a)
    }

    suspend fun renderBitmap(
        widthPx: Float,
        heightPx: Float,
        accR: Float,
        accG: Float,
        accB: Float
    ): Bitmap {
        val aspect = (widthPx / max(1f, heightPx)).coerceIn(0.4f, 2.5f)
        val rh = renderH.coerceIn(MIN_H, MAX_H).toInt()
        val rw = (rh * aspect).toInt().coerceIn(32, 360)

        val t0 = System.nanoTime()
        val pixels = IntArray(rw * rh)
        val curTime = time
        val curBass = bass
        val curBands = bands.copyOf()
        val curMode = mode

        val orbXz = Rot(curTime * 0.35f)
        val orbXy = Rot(curTime * 0.22f)
        val gyrXz = Rot(curTime * 0.22f)
        val gyrXy = Rot(curTime * 0.14f)
        val tunRot = Rot(curTime * 0.18f + curBass * 0.25f)
        val haloRot = Rot(curTime * 0.14f)
        val starRot = Rot(curTime * 0.06f)

        val pix = 1f / rh.toFloat()
        val workers = 4
        val rowsPer = (rh + workers - 1) / workers

        coroutineScope {
            (0 until workers).map { worker ->
                async(Dispatchers.Default) {
                    val yStart = worker * rowsPer
                    val yEnd = min(rh, yStart + rowsPer)
                    for (yTop in yStart until yEnd) {
                        val yUp = (rh - 1 - yTop).toFloat() + 0.5f
                        val uy = (yUp - 0.5f * rh) / rh.toFloat()
                        val rowOffset = yTop * rw
                        for (x in 0 until rw) {
                            val ux = (x.toFloat() + 0.5f - 0.5f * rw) / rh.toFloat()
                            pixels[rowOffset + x] = shadePixel(
                                curMode, ux, uy, curTime, curBass, curBands,
                                accR, accG, accB,
                                orbXz, orbXy, gyrXz, gyrXy, tunRot, haloRot, starRot, pix
                            )
                        }
                    }
                }
            }.awaitAll()
        }

        val elapsedMs = (System.nanoTime() - t0) / 1_000_000f
        msAvg = if (msAvg == 0f) elapsedMs else msAvg * 0.8f + elapsedMs * 0.2f
        if (msAvg > BUDGET_MS) {
            renderH = max(MIN_H, renderH * 0.92f)
        } else if (msAvg < BUDGET_MS * 0.55f) {
            renderH = min(MAX_H, renderH * 1.04f)
        }

        return Bitmap.createBitmap(pixels, rw, rh, Bitmap.Config.ARGB_8888)
    }

    private fun fract(x: Float): Float = x - floor(x)
    private fun mix(a: Float, b: Float, t: Float): Float = a * (1f - t) + b * t
    private fun smoothstep(e0: Float, e1: Float, x: Float): Float {
        val t = ((x - e0) / (e1 - e0)).coerceIn(0f, 1f)
        return t * t * (3f - 2f * t)
    }

    private fun sampleBand(b: FloatArray, t: Float): Float {
        val idx = t.coerceIn(0f, 1f) * 31f
        val i0 = idx.toInt()
        val i1 = min(31, i0 + 1)
        return mix(b[i0], b[i1], idx - i0)
    }

    private fun toneChannel(c: Float): Int {
        val mapped = c / (1f + c)
        return (mapped.coerceIn(0f, 1f) * 255f + 0.5f).toInt()
    }

    private fun shadePixel(
        mode: Int,
        ux: Float,
        uy: Float,
        time: Float,
        bass: Float,
        bands: FloatArray,
        ar: Float,
        ag: Float,
        ab: Float,
        orbXz: Rot,
        orbXy: Rot,
        gyrXz: Rot,
        gyrXy: Rot,
        tunRot: Rot,
        haloRot: Rot,
        starRot: Rot,
        pix: Float
    ): Int {
        var r = 0f; var g = 0f; var b = 0f
        when (mode) {
            0 -> {
                // Mode 0: Audio Orb
                val rLen = sqrt(ux * ux + uy * uy + 2.56f)
                val rdx = ux / rLen; val rdy = uy / rLen; val rdz = -1.6f / rLen
                val roz = 6f
                val proj = -roz * rdz
                val dRay = sqrt(max(0f, roz * roz - proj * proj))
                if (dRay > 2.35f) {
                    val approxGlow = 0.32f / max(0.1f, dRay - (1.05f + bass * 0.35f) + 0.25f)
                    val s = approxGlow * (0.045f + bass * 0.04f)
                    r = 0.03f + ar * s; g = 0.035f + ag * s; b = 0.055f + ab * s
                } else {
                    var t = max(0f, proj - 2.35f)
                    var glow = 0f
                    var hit = false
                    for (step in 0 until 28) {
                        val px = rdx * t; val py = rdy * t; val pz = roz + rdz * t
                        val d = mapOrb(px, py, pz, time, bass, bands, orbXz, orbXy)
                        glow += 0.015f / (abs(d) + 0.045f)
                        if (d < 0.014f) { hit = true; break }
                        if (t > 9f) break
                        t += d * 0.85f
                    }
                    val gs = glow * (0.045f + bass * 0.04f)
                    r = 0.03f + ar * gs; g = 0.035f + ag * gs; b = 0.055f + ab * gs
                    if (hit) {
                        val px = rdx * t; val py = rdy * t; val pz = roz + rdz * t
                        val e = 0.004f
                        val d0 = mapOrb(px + e, py - e, pz - e, time, bass, bands, orbXz, orbXy)
                        val d1 = mapOrb(px - e, py - e, pz + e, time, bass, bands, orbXz, orbXy)
                        val d2 = mapOrb(px - e, py + e, pz - e, time, bass, bands, orbXz, orbXy)
                        val d3 = mapOrb(px + e, py + e, pz + e, time, bass, bands, orbXz, orbXy)
                        var nx = d0 - d1 - d2 + d3
                        var ny = -d0 - d1 + d2 + d3
                        var nz = -d0 + d1 - d2 + d3
                        val nLen = max(1e-6f, sqrt(nx * nx + ny * ny + nz * nz))
                        nx /= nLen; ny /= nLen; nz /= nLen
                        val ndotv = max(0f, -(nx * rdx + ny * rdy + nz * rdz))
                        val fresnel = (1f - ndotv).pow(3f)
                        val diff = max(0.15f, (nx * 0.6f + ny * 0.8f + nz * 0.5f) / 1.118f)
                        val m = 0.45f + fresnel * 0.55f
                        val fl = fresnel * (1.2f + bass * 0.8f)
                        r = mix(0.08f, ar, m) * diff + ar * fl
                        g = mix(0.09f, ag, m) * diff + ag * fl
                        b = mix(0.14f, ab, m) * diff + ab * fl
                    }
                }
            }
            1 -> {
                // Mode 1: Cyber Terrain
                val rLen = sqrt(ux * ux + (uy - 0.18f) * (uy - 0.18f) + 1.8225f)
                val rdx = ux / rLen; val rdy = (uy - 0.18f) / rLen; val rdz = -1.35f / rLen
                val roy = 0.85f + bass * 0.15f
                val skyT = (1f - abs(uy + 0.05f) * 3.2f).coerceIn(0f, 1f)
                val sr = mix(0.02f, ar * 0.22f, skyT)
                val sg = mix(0.025f, ag * 0.22f, skyT)
                val sb = mix(0.045f, ab * 0.22f, skyT)
                if (rdy > 0.18f) {
                    r = sr; g = sg; b = sb
                } else {
                    var t = 0f
                    var hit = false
                    for (step in 0 until 28) {
                        val px = rdx * t; val py = roy + rdy * t; val pz = rdz * t
                        val zScroll = pz - time * 2.4f
                        val band = sampleBand(bands, abs(px) * 0.14f)
                        val wave = sin(zScroll * 1.2f + px * 0.6f) * 0.25f + band * 1.45f
                        val d = py + 1.15f - wave
                        if (d < 0.02f) { hit = true; break }
                        if (t > 24f) break
                        t += d * 0.72f
                    }
                    if (!hit) {
                        r = sr; g = sg; b = sb
                    } else {
                        val px = rdx * t; val pz = rdz * t
                        val w = 0.025f + 0.01f * t
                        val gx = abs(fract(px * 1.4f - 0.5f) - 0.5f) / w
                        val gz = abs(fract(pz * 1.4f - 0.5f) - 0.5f) / w
                        val line = 1f - min(1f, min(gx, gz))
                        val fog = exp(-t * 0.11f)
                        val band = sampleBand(bands, abs(px) * 0.14f)
                        val mult = (0.65f + band * 1.4f) * line
                        r = mix(sr, 0.04f + ar * mult, fog)
                        g = mix(sg, 0.045f + ag * mult, fog)
                        b = mix(sb, 0.07f + ab * mult, fog)
                    }
                }
            }
            2 -> {
                // Mode 2: Warp Tunnel
                val zTravel = time * (3.2f + bass * 3.5f)
                val px = tunRot.c * ux - tunRot.s * uy
                val py = tunRot.s * ux + tunRot.c * uy
                val rad = sqrt(px * px + py * py) + 0.0001f
                val angle = atan2(py, px)
                val normAngle = fract(angle / (2f * PI.toFloat()) + 0.5f)
                val band = sampleBand(bands, normAngle)
                val depth = 1.6f / rad + zTravel
                val ringCoord = fract(depth * 0.35f) - 0.5f
                val fw = max(0.001f, 0.56f * (abs(ux) + abs(uy)) / (rad * rad * rad) * pix)
                val ringDist = abs(ringCoord) / fw
                val ringGlow = exp(-ringDist * 0.45f) * (0.4f + band * 1.35f + bass * 0.5f)
                val spokes = (0.5f + 0.5f * cos(angle * 16f + time * 0.8f)).pow(10f) * (0.15f + band * 0.7f)
                val fog = (1f - exp(-rad * 2.2f)).coerceIn(0f, 1f)
                val core = exp(-rad * 5.5f) * (0.4f + bass * 0.9f)
                val rf = ringGlow * fog
                val sf = spokes * fog * 0.65f
                r = 0.02f + ar * (rf + core) + mix(ar, 0.75f, 0.35f) * sf
                g = 0.024f + ag * (rf + core) + mix(ag, 0.85f, 0.35f) * sf
                b = 0.04f + ab * (rf + core) + mix(ab, 1.0f, 0.35f) * sf
            }
            3 -> {
                // Mode 3: Spectrum Halo
                val px = haloRot.c * ux - haloRot.s * uy
                val py = haloRot.s * ux + haloRot.c * uy
                val rad = sqrt(px * px + py * py)
                val theta = atan2(py, px)
                val normAngle = abs(fract(theta / (2f * PI.toFloat()) + 0.5f) * 2f - 1f)
                val band = sampleBand(bands, normAngle)
                val baseRadius = 0.34f + bass * 0.045f
                val barLen = 0.025f + band * 0.24f
                val cell = fract(theta * 64f / (2f * PI.toFloat())) - 0.5f
                val angularMask = smoothstep(0.42f, 0.12f, abs(cell))
                val innerEdge = smoothstep(baseRadius - 0.015f, baseRadius + 0.004f, rad)
                val outerEdge = smoothstep(baseRadius + barLen + 0.008f, baseRadius + barLen - 0.004f, rad)
                val barMask = innerEdge * outerEdge * angularMask * 1.45f
                val innerRing = exp(-abs(rad - baseRadius) * 95f) * (0.55f + bass * 0.65f)
                val outerBloom = exp(-max(0f, rad - (baseRadius + barLen)) * 14f) * band * 0.45f
                val innerGlow = exp(-max(0f, baseRadius - rad) * 10f) * (0.12f + bass * 0.35f)
                val hiT = (band * 0.8f).coerceIn(0f, 1f)
                val hr = mix(ar, mix(ar, 1.0f, 0.45f), hiT)
                val hg = mix(ag, mix(ag, 0.96f, 0.45f), hiT)
                val hb = mix(ab, mix(ab, 0.9f, 0.45f), hiT)
                val extra = innerRing + outerBloom + innerGlow
                r = 0.022f + ar * extra + hr * barMask
                g = 0.026f + ag * extra + hg * barMask
                b = 0.044f + ab * extra + hb * barMask
            }
            4 -> {
                // Mode 4: Gyroid Lattice
                val rLen = sqrt(ux * ux + uy * uy + 2.4025f)
                val rdx = ux / rLen; val rdy = uy / rLen; val rdz = -1.55f / rLen
                val roz = 3.6f - bass * 0.35f
                var t = 0f; var glow = 0f; var hit = false
                for (step in 0 until 26) {
                    val d = mapGyroid(rdx * t, rdy * t, roz + rdz * t, bass, bands, gyrXz, gyrXy)
                    glow += 0.008f / (abs(d) + 0.035f)
                    if (d < 0.012f) { hit = true; break }
                    if (t > 10f) break
                    t += max(0.03f, d * 0.85f)
                }
                val bgR = 0.025f; val bgG = 0.028f; val bgB = 0.048f
                r = bgR + ar * (glow * 0.032f)
                g = bgG + ag * (glow * 0.032f)
                b = bgB + ab * (glow * 0.032f)
                if (hit) {
                    val px = rdx * t; val py = rdy * t; val pz = roz + rdz * t
                    val e = 0.005f
                    val d0 = mapGyroid(px + e, py - e, pz - e, bass, bands, gyrXz, gyrXy)
                    val d1 = mapGyroid(px - e, py - e, pz + e, bass, bands, gyrXz, gyrXy)
                    val d2 = mapGyroid(px - e, py + e, pz - e, bass, bands, gyrXz, gyrXy)
                    val d3 = mapGyroid(px + e, py + e, pz + e, bass, bands, gyrXz, gyrXy)
                    var nx = d0 - d1 - d2 + d3
                    var ny = -d0 - d1 + d2 + d3
                    var nz = -d0 + d1 - d2 + d3
                    val nLen = max(1e-6f, sqrt(nx * nx + ny * ny + nz * nz))
                    nx /= nLen; ny /= nLen; nz /= nLen
                    val diff = max(0.12f, (nx * 0.5f + ny * 0.75f + nz * 0.6f) / 1.083f)
                    val rim = (1f - max(0f, -(nx * rdx + ny * rdy + nz * rdz))).pow(2.5f) * (1.1f + bass * 0.7f)
                    val fog = exp(-t * 0.18f)
                    r = mix(bgR, mix(0.07f, ar, 0.5f) * diff + ar * rim, fog)
                    g = mix(bgG, mix(0.08f, ag, 0.5f) * diff + ag * rim, fog)
                    b = mix(bgB, mix(0.13f, ab, 0.5f) * diff + ab * rim, fog)
                }
            }
            else -> {
                // Mode 5: Frequency Starfield
                r = 0.018f; g = 0.022f; b = 0.038f
                val drift = time * (0.45f + bass * 0.85f)
                val px = starRot.c * ux - starRot.s * uy
                val py = starRot.s * ux + starRot.c * uy
                for (layer in 0 until 4) {
                    val fl = layer.toFloat()
                    val scale = 4.5f + fl * 3f
                    val zLayer = fract(fl * 0.25f + drift * (0.12f + fl * 0.04f))
                    val depthScale = mix(1.6f, 0.45f, zLayer)
                    val gx = px * scale * depthScale
                    val gy = py * scale * depthScale
                    val cx = floor(gx); val cy = floor(gy)
                    val vx = gx - cx - 0.5f; val vy = gy - cy - 0.5f

                    var p3x = fract(cx * 0.1031f)
                    var p3y = fract(cy * 0.1030f)
                    var p3z = fract(fl * 0.0973f)
                    val dp = p3x * (p3y + 33.33f) + p3y * (p3x + 33.33f) + p3z * (p3z + 33.33f)
                    p3x += dp; p3y += dp; p3z += dp
                    val rx = fract((p3x + p3y) * p3z)
                    val ry = fract((p3x + p3x) * p3y)
                    val rz = fract((p3y + p3x) * p3x)

                    val ox = (rx - 0.5f) * 0.55f; val oy = (ry - 0.5f) * 0.55f
                    val d = sqrt((vx - ox) * (vx - ox) + (vy - oy) * (vy - oy))
                    val amp = sampleBand(bands, (rz + fl * 0.15f).coerceIn(0f, 1f))
                    val radius = (0.045f + amp * 0.055f + bass * 0.025f) * (0.65f + 0.35f * sin(time * 2.2f + rx * 20f))
                    val star = smoothstep(radius, radius * 0.15f, d)
                    val halo = exp(-d * 18f) * (0.25f + amp * 0.65f)
                    val fade = sin(zLayer * PI.toFloat())
                    val bright = (star * 1.4f + halo) * fade * (0.55f + amp * 0.85f)
                    r += mix(ar, 0.92f, ry * 0.65f) * bright
                    g += mix(ag, 0.95f, ry * 0.65f) * bright
                    b += mix(ab, 1.0f, ry * 0.65f) * bright
                }
            }
        }

        val ir = toneChannel(r)
        val ig = toneChannel(g)
        val ib = toneChannel(b)
        return (0xFF shl 24) or (ir shl 16) or (ig shl 8) or ib
    }

    private fun mapOrb(
        x0: Float, y0: Float, z0: Float,
        time: Float, bass: Float, bands: FloatArray,
        xz: Rot, xy: Rot
    ): Float {
        val px1 = xz.c * x0 - xz.s * z0
        val pz = xz.s * x0 + xz.c * z0
        val px = xy.c * px1 - xy.s * y0
        val py = xy.s * px1 + xy.c * y0
        val rad = 1.05f + bass * 0.35f
        val lat = atan2(py, sqrt(px * px + pz * pz)) / PI.toFloat() + 0.5f
        val lon = atan2(pz, px) / (2f * PI.toFloat()) + 0.5f
        val band = sampleBand(bands, lat)
        val ripple = sin(px * 5f + time * 2f) * cos(py * 5f - time * 1.5f) * (0.08f + band * 0.28f)
        val spikes = sin(lon * 2f * PI.toFloat() * 6f) * cos(lat * 18f) * band * 0.18f
        return sqrt(px * px + py * py + pz * pz) - (rad + ripple + spikes)
    }

    private fun mapGyroid(
        x0: Float, y0: Float, z0: Float,
        bass: Float, bands: FloatArray,
        xz: Rot, xy: Rot
    ): Float {
        val px1 = xz.c * x0 - xz.s * z0
        val pz = xz.s * x0 + xz.c * z0
        val px = xy.c * px1 - xy.s * y0
        val py = xy.s * px1 + xy.c * y0
        val k = 2.1f * (1f + bass * 0.22f)
        val qx = px * k; val qy = py * k; val qz = pz * k
        val g = sin(qx) * cos(qy) + sin(qy) * cos(qz) + sin(qz) * cos(qx)
        val thickness = 0.12f + bass * 0.08f + sampleBand(bands, 0.5f) * 0.06f
        return (abs(g) - thickness) / 2.4f
    }
}
