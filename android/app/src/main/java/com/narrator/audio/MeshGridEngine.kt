package com.narrator.audio

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.random.Random

data class MeshVariant(
    val id: Int,
    val name: String,
    val cols: Int,
    val rows: Int,
    val circleShape: Boolean,
    val bend: Float,
    val sphereWrap: Float,
    val spiral: Float,
    val waveHeight: Float,
    val waveSpeed: Float,
    val waveComplexity: Float,
    val jagged: Float,
    val radialMix: Float,
    val waterfall: Float,
    val stackRows: Int,
    val stackOpacity: Float,
    val echoStreaks: Boolean,
    val showDots: Boolean,
    val fovScale: Float,
    val camDist: Float,
    val camHeight: Float,
    val pitch: Float,
    val autoOrbit: Float,
    val cLeft: Triple<Float, Float, Float>,
    val cMid: Triple<Float, Float, Float>,
    val cRight: Triple<Float, Float, Float>
)

val MESH_VARIANTS: List<MeshVariant> = listOf(
    MeshVariant(1, "Horizon", 44, 22, false, 0f, 0f, 0f, 0.9f, 1.8f, 1.0f, 0.1f, 0.15f, 0.3f, 1, 0f, false, false, 1.15f, 6.2f, 2.0f, 0.32f, 0f,
        Triple(0.32f, 0.45f, 1.0f), Triple(0.55f, 0.85f, 1.0f), Triple(0.65f, 0.38f, 1.0f)),
    MeshVariant(2, "Sunset", 44, 22, false, 0.18f, 0f, 0f, 1.05f, 2.0f, 1.15f, 0.15f, 0.25f, 0.35f, 2, 0.14f, false, false, 1.12f, 6.0f, 1.7f, 0.26f, 0f,
        Triple(1.0f, 0.24f, 0.56f), Triple(1.0f, 0.65f, 0.32f), Triple(1.0f, 0.86f, 0.38f)),
    MeshVariant(3, "Ocean", 48, 22, false, -0.08f, 0f, 0f, 1.0f, 2.2f, 1.55f, 0.05f, 0.1f, 0.4f, 1, 0f, true, false, 1.18f, 6.4f, 1.85f, 0.28f, 0f,
        Triple(0.08f, 0.55f, 0.95f), Triple(0.28f, 0.95f, 0.92f), Triple(0.16f, 0.92f, 0.68f)),
    MeshVariant(4, "Neon Pulse", 46, 22, false, 0.25f, 0f, 0f, 1.35f, 2.8f, 1.3f, 0.45f, 0.4f, 0.2f, 1, 0f, true, true, 1.15f, 6.2f, 1.9f, 0.30f, 0.08f,
        Triple(0.75f, 0.18f, 1.0f), Triple(0.95f, 0.45f, 1.0f), Triple(0.30f, 1.0f, 0.55f)),
    MeshVariant(5, "Ripple Disc", 48, 22, true, 0f, 0f, 0f, 1.0f, 2.2f, 1.1f, 0.1f, 0.95f, 0.25f, 1, 0f, false, false, 1.22f, 5.6f, 1.55f, 0.28f, 0.10f,
        Triple(0.24f, 0.58f, 1.0f), Triple(0.86f, 0.96f, 1.0f), Triple(0.42f, 0.88f, 1.0f)),
    MeshVariant(6, "Valley", 46, 24, false, 0.82f, 0f, 0f, 1.2f, 2.4f, 1.25f, 0.25f, 0.2f, 0.6f, 1, 0f, true, false, 1.10f, 5.9f, 1.5f, 0.18f, 0f,
        Triple(1.0f, 0.36f, 0.24f), Triple(1.0f, 0.78f, 0.32f), Triple(0.92f, 0.22f, 0.68f)),
    MeshVariant(7, "Arch", 46, 22, false, -0.75f, 0f, 0f, 1.1f, 2.0f, 1.2f, 0.15f, 0.35f, 0.3f, 2, 0.12f, false, false, 1.15f, 6.2f, 0.9f, 0.12f, 0.06f,
        Triple(0.10f, 0.88f, 0.62f), Triple(0.55f, 1.0f, 0.95f), Triple(0.25f, 0.62f, 1.0f)),
    MeshVariant(8, "Sphere", 38, 22, false, 0f, 0.96f, 0f, 0.58f, 1.9f, 1.2f, 0.2f, 0.55f, 0.1f, 1, 0f, true, true, 1.35f, 4.9f, 0.35f, 0.10f, 0.28f,
        Triple(0.92f, 0.28f, 0.88f), Triple(0.95f, 0.88f, 1.0f), Triple(0.32f, 0.82f, 1.0f)),
    MeshVariant(9, "Tornado", 48, 22, true, 0.1f, 0f, 0.85f, 1.2f, 2.7f, 1.4f, 0.2f, 0.8f, 0.3f, 3, 0.10f, true, false, 1.18f, 5.5f, 1.6f, 0.30f, 0.22f,
        Triple(1.0f, 0.20f, 0.72f), Triple(0.76f, 0.64f, 1.0f), Triple(0.18f, 0.95f, 0.88f)),
    MeshVariant(10, "Crystal", 42, 20, true, 0.15f, 0f, 0f, 1.35f, 1.9f, 1.7f, 0.85f, 0.6f, 0.15f, 1, 0f, false, true, 1.20f, 5.6f, 1.5f, 0.27f, 0.12f,
        Triple(0.55f, 0.75f, 1.0f), Triple(0.96f, 0.99f, 1.0f), Triple(0.45f, 0.92f, 0.98f)),
    MeshVariant(11, "Twin Decks", 46, 20, false, 0f, 0f, 0f, 1.05f, 2.3f, 1.1f, 0.12f, 0.3f, 0.35f, 2, 0.58f, false, false, 1.15f, 6.2f, 0.0f, 0.06f, 0f,
        Triple(0.22f, 0.85f, 1.0f), Triple(0.98f, 0.94f, 0.86f), Triple(1.0f, 0.68f, 0.25f)),
    MeshVariant(12, "Solar Flare", 48, 22, true, 0.05f, 0.12f, 0.2f, 1.3f, 2.6f, 1.35f, 0.3f, 0.95f, 0.25f, 3, 0.12f, true, true, 1.20f, 5.4f, 1.45f, 0.24f, 0.14f,
        Triple(1.0f, 0.25f, 0.38f), Triple(1.0f, 0.88f, 0.52f), Triple(1.0f, 0.45f, 0.18f)),
    // Variant #13: Exact inspiration from user's vizz.fm Mesh Grid Variant #13 preset!
    MeshVariant(13, "Halo Disc", 54, 24, true, 0f, 0f, 0f, 1.1f, 2.5f, 1.0f, 0.15f, 0.50f, 0.35f, 3, 0.14f, true, false, 1.26f, 5.15f, 1.12f, 0.21f, 0.0f,
        Triple(0.96f, 0.24f, 0.86f), Triple(0.92f, 0.97f, 1.0f), Triple(0.38f, 0.72f, 1.0f)),
    MeshVariant(14, "Ribbon Wave", 54, 14, false, 0.28f, 0f, 0.18f, 1.15f, 2.3f, 1.45f, 0.1f, 0.25f, 0.45f, 1, 0f, true, false, 1.20f, 5.6f, 1.25f, 0.22f, 0.16f,
        Triple(1.0f, 0.42f, 0.68f), Triple(0.84f, 0.74f, 1.0f), Triple(0.45f, 0.85f, 1.0f)),
    MeshVariant(15, "Hyper Matrix", 50, 26, false, 0f, 0f, 0f, 1.25f, 2.6f, 1.15f, 0.2f, 0.1f, 0.85f, 1, 0f, true, false, 1.12f, 6.1f, 2.1f, 0.34f, 0f,
        Triple(0.12f, 1.0f, 0.58f), Triple(0.48f, 1.0f, 0.90f), Triple(0.18f, 0.72f, 1.0f)),
    MeshVariant(16, "Prism", 50, 24, true, 0.08f, 0.18f, 0.35f, 1.2f, 2.4f, 1.25f, 0.22f, 0.72f, 0.3f, 3, 0.15f, true, true, 1.24f, 5.3f, 1.25f, 0.23f, 0.20f,
        Triple(1.0f, 0.28f, 0.58f), Triple(0.32f, 0.98f, 0.78f), Triple(0.55f, 0.42f, 1.0f))
)

