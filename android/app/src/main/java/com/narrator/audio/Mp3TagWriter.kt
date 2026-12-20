package com.narrator.audio

import android.content.Context
import android.net.Uri
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

/**
 * Pure-Kotlin best-effort ID3v2.3 tag writer for MP3 files over SAF.
 * Rewrites the ID3v2 header onto a temp copy in cacheDir before writing back,
 * so failures never truncate or corrupt the user's audio file.
 */
object Mp3TagWriter {
    data class Patch(
        val title: String? = null,
        val artist: String? = null,
        val album: String? = null,
        val albumArtist: String? = null,
        val genre: String? = null,
        val year: Int? = null,
        val trackNum: Int? = null,
        val discNum: Int? = null,
        val composer: String? = null,
        val comment: String? = null,
        val coverAction: CoverAction = CoverAction.Unchanged
    )

    fun write(context: Context, uri: Uri, patch: Patch): Result<Unit> = runCatching {
        val resolver = context.contentResolver
        val tmpIn = File.createTempFile("narrator_in_", ".mp3", context.cacheDir)
        val tmpOut = File.createTempFile("narrator_out_", ".mp3", context.cacheDir)
        try {
            resolver.openInputStream(uri)?.use { input ->
                FileOutputStream(tmpIn).use { out -> input.copyTo(out) }
            } ?: error("Cannot open file for reading")

            val fileBytes = tmpIn.readBytes()
            val (existingTagSize, existingFrames) = parseExistingId3v2(fileBytes)
            val audioOffset = existingTagSize.coerceIn(0, fileBytes.size)

            val frames = LinkedHashMap<String, ByteArray>()
            existingFrames.forEach { (id, data) -> frames[id] = data }

            patch.title?.takeIf { it.isNotBlank() }?.let { frames["TIT2"] = encodeTextFrame(it) }
            patch.artist?.let { if (it.isNotBlank()) frames["TPE1"] = encodeTextFrame(it) }
            patch.album?.takeIf { it.isNotBlank() }?.let { frames["TALB"] = encodeTextFrame(it) }
            patch.albumArtist?.let { if (it.isNotBlank()) frames["TPE2"] = encodeTextFrame(it) }
            patch.genre?.let { if (it.isNotBlank()) frames["TCON"] = encodeTextFrame(it) }
            patch.year?.let { frames["TYER"] = encodeTextFrame(it.toString()) }
            patch.trackNum?.let { frames["TRCK"] = encodeTextFrame(it.toString()) }
            patch.discNum?.let { frames["TPOS"] = encodeTextFrame(it.toString()) }
            patch.composer?.let { if (it.isNotBlank()) frames["TCOM"] = encodeTextFrame(it) }
            patch.comment?.let { if (it.isNotBlank()) frames["COMM"] = encodeCommentFrame(it) }

            when (val ca = patch.coverAction) {
                CoverAction.Unchanged -> {}
                CoverAction.Remove -> frames.remove("APIC")
                is CoverAction.Replace -> frames["APIC"] = encodeApicFrame(ca.bytes)
            }

            val newTag = buildId3v23Tag(frames)
            FileOutputStream(tmpOut).use { out ->
                out.write(newTag)
                out.write(fileBytes, audioOffset, fileBytes.size - audioOffset)
            }

            if (tmpOut.length() <= newTag.size.toLong() && fileBytes.size > audioOffset) {
                error("Refusing to write truncated audio output")
            }

            resolver.openOutputStream(uri, "wt")?.use { out ->
                FileInputStream(tmpOut).use { input -> input.copyTo(out) }
            } ?: error("File is read-only")
        } finally {
            tmpIn.delete()
            tmpOut.delete()
        }
    }

    private fun readSyncSafeInt(b: ByteArray, offset: Int): Int {
        return ((b[offset].toInt() and 0x7F) shl 21) or
            ((b[offset + 1].toInt() and 0x7F) shl 14) or
            ((b[offset + 2].toInt() and 0x7F) shl 7) or
            (b[offset + 3].toInt() and 0x7F)
    }

    private fun writeSyncSafeInt(value: Int): ByteArray {
        return byteArrayOf(
            ((value ushr 21) and 0x7F).toByte(),
            ((value ushr 14) and 0x7F).toByte(),
            ((value ushr 7) and 0x7F).toByte(),
            (value and 0x7F).toByte()
        )
    }

    private fun writeBeInt(value: Int): ByteArray {
        return byteArrayOf(
            ((value ushr 24) and 0xFF).toByte(),
            ((value ushr 16) and 0xFF).toByte(),
            ((value ushr 8) and 0xFF).toByte(),
            (value and 0xFF).toByte()
        )
    }

