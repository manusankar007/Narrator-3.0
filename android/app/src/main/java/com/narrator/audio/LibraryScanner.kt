package com.narrator.audio

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.OpenableColumns
import androidx.documentfile.provider.DocumentFile
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream

object LibraryScanner {
    const val IMPORTED_ROOT = "__imported__"
    private val AUDIO_EXTS = setOf("mp3", "m4a", "m4b", "aac", "flac", "ogg", "wav")
    private val COVER_NAMES = setOf("cover.jpg", "cover.jpeg", "cover.png", "folder.jpg", "folder.jpeg", "folder.png", "front.jpg", "front.png")

    private fun isAudioFile(name: String, mimeType: String?): Boolean {
        val ext = name.lowercase().substringAfterLast('.', "")
        if (ext in AUDIO_EXTS) return true
        val mime = mimeType?.lowercase() ?: return false
        return mime.startsWith("audio/") || mime == "application/ogg"
    }

    private fun queryDisplayInfo(context: Context, uri: Uri): Pair<String, String?> {
        var displayName: String? = null
        var mimeType: String? = runCatching { context.contentResolver.getType(uri) }.getOrNull()
        runCatching {
            context.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME, "mime_type"),
                null,
                null,
                null
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIdx >= 0 && !cursor.isNull(nameIdx)) {
                        displayName = cursor.getString(nameIdx)
                    }
                    val mimeIdx = cursor.getColumnIndex("mime_type")
                    if (mimeIdx >= 0 && !cursor.isNull(mimeIdx)) {
                        mimeType = cursor.getString(mimeIdx)
                    }
                }
            }
        }
        val fallbackName = uri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':') ?: "Audio"
        return (displayName?.takeIf { it.isNotBlank() } ?: fallbackName) to mimeType
    }

    fun copyUriToInternal(context: Context, uri: Uri, displayName: String): Uri? = runCatching {
        val dir = File(context.filesDir, "imports").apply { mkdirs() }
        val ext = displayName.substringAfterLast('.', "").lowercase().takeIf { it in AUDIO_EXTS } ?: "mp3"
        val file = File(dir, "${fnv1aHex(uri.toString())}.$ext")
        context.contentResolver.openInputStream(uri)?.use { input ->
            FileOutputStream(file).use { out -> input.copyTo(out) }
        } ?: return null
        if (file.length() <= 0L) {
            file.delete()
            return null
        }
        Uri.fromFile(file)
    }.getOrNull()

    fun scanSingleFiles(context: Context, uris: List<Pair<Uri, String>>): List<AudioBookEntry> {
        val entries = mutableListOf<AudioBookEntry>()
        for ((uri, origName) in uris) {
            val sf = inspectUri(context, uri, origName, "Cloud & Imported")
            if (sf.chapters.size > 1) {
                entries.add(buildChapteredBook(context, IMPORTED_ROOT, sf, null))
            } else {
                val id = fnv1aHex(uri.toString())
                val cover = resolveCover(context, id, sf.embeddedArt, null)
                val track = AudioTrack(
                    uriString = sf.uri.toString(),
                    title = sf.title,
                    artist = sf.artist,
                    genre = sf.genre,
                    durSecs = sf.durSecs,
                    startSecs = 0f,
                    folderPath = "Cloud & Imported",
                    fileName = sf.fileName,
                    trackNum = sf.trackNum,
                    discNum = sf.discNum,
                    composer = sf.composer
                )
                entries.add(
                    AudioBookEntry(
                        id = id,
                        title = sf.album.ifBlank { sf.title },
                        author = sf.artist,
                        albumArtist = sf.albumArtist.ifBlank { sf.artist },
                        genre = sf.genre,
                        year = sf.year,
                        rootUriString = IMPORTED_ROOT,
                        folderPath = "Cloud & Imported",
                        tracks = listOf(track),
                        coverPath = cover?.coverPath,
                        backdropPath = cover?.backdropPath,
                        dominantRgb = cover?.dominantRgb
                    )
                )
            }
        }
        return entries
    }

    private data class ScannedFile(
        val uri: Uri,
        val fileName: String,
        val title: String,
        val artist: String,
        val albumArtist: String,
        val album: String,
        val genre: String,
        val year: Int?,
        val trackNum: Int?,
        val discNum: Int?,
        val composer: String,
        val durSecs: Float,
        val folderPath: String,
        val embeddedArt: ByteArray?,
        val chapters: List<ParsedChapter>
    )

    private fun fnv1aHex(s: String): String {
        var h = -0x340d631b7bdddcdbL // 0xcbf29ce484222325u
        for (b in s.toByteArray(Charsets.UTF_8)) {
            h = (h xor (b.toLong() and 0xFFL)) * 0x100000001b3L
        }
        return "%016x".format(h)
    }

    fun scanRoots(context: Context, roots: List<RootFolder>): List<AudioBookEntry> {
        val entries = mutableListOf<AudioBookEntry>()
        for (root in roots) {
            val rootUri = Uri.parse(root.uriString)
            val doc = DocumentFile.fromTreeUri(context, rootUri) ?: continue
            val filesByFolder = linkedMapOf<String, MutableList<DocumentFile>>()
            val coverByFolder = linkedMapOf<String, Uri>()

            fun visit(dir: DocumentFile, relPath: String) {
                val children = runCatching { dir.listFiles() }.getOrDefault(emptyArray())
                    .sortedBy { it.name?.lowercase() ?: "" }
                for (child in children) {
                    val name = child.name ?: continue
                    val isDir = runCatching { child.isDirectory }.getOrDefault(false)
                    if (isDir) {
                        val nextPath = if (relPath.isEmpty()) name else "$relPath/$name"
                        visit(child, nextPath)
                    } else if (runCatching { child.isFile }.getOrDefault(false)) {
                        val lower = name.lowercase()
                        val mime = runCatching { child.type }.getOrNull()
                        if (isAudioFile(name, mime)) {
                            filesByFolder.getOrPut(relPath) { mutableListOf() }.add(child)
                        } else if (lower in COVER_NAMES && relPath !in coverByFolder) {
                            coverByFolder[relPath] = child.uri
                        }
                    }
                }
            }
            visit(doc, root.name)

            for ((folderPath, docs) in filesByFolder) {
                val scanned = docs.map { d -> inspectFile(context, d, folderPath) }
                // Single chaptered file becomes its own book; multiple files in a folder group together.
                val nonChaptered = mutableListOf<ScannedFile>()
                for (sf in scanned) {
                    if (sf.chapters.size > 1) {
                        entries.add(buildChapteredBook(context, root.uriString, sf, coverByFolder[folderPath]))
                    } else {
                        nonChaptered.add(sf)
                    }
                }
                if (nonChaptered.isNotEmpty()) {
                    entries.add(buildFolderBook(context, root.uriString, folderPath, nonChaptered, coverByFolder[folderPath]))
                }
            }
        }
        return entries.sortedBy { it.title.lowercase() }
    }

    private fun inspectFile(context: Context, doc: DocumentFile, folderPath: String): ScannedFile {
        val fileName = doc.name ?: "Audio"
        return inspectUri(context, doc.uri, fileName, folderPath)
    }

    private fun inspectUri(context: Context, uri: Uri, rawFileName: String, folderPath: String): ScannedFile {
        val fileName = rawFileName.ifBlank { queryDisplayInfo(context, uri).first }
        val stem = fileName.substringBeforeLast('.')
        var title = stem
        var artist = ""
        var albumArtist = ""
        var album = ""
        var genre = ""
        var year: Int? = null
        var trackNum: Int? = null
        var discNum: Int? = null
        var composer = ""
        var durSecs = 0f
        var art: ByteArray? = null

        val mmr = MediaMetadataRetriever()
        try {
            mmr.setDataSource(context, uri)
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)?.trim()?.takeIf { it.isNotEmpty() }?.let { title = it }
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)?.trim()?.let { artist = it }
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUMARTIST)?.trim()?.let { albumArtist = it }
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)?.trim()?.let { album = it }
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_GENRE)?.trim()?.let { genre = it }
            val dateStr = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_YEAR)
                ?: mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DATE)
            year = dateStr?.trim()?.take(4)?.toIntOrNull()
            trackNum = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CD_TRACK_NUMBER)
                ?.substringBefore('/')?.trim()?.toIntOrNull()
            discNum = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DISC_NUMBER)
                ?.substringBefore('/')?.trim()?.toIntOrNull()
            composer = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_COMPOSER)?.trim() ?: ""
            durSecs = (mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L) / 1000f
            art = mmr.embeddedPicture
        } catch (_: Throwable) {
        } finally {
            runCatching { mmr.release() }
        }

        val ext = fileName.substringAfterLast('.', "").lowercase()
        val chapters = if (ext == "m4b" || ext == "m4a" || ext == "mp4") {
            ChaptersParser.readChapters(context, uri, durSecs)
        } else emptyList()

        return ScannedFile(
            uri = uri,
            fileName = fileName,
            title = title,
            artist = artist,
            albumArtist = albumArtist,
            album = album,
            genre = genre,
            year = year,
            trackNum = trackNum,
            discNum = discNum,
            composer = composer,
            durSecs = durSecs,
            folderPath = folderPath,
            embeddedArt = art,
            chapters = chapters
        )
    }

    private fun buildChapteredBook(
        context: Context,
        rootUriString: String,
        sf: ScannedFile,
        folderCoverUri: Uri?
    ): AudioBookEntry {
        val id = fnv1aHex(sf.uri.toString())
        val cover = resolveCover(context, id, sf.embeddedArt, folderCoverUri)
        val total = sf.durSecs
        val tracks = sf.chapters.mapIndexed { idx, ch ->
            val nextStart = sf.chapters.getOrNull(idx + 1)?.startSecs ?: total
            val dur = (nextStart - ch.startSecs).coerceAtLeast(0f)
            AudioTrack(
                uriString = sf.uri.toString(),
                title = ch.title,
                artist = sf.artist,
                genre = sf.genre,
                durSecs = dur,
                startSecs = ch.startSecs,
                folderPath = sf.folderPath,
                fileName = sf.fileName,
                trackNum = idx + 1,
                discNum = sf.discNum,
                composer = sf.composer
            )
        }
        val bookTitle = sf.album.ifBlank { sf.fileName.substringBeforeLast('.') }
        return AudioBookEntry(
            id = id,
            title = bookTitle,
            author = sf.artist,
            albumArtist = sf.albumArtist.ifBlank { sf.artist },
            genre = sf.genre,
            year = sf.year,
            rootUriString = rootUriString,
            folderPath = sf.folderPath,
            tracks = tracks,
            coverPath = cover?.coverPath,
            backdropPath = cover?.backdropPath,
            dominantRgb = cover?.dominantRgb
        )
    }

    private fun buildFolderBook(
        context: Context,
        rootUriString: String,
        folderPath: String,
        files: List<ScannedFile>,
        folderCoverUri: Uri?
    ): AudioBookEntry {
        val sorted = files.sortedWith(compareBy<ScannedFile> { it.trackNum ?: Int.MAX_VALUE }.thenBy { it.fileName.lowercase() })
        val idKey = "$rootUriString|$folderPath"
        val id = fnv1aHex(idKey)
        val firstArt = sorted.firstNotNullOfOrNull { it.embeddedArt }
        val cover = resolveCover(context, id, firstArt, folderCoverUri)
        val first = sorted.first()
        val folderTitle = folderPath.substringAfterLast('/').ifBlank { first.fileName.substringBeforeLast('.') }
        val bookTitle = first.album.ifBlank { folderTitle }
        val author = sorted.firstOrNull { it.artist.isNotBlank() }?.artist ?: ""
        val albumArtist = sorted.firstOrNull { it.albumArtist.isNotBlank() }?.albumArtist ?: author
        val genre = sorted.firstOrNull { it.genre.isNotBlank() }?.genre ?: ""
        val year = sorted.firstNotNullOfOrNull { it.year }

        val tracks = sorted.map { sf ->
            AudioTrack(
                uriString = sf.uri.toString(),
                title = sf.title,
                artist = sf.artist,
                genre = sf.genre,
                durSecs = sf.durSecs,
                startSecs = 0f,
                folderPath = sf.folderPath,
                fileName = sf.fileName,
                trackNum = sf.trackNum,
                discNum = sf.discNum,
                composer = sf.composer
            )
        }
        return AudioBookEntry(
            id = id,
            title = bookTitle,
            author = author,
            albumArtist = albumArtist,
            genre = genre,
            year = year,
            rootUriString = rootUriString,
            folderPath = folderPath,
            tracks = tracks,
            coverPath = cover?.coverPath,
            backdropPath = cover?.backdropPath,
            dominantRgb = cover?.dominantRgb
        )
    }

    private fun resolveCover(
        context: Context,
        bookId: String,
        embedded: ByteArray?,
        folderCoverUri: Uri?
    ): CoverUtils.ProcessedCover? {
        val bytes = embedded ?: folderCoverUri?.let { readUriBytes(context, it) } ?: return null
        return CoverUtils.saveProcessedCover(context, bookId, bytes)
    }

    private fun readUriBytes(context: Context, uri: Uri): ByteArray? = runCatching {
        context.contentResolver.openInputStream(uri)?.use { input ->
            val out = ByteArrayOutputStream()
            val buf = ByteArray(16 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n <= 0) break
                out.write(buf, 0, n)
                if (out.size() > 8 * 1024 * 1024) break
            }
            out.toByteArray()
        }
    }.getOrNull()
}