class MeshGridEngine {
    companion object {
        const val BANDS = 32
        private const val HISTORY_LEN = 32
        private const val STAR_COUNT = 180
    }

    data class Star(val x: Float, val y: Float, val size: Float, val phase: Float, val speed: Float)

    val stars: List<Star> = run {
        val rng = Random(1337)
        List(STAR_COUNT) {
            Star(
                x = rng.nextFloat() * 2f - 1f,
                y = rng.nextFloat() * 2f - 1f,
                size = 0.8f + rng.nextFloat() * 1.9f,
                phase = rng.nextFloat() * 6.283f,
                speed = 0.7f + rng.nextFloat() * 1.8f
            )
        }
    }

    var variantIndex = 12 // Default to #13 Halo Disc (matches user's vizz.fm preset)
        private set
    val bands = FloatArray(BANDS)
    private val history = Array(HISTORY_LEN) { FloatArray(BANDS) }
    private var historyHead = 0
    private var historyAccum = 0f
    var bass = 0f
        private set
    var flux = 0f
        private set
    private var prevEnergy = 0f
    var time = 0f
        private set

    private val hann = FloatArray(AudioTap.FFT_SIZE) { i ->
        (0.5 * (1.0 - cos(2.0 * PI * i / (AudioTap.FFT_SIZE - 1)))).toFloat()
    }
    private val re = FloatArray(AudioTap.FFT_SIZE)
    private val im = FloatArray(AudioTap.FFT_SIZE)