    private fun parseExistingId3v2(b: ByteArray): Pair<Int, List<Pair<String, ByteArray>>> {
        if (b.size < 10 || b[0] != 'I'.code.toByte() || b[1] != 'D'.code.toByte() || b[2] != '3'.code.toByte()) {
            return 0 to emptyList()
        }
        val versionMajor = b[3].toInt() and 0xFF
        val flags = b[5].toInt() and 0xFF
        val bodySize = readSyncSafeInt(b, 6)
        val totalSize = (10 + bodySize).coerceAtMost(b.size)
        if (versionMajor != 3 && versionMajor != 4) {
            return totalSize to emptyList()
        }
        var pos = 10
        if ((flags and 0x40) != 0 && pos + 4 <= totalSize) {
            val extSize = if (versionMajor == 4) readSyncSafeInt(b, pos) else {
                ((b[pos].toInt() and 0xFF) shl 24) or
                    ((b[pos + 1].toInt() and 0xFF) shl 16) or
                    ((b[pos + 2].toInt() and 0xFF) shl 8) or
                    (b[pos + 3].toInt() and 0xFF)
            }
            pos += extSize
        }
        val frames = mutableListOf<Pair<String, ByteArray>>()
        while (pos + 10 <= totalSize) {
            if (b[pos] == 0.toByte()) break
            val id = String(b, pos, 4, Charsets.US_ASCII)
            if (!id.all { it in 'A'..'Z' || it in '0'..'9' }) break
            val fSize = if (versionMajor == 4) {
                readSyncSafeInt(b, pos + 4)
            } else {
                ((b[pos + 4].toInt() and 0xFF) shl 24) or
                    ((b[pos + 5].toInt() and 0xFF) shl 16) or
                    ((b[pos + 6].toInt() and 0xFF) shl 8) or
                    (b[pos + 7].toInt() and 0xFF)
            }
            if (fSize <= 0 || pos + 10 + fSize > totalSize) break
            // Skip v2.4-only frames we don't re-encode if versionMajor == 4, preserve v2.3 frames cleanly
            if (versionMajor == 3) {
                frames.add(id to b.copyOfRange(pos + 10, pos + 10 + fSize))
            }
            pos += 10 + fSize
        }
        return totalSize to frames
    }

    private fun encodeTextFrame(text: String): ByteArray {
        // UTF-16 with BOM for ID3v2.3 compatibility
        val out = ByteArrayOutputStream()
        out.write(1)
        out.write(0xFF)
        out.write(0xFE)
        out.write(text.toByteArray(Charsets.UTF_16LE))
        return out.toByteArray()
    }

    private fun encodeCommentFrame(text: String): ByteArray {
        val out = ByteArrayOutputStream()
        out.write(1) // UTF-16
        out.write("eng".toByteArray(Charsets.US_ASCII))
        out.write(0xFF); out.write(0xFE); out.write(0); out.write(0) // empty description
        out.write(0xFF); out.write(0xFE)
        out.write(text.toByteArray(Charsets.UTF_16LE))
        return out.toByteArray()
    }

    private fun encodeApicFrame(imgBytes: ByteArray): ByteArray {
        val isPng = imgBytes.size >= 4 &&
            imgBytes[0] == 0x89.toByte() &&
            imgBytes[1] == 0x50.toByte() &&
            imgBytes[2] == 0x4E.toByte() &&
            imgBytes[3] == 0x47.toByte()
        val mime = if (isPng) "image/png" else "image/jpeg"
        val out = ByteArrayOutputStream()
        out.write(0) // ISO-8859-1 for mime/description
        out.write(mime.toByteArray(Charsets.US_ASCII))
        out.write(0)
        out.write(3) // Picture type: front cover
        out.write(0) // empty description
        out.write(imgBytes)
        return out.toByteArray()
    }

    private fun buildId3v23Tag(frames: Map<String, ByteArray>): ByteArray {
        val body = ByteArrayOutputStream()
        for ((id, data) in frames) {
            if (id.length != 4) continue
            body.write(id.toByteArray(Charsets.US_ASCII))
            body.write(writeBeInt(data.size))
            body.write(0); body.write(0) // flags
            body.write(data)
        }
        val bodyBytes = body.toByteArray()
        val out = ByteArrayOutputStream(10 + bodyBytes.size)
        out.write("ID3".toByteArray(Charsets.US_ASCII))
        out.write(3) // v2.3
        out.write(0) // revision
        out.write(0) // flags
        out.write(writeSyncSafeInt(bodyBytes.size))
        out.write(bodyBytes)
        return out.toByteArray()
    }
}
