package com.narrator.audio

import android.content.Context
import android.net.Uri
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.nio.charset.Charset

/**
 * Pure-Kotlin ID3v2.2 / v2.3 / v2.4 header reader operating directly on an InputStream.
 * Reads only the tag header bytes (never loads the audio stream), making it fast and
 * reliable across SAF tree URIs, SD cards, and cloud providers where MediaMetadataRetriever
 * may fail or omit tags.
 */
object Id3TagReader {
    data class TagData(
        val title: String? = null,
        val artist: String? = null,
        val album: String? = null,
        val albumArtist: String? = null,
        val genre: String? = null,
        val year: Int? = null,
        val trackNum: Int? = null,
        val discNum: Int? = null,
        val composer: String? = null,
        val coverBytes: ByteArray? = null
    )

    private const val MAX_TAG_BYTES = 16 * 1024 * 1024 // 16 MB safety cap
    private const val MAX_COVER_BYTES = 6 * 1024 * 1024

    fun read(context: Context, uri: Uri): TagData? = runCatching {
        context.contentResolver.openInputStream(uri)?.use { stream ->
            parse(stream)
        }
    }.onFailure { e ->
        Log.w("NarratorScan", "Id3TagReader failed for $uri: ${e.javaClass.simpleName}: ${e.message}")
    }.getOrNull()

    private fun readFully(stream: InputStream, buf: ByteArray, offset: Int, len: Int): Int {
        var total = 0
        while (total < len) {
            val n = stream.read(buf, offset + total, len - total)
            if (n <= 0) break
            total += n
        }
        return total
    }

    private fun readSyncSafeInt(b: ByteArray, off: Int): Int =
        ((b[off].toInt() and 0x7F) shl 21) or
            ((b[off + 1].toInt() and 0x7F) shl 14) or
            ((b[off + 2].toInt() and 0x7F) shl 7) or
            (b[off + 3].toInt() and 0x7F)

    private fun readBeInt(b: ByteArray, off: Int): Int =
        ((b[off].toInt() and 0xFF) shl 24) or
            ((b[off + 1].toInt() and 0xFF) shl 16) or
            ((b[off + 2].toInt() and 0xFF) shl 8) or
            (b[off + 3].toInt() and 0xFF)

    private fun readBe24(b: ByteArray, off: Int): Int =
        ((b[off].toInt() and 0xFF) shl 16) or
            ((b[off + 1].toInt() and 0xFF) shl 8) or
            (b[off + 2].toInt() and 0xFF)

