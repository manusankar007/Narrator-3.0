package com.narrator.audio

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import java.io.FileOutputStream
import kotlin.math.max
import kotlin.math.min

object CoverUtils {
    data class ProcessedCover(
        val coverPath: String,
        val backdropPath: String,
        val dominantRgb: Triple<Int, Int, Int>?
    )

    fun saveProcessedCover(context: Context, bookId: String, rawBytes: ByteArray): ProcessedCover? {
        return runCatching {
            val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, opts)
            val maxDim = max(opts.outWidth, opts.outHeight)
            var sample = 1
            while (maxDim / sample > 640) sample *= 2
            val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sample }
            val decoded = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, decodeOpts)
                ?: return null

            val dir = File(context.cacheDir, "covers").apply { mkdirs() }
            val thumb = scaleSquareFit(decoded, 320)
            val dominant = extractDominantColor(thumb)

            val coverFile = File(dir, "$bookId.jpg")
            FileOutputStream(coverFile).use { out ->
                thumb.compress(Bitmap.CompressFormat.JPEG, 88, out)
            }

            val tiny = scaleSquareFit(decoded, 48)
            val blurred = boxBlur(tiny, 5)
            val bgFile = File(dir, "${bookId}_bg.jpg")
            FileOutputStream(bgFile).use { out ->
                blurred.compress(Bitmap.CompressFormat.JPEG, 82, out)
            }

            if (thumb !== decoded) thumb.recycle()
            if (tiny !== decoded) tiny.recycle()
            blurred.recycle()
            decoded.recycle()

            ProcessedCover(coverFile.absolutePath, bgFile.absolutePath, dominant)
        }.getOrNull()
    }

    private fun scaleSquareFit(src: Bitmap, maxEdge: Int): Bitmap {
        val w = src.width
        val h = src.height
        if (w <= maxEdge && h <= maxEdge) return src
        val scale = maxEdge.toFloat() / max(w, h).toFloat()
        val nw = max(1, (w * scale).toInt())
        val nh = max(1, (h * scale).toInt())
        return Bitmap.createScaledBitmap(src, nw, nh, true)
    }

    private fun boxBlur(src: Bitmap, radius: Int): Bitmap {
        val w = src.width
        val h = src.height
        val pix = IntArray(w * h)
        src.getPixels(pix, 0, w, 0, 0, w, h)
        val tmp = IntArray(w * h)
        val out = IntArray(w * h)
        // Horizontal pass
        for (y in 0 until h) {
            for (x in 0 until w) {
                var r = 0; var g = 0; var b = 0; var cnt = 0
                val x0 = max(0, x - radius)
                val x1 = min(w - 1, x + radius)
                for (nx in x0..x1) {
                    val c = pix[y * w + nx]
                    r += (c shr 16) and 0xFF
                    g += (c shr 8) and 0xFF
                    b += c and 0xFF
                    cnt++
                }
                tmp[y * w + x] = (0xFF shl 24) or ((r / cnt) shl 16) or ((g / cnt) shl 8) or (b / cnt)
            }
        }
        // Vertical pass
        for (y in 0 until h) {
            for (x in 0 until w) {
                var r = 0; var g = 0; var b = 0; var cnt = 0
                val y0 = max(0, y - radius)
                val y1 = min(h - 1, y + radius)
                for (ny in y0..y1) {
                    val c = tmp[ny * w + x]
                    r += (c shr 16) and 0xFF
                    g += (c shr 8) and 0xFF
                    b += c and 0xFF
                    cnt++
                }
                out[y * w + x] = (0xFF shl 24) or ((r / cnt) shl 16) or ((g / cnt) shl 8) or (b / cnt)
            }
        }
        return Bitmap.createBitmap(out, w, h, Bitmap.Config.ARGB_8888)
    }

    fun extractDominantColor(bmp: Bitmap): Triple<Int, Int, Int>? {
        val w = bmp.width
        val h = bmp.height
        val pix = IntArray(w * h)
        bmp.getPixels(pix, 0, w, 0, 0, w, h)
        val rSum = LongArray(12)
        val gSum = LongArray(12)
        val bSum = LongArray(12)
        val counts = LongArray(12)

        var idx = 0
        while (idx < pix.size) {
            val c = pix[idx]
            idx += 4
            val a = (c ushr 24) and 0xFF
            if (a < 200) continue
            val ri = (c ushr 16) and 0xFF
            val gi = (c ushr 8) and 0xFF
            val bi = c and 0xFF
            val r = ri.toFloat()
            val g = gi.toFloat()
            val b = bi.toFloat()
            val mx = max(r, max(g, b))
            val mn = min(r, min(g, b))
            val delta = mx - mn
            if (mx < 40f || mn > 225f || delta < 28f) continue
            val sat = delta / mx
            if (sat < 0.25f) continue

            val hue = when {
                kotlin.math.abs(mx - r) < 1e-3f -> (((g - b) / delta) % 6f + 6f) % 6f
                kotlin.math.abs(mx - g) < 1e-3f -> (b - r) / delta + 2f
                else -> (r - g) / delta + 4f
            }
            val bucket = (hue * 2f).toInt().coerceIn(0, 11)
            rSum[bucket] += ri.toLong()
            gSum[bucket] += gi.toLong()
            bSum[bucket] += bi.toLong()
            counts[bucket] += 1L
        }

        var bestBucket = -1
        var bestCount = 0L
        for (i in 0 until 12) {
            if (counts[i] > bestCount) {
                bestCount = counts[i]
                bestBucket = i
            }
        }
        if (bestBucket < 0) return null
        return Triple(
            (rSum[bestBucket] / bestCount).toInt(),
            (gSum[bestBucket] / bestCount).toInt(),
            (bSum[bestBucket] / bestCount).toInt()
        )
    }
}
