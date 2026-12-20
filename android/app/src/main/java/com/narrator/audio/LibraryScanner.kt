package com.narrator.audio

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import java.io.ByteArrayOutputStream

object LibraryScanner {
    private val AUDIO_EXTS = setOf("mp3", "m4a", "m4b", "aac", "flac", "ogg", "wav")
    private val COVER_NAMES = setOf("cover.jpg", "cover.jpeg", "cover.png", "folder.jpg", "folder.jpeg", "folder.png", "front.jpg", "front.png")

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
                val children = dir.listFiles().sortedBy { it.name?.lowercase() ?: "" }
                for (child in children) {
                    val name = child.name ?: continue
                    if (child.isDirectory) {
                        val nextPath = if (relPath.isEmpty()) name else "$relPath/$name"
                        visit(child, nextPath)
                    } else if (child.isFile) {
                        val lower = name.lowercase()
                        val ext = lower.substringAfterLast('.', "")
                        if (ext in AUDIO_EXTS) {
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
            mmr.setDataSource(context, doc.uri)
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
            ChaptersParser.readChapters(context, doc.uri, durSecs)
        } else emptyList()

        return ScannedFile(
            uri = doc.uri,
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
