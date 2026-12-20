package com.narrator.audio

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sin

val EQ_BANDS = floatArrayOf(
    32f, 64f, 125f, 250f, 500f, 1000f, 2000f, 4000f, 8000f, 16000f
)

val EQ_BAND_LABELS = listOf(
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"
)

data class EqPreset(val name: String, val gains: List<Float>)

val EQ_BUILT_IN_PRESETS = listOf(
    EqPreset("Flat", listOf(0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f)),
    EqPreset("Acoustic", listOf(5f, 5f, 4f, 1f, 2f, 2f, 4f, 4f, 3f, 2f)),
    EqPreset("Bass Boost", listOf(7f, 6f, 4f, 1.5f, 0f, 0f, 0f, 0f, 0f, 0f)),
    EqPreset("Classical", listOf(4.5f, 3.5f, 2.5f, 1f, -1f, -1f, 0f, 2f, 3.5f, 4.5f)),
    EqPreset("Jazz", listOf(4f, 3f, 1.5f, 2f, -1.5f, -1.5f, 0f, 2f, 3.5f, 4f)),
    EqPreset("Pop", listOf(-1.5f, 2f, 4.5f, 5f, 3f, -1f, -1.5f, -1f, 1.5f, 2.5f)),
    EqPreset("Rock", listOf(5f, 4f, 2.5f, -1f, -2f, -1f, 2f, 4f, 5f, 5.5f)),
    EqPreset("Vocal Boost", listOf(-2f, -1.5f, 0f, 2.5f, 4.5f, 5f, 4f, 2f, 0.5f, -1f))
)

data class EqConfig(
    val enabled: Boolean = false,
    val activeProfile: String = "Flat",
    val gains: List<Float> = List(10) { 0f },
    val customPresets: List<EqPreset> = emptyList()
)

class AudioTap {
    companion object {
        const val FFT_SIZE = 1024
    }

    private val buf = FloatArray(FFT_SIZE)
    private var writePos = 0
    private val lock = Any()

    fun pushChunk(chunk: FloatArray, count: Int) {
        synchronized(lock) {
            val n = count.coerceAtMost(FFT_SIZE)
            for (i in 0 until n) {
                buf[writePos] = chunk[i]
                writePos = (writePos + 1) % FFT_SIZE
            }
        }
    }

    fun snapshot(out: FloatArray) {
        synchronized(lock) {
            val first = FFT_SIZE - writePos
            System.arraycopy(buf, writePos, out, 0, first)
            System.arraycopy(buf, 0, out, first, writePos)
        }
    }
}

private class Biquad {
    private var b0 = 1f
    private var b1 = 0f
    private var b2 = 0f
    private var a1 = 0f
    private var a2 = 0f
    private val z1 = FloatArray(8)
    private val z2 = FloatArray(8)

    fun setPeaking(freq: Float, sampleRate: Float, gainDb: Float, q: Float) {
        if (abs(gainDb) < 0.05f || freq >= sampleRate * 0.49f) {
            b0 = 1f; b1 = 0f; b2 = 0f; a1 = 0f; a2 = 0f
            return
        }
        val a = 10.0.pow((gainDb / 40.0)).toFloat()
        val w0 = (2.0 * PI * freq / sampleRate).toFloat()
        val cosW0 = cos(w0)
        val alpha = sin(w0) / (2f * q)

        val nb0 = 1f + alpha * a
        val nb1 = -2f * cosW0
        val nb2 = 1f - alpha * a
        val na0 = 1f + alpha / a
        val na1 = -2f * cosW0
        val na2 = 1f - alpha / a

        val invA0 = 1f / na0
        b0 = nb0 * invA0
        b1 = nb1 * invA0
        b2 = nb2 * invA0
        a1 = na1 * invA0
        a2 = na2 * invA0
    }

    fun process(ch: Int, x: Float): Float {
        val c = ch.coerceAtMost(7)
        val y = b0 * x + z1[c]
        z1[c] = b1 * x - a1 * y + z2[c]
        z2[c] = b2 * x - a2 * y
        return y
    }

    fun reset() {
        z1.fill(0f)
        z2.fill(0f)
    }
}