    val variant: MeshVariant
        get() = MESH_VARIANTS[variantIndex.coerceIn(0, MESH_VARIANTS.lastIndex)]

    fun setVariant(index: Int) {
        variantIndex = ((index % MESH_VARIANTS.size) + MESH_VARIANTS.size) % MESH_VARIANTS.size
    }

    fun stepVariant(delta: Int) {
        setVariant(variantIndex + delta)
    }

    /**
     * Advances simulation ONLY while `playing == true`.
     * When paused, `time` stays frozen and the visualizer remains completely static.
     */
    fun update(tap: AudioTap, playing: Boolean, dt: Float) {
        if (!playing) return

        time += dt
        tap.snapshot(re)
        im.fill(0f)
        for (i in 0 until AudioTap.FFT_SIZE) {
            re[i] *= hann[i]
        }
        fftInPlace(re, im)

        val half = AudioTap.FFT_SIZE / 2
        var energy = 0f
        for (b in 0 until BANDS) {
            val f0 = (b.toFloat() / BANDS).pow(2.0f)
            val f1 = ((b + 1).toFloat() / BANDS).pow(2.0f)
            val i0 = 1 + (f0 * (half - 1)).toInt()
            val i1 = (1 + (f1 * (half - 1)).toInt()).coerceAtLeast(i0 + 1).coerceAtMost(half)
            var sum = 0f
            for (i in i0 until i1) {
                sum += sqrt(re[i] * re[i] + im[i] * im[i])
            }
            val mag = (sum / (i1 - i0).toFloat()) / (AudioTap.FFT_SIZE * 0.022f)
            val target = sqrt(mag.coerceAtLeast(0f)).coerceIn(0f, 1.5f)
            bands[b] = bands[b] * 0.62f + target * 0.38f
            energy += bands[b]
        }

        val bassTarget = (bands[0] + bands[1] + bands[2]) / 3f
        bass = bass * 0.68f + bassTarget * 0.32f
        val normEnergy = energy / BANDS
        val onset = max(0f, normEnergy - prevEnergy) * 6f
        flux = (flux * 0.80f + onset * 0.20f).coerceIn(0f, 1.5f)
        prevEnergy = normEnergy

        historyAccum += dt
        if (historyAccum >= 0.045f) {
            historyAccum = 0f
            historyHead = (historyHead - 1 + HISTORY_LEN) % HISTORY_LEN
            System.arraycopy(bands, 0, history[historyHead], 0, BANDS)
        }
    }

    fun sampleSpectrum(t: Float, depthNorm: Float, radialMix: Float, waterfall: Float): Float {
        val rowOffset = ((depthNorm * (HISTORY_LEN - 1) * waterfall).toInt()).coerceIn(0, HISTORY_LEN - 1)
        val src = history[(historyHead + rowOffset) % HISTORY_LEN]
        val idx = t.coerceIn(0f, 1f) * (BANDS - 1)
        val i0 = idx.toInt()
        val i1 = min(BANDS - 1, i0 + 1)
        val frac = idx - i0
        val histVal = src[i0] * (1f - frac) + src[i1] * frac
        val liveVal = bands[i0] * (1f - frac) + bands[i1] * frac
        return liveVal * (1f - waterfall * 0.65f) + histVal * (waterfall * 0.65f) + flux * radialMix * 0.08f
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
}