    private fun parse(stream: InputStream): TagData? {
        val header = ByteArray(10)
        if (readFully(stream, header, 0, 10) < 10) return null
        if (header[0] != 'I'.code.toByte() || header[1] != 'D'.code.toByte() || header[2] != '3'.code.toByte()) {
            return null
        }

        val major = header[3].toInt() and 0xFF
        val flags = header[5].toInt() and 0xFF
        val tagSize = readSyncSafeInt(header, 6)
        if (major !in 2..4 || tagSize <= 0 || tagSize > MAX_TAG_BYTES) return null

        var body = ByteArray(tagSize)
        val got = readFully(stream, body, 0, tagSize)
        if (got <= 0) return null
        if (got < tagSize) body = body.copyOf(got)

        // Handle header-level unsynchronization for v2.2/v2.3
        if ((flags and 0x80) != 0 && major != 4) {
            body = removeUnsync(body)
        }

        var pos = 0
        // Skip extended header (v2.3 / v2.4)
        if ((flags and 0x40) != 0 && major >= 3 && pos + 4 <= body.size) {
            val extSize = if (major == 4) readSyncSafeInt(body, pos) else readBeInt(body, pos) + 4
            if (extSize > 0 && pos + extSize <= body.size) {
                pos += extSize
            }
        }

        var title: String? = null
        var artist: String? = null
        var album: String? = null
        var albumArtist: String? = null
        var genre: String? = null
        var year: Int? = null
        var trackNum: Int? = null
        var discNum: Int? = null
        var composer: String? = null
        var coverBytes: ByteArray? = null

        val idLen = if (major == 2) 3 else 4
        val hdrLen = if (major == 2) 6 else 10

        while (pos + hdrLen <= body.size) {
            if (body[pos] == 0.toByte()) break
            val id = String(body, pos, idLen, Charsets.US_ASCII)
            if (!id.all { it in 'A'..'Z' || it in '0'..'9' }) break

            val frameSize = when (major) {
                2 -> readBe24(body, pos + 3)
                3 -> readBeInt(body, pos + 4)
                else -> readSyncSafeInt(body, pos + 4)
            }
            if (frameSize <= 0 || pos + hdrLen + frameSize > body.size) break

            val frameStart = pos + hdrLen
            val frameData = if (major == 4) {
                val fFlags = body[pos + 9].toInt() and 0xFF
                val raw = body.copyOfRange(frameStart, frameStart + frameSize)
                if ((fFlags and 0x02) != 0) removeUnsync(raw) else raw
            } else {
                body.copyOfRange(frameStart, frameStart + frameSize)
            }

            when (id) {
                "TIT2", "TT2" -> if (title == null) title = decodeText(frameData)?.takeIf { it.isNotBlank() }
                "TPE1", "TP1" -> if (artist == null) artist = decodeText(frameData)?.takeIf { it.isNotBlank() }
                "TALB", "TAL" -> if (album == null) album = decodeText(frameData)?.takeIf { it.isNotBlank() }
                "TPE2", "TP2" -> if (albumArtist == null) albumArtist = decodeText(frameData)?.takeIf { it.isNotBlank() }
                "TCON", "TCO" -> if (genre == null) genre = cleanGenre(decodeText(frameData))
                "TDRC", "TYER", "TYE" -> if (year == null) year = decodeText(frameData)?.trim()?.take(4)?.toIntOrNull()
                "TRCK", "TRK" -> if (trackNum == null) trackNum = decodeText(frameData)?.substringBefore('/')?.trim()?.toIntOrNull()
                "TPOS", "TPA" -> if (discNum == null) discNum = decodeText(frameData)?.substringBefore('/')?.trim()?.toIntOrNull()
                "TCOM", "TCM" -> if (composer == null) composer = decodeText(frameData)?.takeIf { it.isNotBlank() }
                "APIC", "PIC" -> {
                    if (coverBytes == null) {
                        val pic = if (major == 2) decodePic22(frameData) else decodeApic(frameData)
                        if (pic != null && pic.size in 1..MAX_COVER_BYTES) {
                            coverBytes = pic
                        }
                    }
                }
            }

            pos += hdrLen + frameSize
        }

        return TagData(
            title = title,
            artist = artist,
            album = album,
            albumArtist = albumArtist,
            genre = genre,
            year = year,
            trackNum = trackNum,
            discNum = discNum,
            composer = composer,
            coverBytes = coverBytes
        )
    }

    private fun removeUnsync(data: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(data.size)
        var i = 0
        while (i < data.size) {
            out.write(data[i].toInt())
            if (data[i] == 0xFF.toByte() && i + 1 < data.size && data[i + 1] == 0x00.toByte()) {
                i += 2
            } else {
                i++
            }
        }
        return out.toByteArray()
    }

    private fun decodeText(data: ByteArray): String? {
        if (data.size < 2) return null
        val enc = data[0].toInt() and 0xFF
        val textBytes = data.copyOfRange(1, data.size)
        val decoded = when (enc) {
            0 -> String(textBytes, Charset.forName("ISO-8859-1"))
            1 -> decodeUtf16WithBom(textBytes)
            2 -> String(textBytes, Charsets.UTF_16BE)
            3 -> String(textBytes, Charsets.UTF_8)
            else -> String(textBytes, Charsets.UTF_8)
        }
        return decoded.substringBefore('\u0000').trim()
    }