@OptIn(UnstableApi::class)
class NarratorAudioProcessor(private val tap: AudioTap) : BaseAudioProcessor() {
    @Volatile
    private var sharedEnabled = false
    private val sharedGains = FloatArray(10)
    @Volatile
    private var sharedVersion = 0L

    private val filters = Array(10) { Biquad() }
    private val cachedGains = FloatArray(10)
    private var cachedHeadroom = 1f
    private var cachedSr = 44100
    private var localVersion = -1L
    private var wasEnabled = false

    private var chIdx = 0
    private var sampleCounter = 0
    private val tapChunk = FloatArray(256)
    private var tapIdx = 0
    private var tapAcc = 0f

    fun updateConfig(cfg: EqConfig) {
        sharedEnabled = cfg.enabled
        for (i in 0 until 10) {
            sharedGains[i] = cfg.gains.getOrElse(i) { 0f }
        }
        sharedVersion++
    }

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT &&
            inputAudioFormat.encoding != C.ENCODING_PCM_FLOAT
        ) {
            return AudioFormat.NOT_SET
        }
        cachedSr = inputAudioFormat.sampleRate.coerceAtLeast(8000)
        localVersion = -1L
        return inputAudioFormat
    }

    private fun refreshFiltersIfNeeded() {
        val ver = sharedVersion
        if (ver == localVersion) return
        localVersion = ver
        val sr = inputAudioFormat.sampleRate.coerceAtLeast(8000)
        var maxBoost = 0f
        for (i in 0 until 10) {
            val g = sharedGains[i]
            cachedGains[i] = g
            if (g > maxBoost) maxBoost = g
            filters[i].setPeaking(EQ_BANDS[i], sr.toFloat(), g, 1.41f)
        }
        cachedHeadroom = if (maxBoost > 0.5f) {
            10.0.pow((-maxBoost * 0.45) / 20.0).toFloat()
        } else {
            1f
        }
    }

    private fun processSample(sample: Float, channels: Int): Float {
        val ch = chIdx
        chIdx = (chIdx + 1) % channels
        if (sampleCounter == 0) {
            refreshFiltersIfNeeded()
        }
        sampleCounter = (sampleCounter + 1) % 256

        val enabled = sharedEnabled
        val out = if (!enabled) {
            if (wasEnabled) {
                filters.forEach { it.reset() }
                wasEnabled = false
            }
            sample
        } else {
            wasEnabled = true
            var s = sample * cachedHeadroom
            for (i in 0 until 10) {
                s = filters[i].process(ch, s)
            }
            s.coerceIn(-1f, 1f)
        }

        tapAcc += out
        if (ch + 1 == channels) {
            tapChunk[tapIdx] = tapAcc / channels.toFloat()
            tapAcc = 0f
            tapIdx++
            if (tapIdx >= 256) {
                tap.pushChunk(tapChunk, 256)
                tapIdx = 0
            }
        }
        return out
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val remaining = inputBuffer.remaining()
        if (remaining == 0) return
        val outBuffer = replaceOutputBuffer(remaining)
        val channels = inputAudioFormat.channelCount.coerceAtLeast(1)

        if (inputAudioFormat.encoding == C.ENCODING_PCM_16BIT) {
            while (inputBuffer.remaining() >= 2) {
                val raw = inputBuffer.short
                val f = raw.toFloat() / 32768f
                val outF = processSample(f, channels)
                val outS = (outF * 32767f).toInt().coerceIn(-32768, 32767).toShort()
                outBuffer.putShort(outS)
            }
        } else if (inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT) {
            while (inputBuffer.remaining() >= 4) {
                val f = inputBuffer.float
                outBuffer.putFloat(processSample(f, channels))
            }
        }

        outBuffer.flip()
    }

    override fun onFlush() {
        filters.forEach { it.reset() }
        chIdx = 0
        tapIdx = 0
        tapAcc = 0f
        sampleCounter = 0
    }

    override fun onReset() {
        onFlush()
    }
}

@OptIn(UnstableApi::class)
object AudioEngineBridge {
    val tap = AudioTap()
    val processor = NarratorAudioProcessor(tap)

    fun syncEq(cfg: EqConfig) {
        processor.updateConfig(cfg)
    }
}
