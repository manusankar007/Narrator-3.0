package com.narrator.audio

import android.content.Context
import android.net.Uri
import java.io.FileInputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.channels.FileChannel

data class ParsedChapter(val startSecs: Float, val title: String)

object ChaptersParser {
    fun readChapters(context: Context, uri: Uri, totalDurSecs: Float): List<ParsedChapter> {
        return runCatching {
            context.contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                FileInputStream(pfd.fileDescriptor).use { fis ->
                    val channel = fis.channel
                    val moov = readMoov(channel) ?: return emptyList()
                    val raw = parseChpl(moov) ?: parseQuickTimeChapters(channel, moov)
                    if (raw.size <= 1) return emptyList()
                    val cleaned = raw
                        .filter { it.startSecs >= 0f && (totalDurSecs <= 0f || it.startSecs < totalDurSecs) }
                        .sortedBy { it.startSecs }
                    if (cleaned.size <= 1) emptyList() else cleaned
                }
            } ?: emptyList()
        }.getOrDefault(emptyList())
    }

    private fun readMoov(ch: FileChannel): ByteArray? {
        val len = ch.size()
        var pos = 0L
        val hdr = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN)
        while (pos + 8L <= len) {
            hdr.clear()
            ch.position(pos)
            if (readFully(ch, hdr) < 8) return null
            hdr.flip()
            var size = hdr.int.toLong() and 0xFFFFFFFFL
            val type = ByteArray(4)
            hdr.get(type)
            var head = 8L
            if (size == 1L) {
                val ext = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN)
                if (readFully(ch, ext) < 8) return null
                ext.flip()
                size = ext.long
                head = 16L
            } else if (size == 0L) {
                size = len - pos
            }
            if (size < head) return null
            if (type.contentEquals("moov".toByteArray(Charsets.US_ASCII))) {
                val bodySize = size - head
                if (bodySize <= 0L || bodySize > 64_000_000L) return null
                val buf = ByteBuffer.allocate(bodySize.toInt())
                if (readFully(ch, buf) < bodySize.toInt()) return null
                return buf.array()
            }
            pos += size
        }
        return null
    }

    private fun readFully(ch: FileChannel, dst: ByteBuffer): Int {
        var total = 0
        while (dst.hasRemaining()) {
            val n = ch.read(dst)
            if (n <= 0) break
            total += n
        }
        return total
    }

    private fun u32At(b: ByteArray, i: Int): Long? {
        if (i < 0 || i + 4 > b.size) return null
        return ((b[i].toLong() and 0xFF) shl 24) or
            ((b[i + 1].toLong() and 0xFF) shl 16) or
            ((b[i + 2].toLong() and 0xFF) shl 8) or
            (b[i + 3].toLong() and 0xFF)
    }

    private fun u64At(b: ByteArray, i: Int): Long? {
        if (i < 0 || i + 8 > b.size) return null
        var v = 0L
        for (k in 0 until 8) {
            v = (v shl 8) or (b[i + k].toLong() and 0xFF)
        }
        return v
    }

    private data class Atom(val type: String, val start: Int, val end: Int)

    private fun children(buf: ByteArray, from: Int, to: Int): List<Atom> {
        val out = mutableListOf<Atom>()
        var i = from
        while (i + 8 <= to) {
            val sz = u32At(buf, i) ?: break
            val type = String(buf, i + 4, 4, Charsets.US_ASCII)
            val head: Int
            val size: Long
            when (sz) {
                1L -> {
                    head = 16
                    size = u64At(buf, i + 8) ?: break
                }
                0L -> {
                    head = 8
                    size = (to - i).toLong()
                }
                else -> {
                    head = 8
                    size = sz
                }
            }
            if (size < head || i + size > to) break
            out.add(Atom(type, i + head, (i + size).toInt()))
            i = (i + size).toInt()
        }
        return out
    }

    private fun findAtom(buf: ByteArray, from: Int, to: Int, vararg path: String): Atom? {
        var curStart = from
        var curEnd = to
        var last: Atom? = null
        for (p in path) {
            val found = children(buf, curStart, curEnd).firstOrNull { it.type == p } ?: return null
            last = found
            curStart = found.start
            curEnd = found.end
        }
        return last
    }

    private fun parseChpl(moov: ByteArray): List<ParsedChapter>? {
        val atom = findAtom(moov, 0, moov.size, "udta", "chpl")
        var pos: Int
        val end: Int
        if (atom != null) {
            pos = atom.start
            end = atom.end
        } else {
            val sig = "chpl".toByteArray(Charsets.US_ASCII)
            var idx = -1
            for (i in 0..(moov.size - 4)) {
                if (moov[i] == sig[0] && moov[i + 1] == sig[1] && moov[i + 2] == sig[2] && moov[i + 3] == sig[3]) {
                    idx = i
                    break
                }
            }
            if (idx < 0) return null
            pos = idx + 4
            end = moov.size
        }
        if (pos + 5 > end) return null
        val ver = moov[pos].toInt() and 0xFF
        pos += 4
        if (ver == 1) pos += 4
        if (pos >= end) return null
        val count = moov[pos].toInt() and 0xFF
        pos += 1
        val out = mutableListOf<ParsedChapter>()
        for (k in 0 until count) {
            if (pos + 9 > end) break
            val t = u64At(moov, pos) ?: break
            val len = moov[pos + 8].toInt() and 0xFF
            pos += 9
            if (pos + len > end) break
            val title = String(moov, pos, len, Charsets.UTF_8).trim()
            pos += len
            out.add(ParsedChapter(t.toFloat() / 1e7f, title.ifBlank { "Chapter ${k + 1}" }))
        }
        return out.takeIf { it.isNotEmpty() }
    }

    private fun parseQuickTimeChapters(ch: FileChannel, moov: ByteArray): List<ParsedChapter> {
        val traks = children(moov, 0, moov.size).filter { it.type == "trak" }
        for (trak in traks) {
            val parsed = parseQtTrack(ch, moov, trak)
            if (!parsed.isNullOrEmpty()) return parsed
        }
        return emptyList()
    }

    private fun parseQtTrack(ch: FileChannel, moov: ByteArray, trak: Atom): List<ParsedChapter>? {
        val hdlr = findAtom(moov, trak.start, trak.end, "mdia", "hdlr") ?: return null
        if (hdlr.start + 12 > hdlr.end) return null
        val hType = String(moov, hdlr.start + 8, 4, Charsets.US_ASCII)
        if (hType !in setOf("text", "sbtl", "subt")) return null

        val mdhd = findAtom(moov, trak.start, trak.end, "mdia", "mdhd") ?: return null
        if (mdhd.start >= mdhd.end) return null
        val ver = moov[mdhd.start].toInt() and 0xFF
        val ts = (if (ver == 1) u32At(moov, mdhd.start + 20) else u32At(moov, mdhd.start + 12))?.toDouble() ?: return null
        if (ts <= 0.0) return null

        val stbl = findAtom(moov, trak.start, trak.end, "mdia", "minf", "stbl") ?: return null
        val stts = findAtom(moov, stbl.start, stbl.end, "stts") ?: return null
        val sttsCount = u32At(moov, stts.start + 4)?.toInt() ?: return null
        val starts = mutableListOf<Long>()
        var acc = 0L
        for (k in 0 until sttsCount) {
            val sc = u32At(moov, stts.start + 8 + 8 * k) ?: return null
            val sd = u32At(moov, stts.start + 12 + 8 * k) ?: return null
            for (j in 0L until sc) {
                starts.add(acc)
                acc += sd
                if (starts.size > 5000) return null
            }
        }

        val stsz = findAtom(moov, stbl.start, stbl.end, "stsz") ?: return null
        val fixed = u32At(moov, stsz.start + 4) ?: return null
        val count = u32At(moov, stsz.start + 8)?.toInt() ?: return null
        if (count > 5000) return null
        val sizes = IntArray(count)
        for (i in 0 until count) {
            val s = if (fixed != 0L) fixed else (u32At(moov, stsz.start + 12 + 4 * i) ?: return null)
            if (s > 65_536L) return null
            sizes[i] = s.toInt()
        }

        val stco = findAtom(moov, stbl.start, stbl.end, "stco")
        val co64 = findAtom(moov, stbl.start, stbl.end, "co64")
        val chunkOffsets: LongArray = when {
            stco != null -> {
                val c = u32At(moov, stco.start + 4)?.toInt() ?: return null
                LongArray(c) { i -> u32At(moov, stco.start + 8 + 4 * i) ?: return null }
            }
            co64 != null -> {
                val c = u32At(moov, co64.start + 4)?.toInt() ?: return null
                LongArray(c) { i -> u64At(moov, co64.start + 8 + 8 * i) ?: return null }
            }
            else -> return null
        }

        val stsc = findAtom(moov, stbl.start, stbl.end, "stsc") ?: return null
        val stscCount = u32At(moov, stsc.start + 4)?.toInt() ?: return null
        val stscEntries = Array(stscCount) { k ->
            val firstChunk = (u32At(moov, stsc.start + 8 + 12 * k) ?: return null).toInt()
            val samplesPerChunk = (u32At(moov, stsc.start + 12 + 12 * k) ?: return null).toInt()
            firstChunk to samplesPerChunk
        }

        val sampleOffsets = LongArray(count)
        var si = 0
        for (ci in chunkOffsets.indices) {
            val chunkNum = ci + 1
            var spc = 1
            for (entry in stscEntries) {
                if (entry.first <= chunkNum) spc = entry.second else break
            }
            var offset = chunkOffsets[ci]
            for (j in 0 until spc) {
                if (si >= count) break
                sampleOffsets[si] = offset
                offset += sizes[si]
                si++
            }
        }
        if (si < count) return null

        val n = minOf(starts.size, count)
        val out = mutableListOf<ParsedChapter>()
        for (i in 0 until n) {
            val sz = sizes[i]
            if (sz < 2) continue
            val buf = ByteBuffer.allocate(sz)
            ch.position(sampleOffsets[i])
            if (readFully(ch, buf) < sz) return null
            val bytes = buf.array()
            val txtLen = ((bytes[0].toInt() and 0xFF) shl 8) or (bytes[1].toInt() and 0xFF)
            val safeLen = txtLen.coerceAtMost(sz - 2)
            val title = String(bytes, 2, safeLen, Charsets.UTF_8).trim()
            if (title.isNotEmpty()) {
                out.add(ParsedChapter((starts[i].toDouble() / ts).toFloat(), title))
            }
        }
        return out.takeIf { it.isNotEmpty() }
    }
}