    private fun decodeUtf16WithBom(bytes: ByteArray): String {
        if (bytes.size >= 2) {
            val b0 = bytes[0].toInt() and 0xFF
            val b1 = bytes[1].toInt() and 0xFF
            if (b0 == 0xFF && b1 == 0xFE) return String(bytes, 2, bytes.size - 2, Charsets.UTF_16LE)
            if (b0 == 0xFE && b1 == 0xFF) return String(bytes, 2, bytes.size - 2, Charsets.UTF_16BE)
        }
        return String(bytes, Charsets.UTF_16)
    }

    private fun decodeApic(data: ByteArray): ByteArray? {
        if (data.size < 4) return null
        val enc = data[0].toInt() and 0xFF
        var pos = 1
        // Skip MIME null-terminated ASCII string
        while (pos < data.size && data[pos] != 0.toByte()) pos++
        pos += 2 // skip null byte + picture type byte
        if (pos >= data.size) return null
        // Skip description null-terminated string (2-byte null for UTF-16)
        pos = if (enc == 1 || enc == 2) {
            findDoubleNull(data, pos)
        } else {
            findSingleNull(data, pos)
        }
        if (pos < 0 || pos >= data.size) return null
        return data.copyOfRange(pos, data.size)
    }

    private fun decodePic22(data: ByteArray): ByteArray? {
        if (data.size < 6) return null
        val enc = data[0].toInt() and 0xFF
        var pos = 5 // encoding (1) + format (3) + picture type (1)
        pos = if (enc == 1 || enc == 2) {
            findDoubleNull(data, pos)
        } else {
            findSingleNull(data, pos)
        }
        if (pos < 0 || pos >= data.size) return null
        return data.copyOfRange(pos, data.size)
    }

    private fun findSingleNull(data: ByteArray, start: Int): Int {
        var i = start
        while (i < data.size) {
            if (data[i] == 0.toByte()) return i + 1
            i++
        }
        return -1
    }

    private fun findDoubleNull(data: ByteArray, start: Int): Int {
        var i = start
        while (i + 1 < data.size) {
            if (data[i] == 0.toByte() && data[i + 1] == 0.toByte()) return i + 2
            i += 2
        }
        return -1
    }

    fun id3v1GenreName(index: Int): String? = when (index) {
        0 -> "Blues"
        1 -> "Classic Rock"
        2 -> "Country"
        3 -> "Dance"
        4 -> "Disco"
        5 -> "Funk"
        6 -> "Grunge"
        7 -> "Hip-Hop"
        8 -> "Jazz"
        9 -> "Metal"
        10 -> "New Age"
        12 -> "Other"
        13 -> "Pop"
        14 -> "R&B"
        15 -> "Rap"
        16 -> "Reggae"
        17 -> "Rock"
        18 -> "Techno"
        24 -> "Soundtrack"
        28 -> "Vocal"
        32 -> "Classical"
        33 -> "Instrumental"
        52 -> "Electronic"
        57 -> "Comedy"
        101 -> "Speech"
        183 -> "Audiobook"
        186 -> "Podcast"
        else -> null
    }

    private fun cleanGenre(raw: String?): String? {
        val t = raw?.trim().orEmpty()
        if (t.isEmpty()) return null
        val onlyNum = Regex("^\\(?(\\d+)\\)?$").matchEntire(t)
        if (onlyNum != null) {
            return onlyNum.groupValues[1].toIntOrNull()?.let { id3v1GenreName(it) }
        }
        // Strip leading "(17)" numeric genre prefix if followed by text, e.g. "(17)Rock"
        val stripped = t.replace(Regex("^\\(\\d+\\)"), "").trim()
        return stripped.takeIf { it.isNotEmpty() } ?: t
    }
}
