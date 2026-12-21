package com.narrator.audio

import android.content.Context
import android.net.Uri
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.FileInputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.channels.FileChannel

data class ParsedChapter(val startSecs: Float, val title: String)

data class Mp4Info(
    val title: String? = null,
    val artist: String? = null,
    val albumArtist: String? = null,
    val album: String? = null,
    val genre: String? = null,
    val year: Int? = null,
    val trackNum: Int? = null,
    val discNum: Int? = null,
    val composer: String? = null,
    val durSecs: Float = 0f,
    val coverBytes: ByteArray? = null,
    val chapters: List<ParsedChapter> = emptyList()
)

object ChaptersParser {
    private const val MAX_COVER_BYTES = 6 * 1024 * 1024
    private const val SELECTIVE_MOOV_THRESHOLD = 512L * 1024L
    private val CHAPTER_TRACK_TYPES = setOf("text", "sbtl", "subt")

    fun readChapters(context: Context, uri: Uri, totalDurSecs: Float): List<ParsedChapter> {
        return readMp4Info(context, uri, totalDurSecs)?.chapters ?: emptyList()
    }

    /**
     * Single-pass MP4/M4B/M4A reader: seeks directly to the `moov` atom (skipping `mdat`
     * without downloading audio bytes on range-capable cloud providers like Google Drive),
     * then extracts duration (`mvhd`), iTunes tags/cover (`udta/meta/ilst`), and chapters
     * (`chpl` or QuickTime chapter track) all from memory.
     */
    fun readMp4Info(context: Context, uri: Uri, knownDurSecs: Float = 0f): Mp4Info? {
        return runCatching {
            val t0 = System.currentTimeMillis()
            context.contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                val tOpen = System.currentTimeMillis()
                FileInputStream(pfd.fileDescriptor).use { fis ->
                    val channel = fis.channel
                    val moov = readMoov(channel, pfd.statSize) ?: run {
                        Log.w("NarratorScan", "readMp4Info moov=null statSize=${pfd.statSize} uri=$uri")
                        return null
                    }
                    val tMoov = System.currentTimeMillis()
                    val mvhdDur = parseMvhdDuration(moov)
                    val totalDur = if (knownDurSecs > 0f) knownDurSecs else mvhdDur
                    val tags = parseIlst(moov)
                    // Match desktop behavior: only accept Nero `chpl` if it has > 1 chapter;
                    // otherwise fall through to QuickTime text/subtitle chapter tracks.
                    val chplChapters = parseChpl(moov)
                    val rawChapters = if (chplChapters != null && chplChapters.size > 1) {
                        chplChapters
                    } else {
                        parseQuickTimeChapters(channel, moov)
                    }
                    val tEnd = System.currentTimeMillis()
                    Log.i("NarratorScan", "mp4 done: open=${tOpen - t0}ms moov=${tMoov - tOpen}ms (${moov.size}B) chaps=${tEnd - tMoov}ms n=${rawChapters.size}")
                    val chapters = if (rawChapters.size <= 1) {
                        emptyList()
                    } else {
                        val cleaned = rawChapters
                            .filter { it.startSecs >= 0f && (totalDur <= 0f || it.startSecs < totalDur) }
                            .sortedBy { it.startSecs }
                        if (cleaned.size <= 1) emptyList() else cleaned
                    }
                    tags.copy(durSecs = mvhdDur, chapters = chapters)
                }
            }
        }.onFailure { e ->
            Log.w("NarratorScan", "readMp4Info failed for $uri: ${e.javaClass.simpleName}: ${e.message}")
        }.getOrNull()
    }

    private fun readMoov(ch: FileChannel, statSize: Long = -1L): ByteArray? {
        val chLen = runCatching { ch.size() }.getOrDefault(0L)
        val len = when {
            chLen > 8L -> chLen
            statSize > 8L -> statSize
            else -> Long.MAX_VALUE
        }
        var pos = 0L
        var boxes = 0
        while (pos + 8L <= len && boxes < 128) {
            boxes++
            val box = readBoxHeader(ch, pos, len) ?: return null
            if (box.type == "moov") {
                val bodySize = box.end - box.bodyStart
                if (bodySize <= 0L || bodySize > 128_000_000L) return null
                return if (bodySize > SELECTIVE_MOOV_THRESHOLD) {
                    readSelectiveMoov(ch, box.bodyStart, box.end)
                } else {
                    readRange(ch, box.bodyStart, box.end, SELECTIVE_MOOV_THRESHOLD.toInt())
                }
            }
            pos = box.end
        }
        return null
    }

    private data class BoxHeader(val type: String, val bodyStart: Long, val end: Long)

    private fun readBoxHeader(ch: FileChannel, pos: Long, limit: Long): BoxHeader? {
        if (pos + 8L > limit) return null
        val hdr = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN)
        ch.position(pos)
        if (readFully(ch, hdr) < 8) return null
        hdr.flip()
        var size = hdr.int.toLong() and 0xFFFFFFFFL
        val typeBytes = ByteArray(4)
        hdr.get(typeBytes)
        val type = String(typeBytes, Charsets.ISO_8859_1)
        var head = 8L
        if (size == 1L) {
            if (pos + 16L > limit) return null
            val ext = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN)
            if (readFully(ch, ext) < 8) return null
            ext.flip()
            size = ext.long
            head = 16L
        } else if (size == 0L) {
            if (limit == Long.MAX_VALUE) return null
            size = limit - pos
        }
        if (size < head || size > limit - pos) return null
        return BoxHeader(type, pos + head, pos + size)
    }

    private fun readRange(ch: FileChannel, start: Long, end: Long, maxBytes: Int): ByteArray? {
        val lenLong = end - start
        if (lenLong < 0L || lenLong > maxBytes.toLong()) return null
        val len = lenLong.toInt()
        if (len == 0) return ByteArray(0)
        val buf = ByteBuffer.allocate(len)
        ch.position(start)
        if (readFully(ch, buf) < len) return null
        return buf.array()
    }

    private fun writeBox(out: ByteArrayOutputStream, type: String, body: ByteArray) {
        val total = body.size + 8
        out.write((total ushr 24) and 0xFF)
        out.write((total ushr 16) and 0xFF)
        out.write((total ushr 8) and 0xFF)
        out.write(total and 0xFF)
        val tb = type.toByteArray(Charsets.ISO_8859_1)
        for (i in 0 until 4) out.write(if (i < tb.size) tb[i].toInt() and 0xFF else 0x20)
        out.write(body)
    }

    /**
     * Walks a large `moov` (>512 KB) selectively so multi-MB audio sample tables
     * (`trak/mdia/minf/stbl`) are skipped without reading them over slow cloud SAF streams.
     */
    private fun readSelectiveMoov(ch: FileChannel, bodyStart: Long, bodyEnd: Long): ByteArray? {
        val out = ByteArrayOutputStream(128 * 1024)
        var pos = bodyStart
        var count = 0
        while (pos + 8L <= bodyEnd && count < 512) {
            count++
            val box = readBoxHeader(ch, pos, bodyEnd) ?: break
            val bodySize = box.end - box.bodyStart
            when (box.type) {
                "mvhd", "udta", "meta" -> {
                    readRange(ch, box.bodyStart, box.end, 24 * 1024 * 1024)?.let {
                        writeBox(out, box.type, it)
                    }
                }
                "trak" -> {
                    val trakBody = if (bodySize <= 256L * 1024L) {
                        readRange(ch, box.bodyStart, box.end, 256 * 1024)
                    } else {
                        readSelectiveTrak(ch, box.bodyStart, box.end)
                    }
                    if (trakBody != null) writeBox(out, "trak", trakBody)
                }
            }
            pos = box.end
        }
        return out.toByteArray().takeIf { it.isNotEmpty() }
    }

    private fun readSelectiveTrak(ch: FileChannel, trakStart: Long, trakEnd: Long): ByteArray? {
        val out = ByteArrayOutputStream(4096)
        var pos = trakStart
        var count = 0
        while (pos + 8L <= trakEnd && count < 128) {
            count++
            val box = readBoxHeader(ch, pos, trakEnd) ?: break
            val bodySize = box.end - box.bodyStart
            when (box.type) {
                "tkhd", "tref" -> {
                    readRange(ch, box.bodyStart, box.end, 256 * 1024)?.let {
                        writeBox(out, box.type, it)
                    }
                }
                "mdia" -> {
                    val mdiaBody = if (bodySize <= 256L * 1024L) {
                        readRange(ch, box.bodyStart, box.end, 256 * 1024)
                    } else {
                        readSelectiveMdia(ch, box.bodyStart, box.end)
                    }
                    if (mdiaBody != null) writeBox(out, "mdia", mdiaBody)
                }
            }
            pos = box.end
        }
        return out.toByteArray().takeIf { it.isNotEmpty() }
    }

    private fun readSelectiveMdia(ch: FileChannel, mdiaStart: Long, mdiaEnd: Long): ByteArray? {
        val boxes = mutableListOf<BoxHeader>()
        var pos = mdiaStart
        var count = 0
        while (pos + 8L <= mdiaEnd && count < 64) {
            count++
            val box = readBoxHeader(ch, pos, mdiaEnd) ?: break
            boxes.add(box)
            pos = box.end
        }
        var hdlrType: String? = null
        val out = ByteArrayOutputStream(2048)
        for (box in boxes) {
            if (box.type == "mdhd" || box.type == "hdlr") {
                val data = readRange(ch, box.bodyStart, box.end, 64 * 1024) ?: continue
                if (box.type == "hdlr" && data.size >= 12) {
                    hdlrType = String(data, 8, 4, Charsets.US_ASCII)
                }
                writeBox(out, box.type, data)
            }
        }
        if (hdlrType == null || hdlrType in CHAPTER_TRACK_TYPES) {
            for (box in boxes) {
                if (box.type == "minf") {
                    readRange(ch, box.bodyStart, box.end, 16 * 1024 * 1024)?.let {
                        writeBox(out, "minf", it)
                    }
                }
            }
        }
        return out.toByteArray().takeIf { it.isNotEmpty() }
    }

    private fun parseMvhdDuration(moov: ByteArray): Float {
        val mvhd = findAtom(moov, 0, moov.size, "mvhd") ?: return 0f
        if (mvhd.start >= mvhd.end) return 0f
        val ver = moov[mvhd.start].toInt() and 0xFF
        val timescale: Long
        val duration: Long
        if (ver == 1) {
            timescale = u32At(moov, mvhd.start + 20) ?: return 0f
            duration = u64At(moov, mvhd.start + 24) ?: return 0f
        } else {
            timescale = u32At(moov, mvhd.start + 12) ?: return 0f
            duration = u32At(moov, mvhd.start + 16) ?: return 0f
        }
        if (timescale <= 0L || duration <= 0L) return 0f
        return (duration.toDouble() / timescale.toDouble()).toFloat()
    }

    private fun parseIlst(moov: ByteArray): Mp4Info {
        val meta = findAtom(moov, 0, moov.size, "udta", "meta")
            ?: findAtom(moov, 0, moov.size, "meta")
            ?: return Mp4Info()
        val ilst = (if (meta.start + 4 <= meta.end) children(moov, meta.start + 4, meta.end).firstOrNull { it.type == "ilst" } else null)
            ?: children(moov, meta.start, meta.end).firstOrNull { it.type == "ilst" }
            ?: return Mp4Info()

        var title: String? = null
        var artist: String? = null
        var albumArtist: String? = null
        var album: String? = null
        var genre: String? = null
        var year: Int? = null
        var trackNum: Int? = null
        var discNum: Int? = null
        var composer: String? = null
        var coverBytes: ByteArray? = null

        for (item in children(moov, ilst.start, ilst.end)) {
            val data = children(moov, item.start, item.end).firstOrNull { it.type == "data" } ?: continue
            if (data.start + 8 > data.end) continue
            val typeInd = u32At(moov, data.start)?.toInt() ?: continue
            val pStart = data.start + 8
            val pLen = data.end - pStart
            if (pLen <= 0) continue

            when (item.type) {
                "\u00a9nam" -> if (title == null) title = decodeIlstText(moov, pStart, pLen, typeInd)
                "\u00a9ART" -> if (artist == null) artist = decodeIlstText(moov, pStart, pLen, typeInd)
                "aART" -> if (albumArtist == null) albumArtist = decodeIlstText(moov, pStart, pLen, typeInd)
                "\u00a9alb" -> if (album == null) album = decodeIlstText(moov, pStart, pLen, typeInd)
                "\u00a9gen" -> if (genre == null) genre = decodeIlstText(moov, pStart, pLen, typeInd)
                "gnre" -> if (genre == null && pLen >= 2) {
                    val idx = (((moov[pStart].toInt() and 0xFF) shl 8) or (moov[pStart + 1].toInt() and 0xFF)) - 1
                    genre = Id3TagReader.id3v1GenreName(idx)
                }
                "\u00a9day" -> if (year == null) year = decodeIlstText(moov, pStart, pLen, typeInd)?.take(4)?.toIntOrNull()
                "trkn" -> if (trackNum == null && pLen >= 4) {
                    val n = ((moov[pStart + 2].toInt() and 0xFF) shl 8) or (moov[pStart + 3].toInt() and 0xFF)
                    if (n > 0) trackNum = n
                }
                "disk" -> if (discNum == null && pLen >= 4) {
                    val n = ((moov[pStart + 2].toInt() and 0xFF) shl 8) or (moov[pStart + 3].toInt() and 0xFF)
                    if (n > 0) discNum = n
                }
                "\u00a9wrt" -> if (composer == null) composer = decodeIlstText(moov, pStart, pLen, typeInd)
                "covr" -> if (coverBytes == null && pLen in 1..MAX_COVER_BYTES) {
                    coverBytes = moov.copyOfRange(pStart, data.end)
                }
            }
        }

        return Mp4Info(
            title = title,
            artist = artist,
            albumArtist = albumArtist,
            album = album,
            genre = genre,
            year = year,
            trackNum = trackNum,
            discNum = discNum,
            composer = composer,
            coverBytes = coverBytes
        )
    }

    private fun decodeIlstText(buf: ByteArray, start: Int, len: Int, typeInd: Int): String? {
        val cs = if (typeInd == 2) Charsets.UTF_16BE else Charsets.UTF_8
        return String(buf, start, len, cs).substringBefore('\u0000').trim().takeIf { it.isNotEmpty() }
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
            val type = String(buf, i + 4, 4, Charsets.ISO_8859_1)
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
        // Prefer tracks explicitly referenced by `tref/chap` from another track (e.g. the audio track).
        val chapIds = mutableSetOf<Long>()
        for (trak in traks) {
            val chap = findAtom(moov, trak.start, trak.end, "tref", "chap") ?: continue
            var p = chap.start
            while (p + 4 <= chap.end) {
                u32At(moov, p)?.let { chapIds.add(it) }
                p += 4
            }
        }
        val ordered = if (chapIds.isNotEmpty()) {
            val (preferred, rest) = traks.partition { trakId(moov, it) in chapIds }
            preferred + rest
        } else {
            traks
        }
        for (trak in ordered) {
            val parsed = parseQtTrack(ch, moov, trak)
            if (parsed != null && parsed.size > 1) return parsed
        }
        return emptyList()
    }

    private fun trakId(moov: ByteArray, trak: Atom): Long? {
        val tkhd = findAtom(moov, trak.start, trak.end, "tkhd") ?: return null
        if (tkhd.start >= tkhd.end) return null
        val ver = moov[tkhd.start].toInt() and 0xFF
        return if (ver == 1) u32At(moov, tkhd.start + 20) else u32At(moov, tkhd.start + 12)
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
        if (stts.start + 8 > stts.end) return null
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
        if (stsz.start + 12 > stsz.end) return null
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
                if (stco.start + 8 > stco.end) return null
                val c = u32At(moov, stco.start + 4)?.toInt() ?: return null
                LongArray(c) { i -> u32At(moov, stco.start + 8 + 4 * i) ?: return null }
            }
            co64 != null -> {
                if (co64.start + 8 > co64.end) return null
                val c = u32At(moov, co64.start + 4)?.toInt() ?: return null
                LongArray(c) { i -> u64At(moov, co64.start + 8 + 8 * i) ?: return null }
            }
            else -> return null
        }

        val stsc = findAtom(moov, stbl.start, stbl.end, "stsc") ?: return null
        if (stsc.start + 8 > stsc.end) return null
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

        val n = minOf(starts.size, si)
        val out = mutableListOf<ParsedChapter>()
        var idx = 0
        while (idx < n) {
            val sz0 = sizes[idx]
            if (sz0 < 2) {
                out.add(ParsedChapter((starts[idx].toDouble() / ts).toFloat(), "Chapter ${idx + 1}"))
                idx++
                continue
            }
            // Coalesce contiguous or nearby ascending samples to minimize SAF round-trips.
            val spanStart = sampleOffsets[idx]
            var spanEnd = spanStart + sz0
            var batchEndIdx = idx + 1
            while (batchEndIdx < n) {
                val nextSz = sizes[batchEndIdx]
                if (nextSz < 2) break
                val nextOff = sampleOffsets[batchEndIdx]
                val nextEnd = nextOff + nextSz
                if (nextOff < spanEnd || nextOff - spanEnd > 65_536L || nextEnd - spanStart > 262_144L) break
                spanEnd = nextEnd
                batchEndIdx++
            }
            val spanLen = (spanEnd - spanStart).toInt()
            val spanBuf = ByteBuffer.allocate(spanLen)
            ch.position(spanStart)
            if (readFully(ch, spanBuf) < spanLen) break
            val bytes = spanBuf.array()
            for (k in idx until batchEndIdx) {
                val rel = (sampleOffsets[k] - spanStart).toInt()
                val title = decodeChapterSample(bytes, rel, sizes[k])
                out.add(ParsedChapter((starts[k].toDouble() / ts).toFloat(), title.ifBlank { "Chapter ${k + 1}" }))
            }
            idx = batchEndIdx
        }
        return out.takeIf { it.isNotEmpty() }
    }

    private fun decodeChapterSample(bytes: ByteArray, off: Int, sz: Int): String {
        val txtLen = ((bytes[off].toInt() and 0xFF) shl 8) or (bytes[off + 1].toInt() and 0xFF)
        val safeLen = txtLen.coerceIn(0, sz - 2)
        return if (safeLen >= 2 && bytes[off + 2] == 0xFE.toByte() && bytes[off + 3] == 0xFF.toByte()) {
            String(bytes, off + 4, safeLen - 2, Charsets.UTF_16BE).trim()
        } else if (safeLen >= 2 && bytes[off + 2] == 0xFF.toByte() && bytes[off + 3] == 0xFE.toByte()) {
            String(bytes, off + 4, safeLen - 2, Charsets.UTF_16LE).trim()
        } else {
            String(bytes, off + 2, safeLen, Charsets.UTF_8).trim()
        }
    }
}
