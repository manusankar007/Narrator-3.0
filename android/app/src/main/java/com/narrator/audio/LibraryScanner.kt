package com.narrator.audio

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Point
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream

object LibraryScanner {
    const val IMPORTED_ROOT = "__imported__"
    private val AUDIO_EXTS = setOf("mp3", "m4a", "m4b", "aac", "flac", "ogg", "wav", "opus", "wma")
    private val COVER_NAMES = setOf(
        "cover.jpg", "cover.jpeg", "cover.png",
        "folder.jpg", "folder.jpeg", "folder.png",
        "front.jpg", "front.png"
    )
    private val SKIP_DIRS = setOf("android", ".thumbnails", ".trash", ".trashes", "lost.dir")

    private val CHILD_PROJECTION = arrayOf(
        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
        DocumentsContract.Document.COLUMN_DISPLAY_NAME,
        DocumentsContract.Document.COLUMN_MIME_TYPE
    )

    data class FastFile(
        val uri: Uri,
        val fileName: String,
        val mimeType: String?,
        val folderPath: String
    )

    data class DiscoveredFolder(
        val rootUriString: String,
        val folderPath: String,
        val files: List<FastFile>,
        val folderCoverUri: Uri?
    )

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

    fun fnv1aHex(s: String): String {
        var h = -0x340d631b7bdddcdbL // 0xcbf29ce484222325u
        for (b in s.toByteArray(Charsets.UTF_8)) {
            h = (h xor (b.toLong() and 0xFFL)) * 0x100000001b3L
        }
        return "%016x".format(h)
    }

    private fun isAudioFile(name: String, mimeType: String?): Boolean {
        val ext = name.lowercase().substringAfterLast('.', "")
        if (ext in AUDIO_EXTS) return true
        val mime = mimeType?.lowercase() ?: return false
        return mime.startsWith("audio/") || mime == "application/ogg"
    }

    /**
     * Phase 1 (fast): walks all root folders using raw DocumentsContract cursor queries
     * (1 IPC call per folder instead of 5+ per file with DocumentFile), returning grouped
     * folders and placeholder AudioBookEntry items so the UI populates almost instantaneously.
     */
    fun discoverFolders(context: Context, roots: List<RootFolder>): List<DiscoveredFolder> {
        val resolver = context.contentResolver
        val result = mutableListOf<DiscoveredFolder>()

        for (root in roots) {
            val treeUri = Uri.parse(root.uriString)
            val rootDocId = runCatching {
                DocumentsContract.getTreeDocumentId(treeUri)
            }.getOrNull() ?: continue

            val filesByFolder = linkedMapOf<String, MutableList<FastFile>>()
            val coverByFolder = linkedMapOf<String, Uri>()
            val visited = HashSet<String>()
            val stack = ArrayDeque<Pair<String, String>>()
            stack.addLast(rootDocId to root.name)

            while (stack.isNotEmpty()) {
                val (docId, relPath) = stack.removeFirst()
                if (!visited.add(docId)) continue

                val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
                runCatching {
                    resolver.query(childrenUri, CHILD_PROJECTION, null, null, null)?.use { cursor ->
                        val idCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                        val nameCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                        val mimeCol = cursor.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)

                        while (cursor.moveToNext()) {
                            if (idCol < 0) continue
                            val childId = cursor.getString(idCol) ?: continue
                            val name = if (nameCol >= 0 && !cursor.isNull(nameCol)) cursor.getString(nameCol) ?: "" else ""
                            val mime = if (mimeCol >= 0 && !cursor.isNull(mimeCol)) cursor.getString(mimeCol) else null
                            if (name.isEmpty()) continue

                            if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                                if (name.lowercase() in SKIP_DIRS) continue
                                val nextPath = if (relPath.isEmpty()) name else "$relPath/$name"
                                stack.addLast(childId to nextPath)
                            } else {
                                val lower = name.lowercase()
                                val childUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId)
                                if (isAudioFile(name, mime)) {
                                    filesByFolder.getOrPut(relPath) { mutableListOf() }.add(
                                        FastFile(childUri, name, mime, relPath)
                                    )
                                } else if (lower in COVER_NAMES && relPath !in coverByFolder) {
                                    coverByFolder[relPath] = childUri
                                }
                            }
                        }
                    }
                }
            }

            for ((folderPath, files) in filesByFolder) {
                val sorted = files.sortedBy { it.fileName.lowercase() }
                result.add(DiscoveredFolder(root.uriString, folderPath, sorted, coverByFolder[folderPath]))
            }
        }
        return result.sortedBy { it.folderPath.lowercase() }
    }

    /**
     * Builds instant placeholder entries from a discovered folder, preserving any previously
     * enriched books (including chaptered `.m4b` entries whose IDs are URI-based).
     */
    fun placeholderEntries(df: DiscoveredFolder, cached: List<AudioBookEntry>): List<AudioBookEntry> {
        val enrichedCached = cached.filter { it.enriched || it.hasMetadata() }
        if (enrichedCached.isNotEmpty()) {
            return enrichedCached
        }
        val existingCover = cached.firstOrNull { it.coverPath != null }
        val id = fnv1aHex("${df.rootUriString}|${df.folderPath}")
        val first = df.files.first()
        val folderTitle = df.folderPath.substringAfterLast('/')
            .ifBlank { first.fileName.substringBeforeLast('.') }
        val tracks = df.files.map { f ->
            AudioTrack(
                uriString = f.uri.toString(),
                title = f.fileName.substringBeforeLast('.'),
                folderPath = df.folderPath,
                fileName = f.fileName
            )
        }
        return listOf(
            AudioBookEntry(
                id = id,
                title = folderTitle,
                author = "",
                albumArtist = "",
                genre = "",
                year = null,
                rootUriString = df.rootUriString,
                folderPath = df.folderPath,
                tracks = tracks,
                coverPath = existingCover?.coverPath,
                backdropPath = existingCover?.backdropPath,
                dominantRgb = existingCover?.dominantRgb,
                enriched = false
            )
        )
    }

    private const val GOOGLE_DRIVE_AUTHORITY = "com.google.android.apps.docs.storage"

    private fun isCloudUri(uri: Uri): Boolean {
        val auth = uri.authority?.lowercase() ?: return false
        return auth == GOOGLE_DRIVE_AUTHORITY ||
            auth.contains("onedrive") ||
            auth.contains("dropbox") ||
            auth.contains("box.android") ||
            auth.contains("nextcloud") ||
            auth.contains("owncloud") ||
            auth.contains("drive") ||
            auth.contains("cloud")
    }

    /**
     * Phase 2 (enrichment): reads full tags, cover art, and M4B/M4A chapters for one folder.
     * For multi-track folders, invokes [onPreview] immediately after reading the first track so
     * the album card displays title, artist, genre, year, and cover art without waiting for
     * every chapter file to be scanned.
     */
    fun enrichFolder(
        context: Context,
        df: DiscoveredFolder,
        onPreview: ((AudioBookEntry) -> Unit)? = null
    ): List<AudioBookEntry> {
        val hasFolderCover = df.folderCoverUri != null
        val firstFile = df.files.firstOrNull() ?: return emptyList()
        val firstScanned = inspectUri(context, firstFile.uri, firstFile.fileName, df.folderPath, hasFolderCover)

        val isCloudFolder = isCloudUri(firstFile.uri)
        if (df.files.size > 1 && firstScanned.chapters.size <= 1) {
            val previewId = fnv1aHex("${df.rootUriString}|${df.folderPath}")
            val previewCover = resolveCover(context, previewId, firstScanned.embeddedArt, df.folderCoverUri, firstFile.uri)
            val folderTitle = df.folderPath.substringAfterLast('/').ifBlank { firstFile.fileName.substringBeforeLast('.') }
            val hasMeta = firstScanned.artist.isNotBlank() || firstScanned.albumArtist.isNotBlank() ||
                firstScanned.genre.isNotBlank() || previewCover != null || firstScanned.durSecs > 0f
            val previewTracks = df.files.mapIndexed { idx, f ->
                if (idx == 0) {
                    AudioTrack(
                        uriString = firstScanned.uri.toString(),
                        title = firstScanned.title,
                        artist = firstScanned.artist,
                        genre = firstScanned.genre,
                        durSecs = firstScanned.durSecs,
                        startSecs = 0f,
                        folderPath = firstScanned.folderPath,
                        fileName = firstScanned.fileName,
                        trackNum = firstScanned.trackNum,
                        discNum = firstScanned.discNum,
                        composer = firstScanned.composer
                    )
                } else {
                    AudioTrack(
                        uriString = f.uri.toString(),
                        title = f.fileName.substringBeforeLast('.'),
                        folderPath = df.folderPath,
                        fileName = f.fileName
                    )
                }
            }
            val previewEntry = AudioBookEntry(
                id = previewId,
                title = firstScanned.album.ifBlank { folderTitle },
                author = firstScanned.artist,
                albumArtist = firstScanned.albumArtist.ifBlank { firstScanned.artist },
                genre = firstScanned.genre,
                year = firstScanned.year,
                rootUriString = df.rootUriString,
                folderPath = df.folderPath,
                tracks = previewTracks,
                coverPath = previewCover?.coverPath,
                backdropPath = previewCover?.backdropPath,
                dominantRgb = previewCover?.dominantRgb,
                enriched = hasMeta
            )
            // Lazy cloud scan: for multi-track folders on cloud storage (e.g. Google Drive),
            // stop after Track 1 so 107 books need ~107 opens instead of ~3,000+. Remaining
            // track titles/durations are filled lazily when the user opens that book.
            if (isCloudFolder) {
                return listOf(previewEntry)
            }
            if (onPreview != null && hasMeta) {
                onPreview(previewEntry)
            }
        }

        val scanned = if (df.files.size == 1) {
            listOf(firstScanned)
        } else {
            val rest = df.files.drop(1).map { f ->
                inspectUri(context, f.uri, f.fileName, df.folderPath, hasFolderCover)
            }
            listOf(firstScanned) + rest
        }

        val entries = mutableListOf<AudioBookEntry>()
        val nonChaptered = mutableListOf<ScannedFile>()
        for (sf in scanned) {
            if (sf.chapters.size > 1) {
                entries.add(buildChapteredBook(context, df.rootUriString, sf, df.folderCoverUri))
            } else {
                nonChaptered.add(sf)
            }
        }
        if (nonChaptered.isNotEmpty()) {
            entries.add(buildFolderBook(context, df.rootUriString, df.folderPath, nonChaptered, df.folderCoverUri))
        }
        return entries
    }

    /**
     * Lazily fills per-track metadata (titles, track numbers, artists, durations) for a
     * multi-track cloud book after the user opens it.
     */
    fun enrichBookTracks(context: Context, entry: AudioBookEntry): AudioBookEntry {
        if (entry.tracks.size <= 1) return entry
        val hasCover = entry.coverPath != null
        val updatedTracks = entry.tracks.map { t ->
            val alreadyRich = t.artist.isNotBlank() || t.durSecs > 0f || t.trackNum != null
            if (alreadyRich) {
                t
            } else {
                val sf = inspectUri(context, Uri.parse(t.uriString), t.fileName, t.folderPath, hasCover)
                t.copy(
                    title = sf.title,
                    artist = sf.artist.ifBlank { t.artist },
                    genre = sf.genre.ifBlank { t.genre },
                    durSecs = if (sf.durSecs > 0f) sf.durSecs else t.durSecs,
                    trackNum = sf.trackNum ?: t.trackNum,
                    discNum = sf.discNum ?: t.discNum,
                    composer = sf.composer.ifBlank { t.composer }
                )
            }
        }.sortedWith(compareBy<AudioTrack> { it.trackNum ?: Int.MAX_VALUE }.thenBy { it.fileName.lowercase() })
        return entry.copy(tracks = updatedTracks)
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

    fun queryDisplayInfo(context: Context, uri: Uri): Pair<String, String?> {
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

    fun scanSingleFiles(context: Context, uris: List<Pair<Uri, String>>): List<AudioBookEntry> {
        val entries = mutableListOf<AudioBookEntry>()
        for ((uri, origName) in uris) {
            val sf = inspectUri(context, uri, origName, "Cloud & Imported", hasFolderCover = false)
            if (sf.chapters.size > 1) {
                entries.add(buildChapteredBook(context, IMPORTED_ROOT, sf, null))
            } else {
                val id = fnv1aHex(uri.toString())
                val cover = resolveCover(context, id, sf.embeddedArt, null, sf.uri)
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
                val hasMeta = sf.artist.isNotBlank() || sf.albumArtist.isNotBlank() ||
                    sf.genre.isNotBlank() || cover != null || sf.durSecs > 0f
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
                        dominantRgb = cover?.dominantRgb,
                        enriched = hasMeta
                    )
                )
            }
        }
        return entries
    }

    private fun inspectUri(
        context: Context,
        uri: Uri,
        rawFileName: String,
        folderPath: String,
        hasFolderCover: Boolean
    ): ScannedFile {
        val fileName = rawFileName.ifBlank { queryDisplayInfo(context, uri).first }
        val stem = fileName.substringBeforeLast('.')
        val ext = fileName.substringAfterLast('.', "").lowercase()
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
        var chapters: List<ParsedChapter> = emptyList()

        // Fast header-only parsers FIRST so cloud providers (Google Drive, OneDrive, Dropbox)
        // don't download/seek the full audio file just to read tags & cover art.
        if (ext == "mp3") {
            val id3 = Id3TagReader.read(context, uri)
            if (id3 != null) {
                if (!id3.title.isNullOrBlank()) title = id3.title
                if (!id3.artist.isNullOrBlank()) artist = id3.artist
                if (!id3.albumArtist.isNullOrBlank()) albumArtist = id3.albumArtist
                if (!id3.album.isNullOrBlank()) album = id3.album
                if (!id3.genre.isNullOrBlank()) genre = id3.genre
                if (id3.year != null) year = id3.year
                if (id3.trackNum != null) trackNum = id3.trackNum
                if (id3.discNum != null) discNum = id3.discNum
                if (!id3.composer.isNullOrBlank()) composer = id3.composer
                if (id3.coverBytes != null) art = id3.coverBytes
            }
        } else if (ext == "m4b" || ext == "m4a" || ext == "mp4") {
            val mp4 = ChaptersParser.readMp4Info(context, uri)
            if (mp4 != null) {
                if (!mp4.title.isNullOrBlank()) title = mp4.title
                if (!mp4.artist.isNullOrBlank()) artist = mp4.artist
                if (!mp4.albumArtist.isNullOrBlank()) albumArtist = mp4.albumArtist
                if (!mp4.album.isNullOrBlank()) album = mp4.album
                if (!mp4.genre.isNullOrBlank()) genre = mp4.genre
                if (mp4.year != null) year = mp4.year
                if (mp4.trackNum != null) trackNum = mp4.trackNum
                if (mp4.discNum != null) discNum = mp4.discNum
                if (!mp4.composer.isNullOrBlank()) composer = mp4.composer
                if (mp4.durSecs > 0f) durSecs = mp4.durSecs
                if (mp4.coverBytes != null) art = mp4.coverBytes
                chapters = mp4.chapters
            }
        }

        // Only invoke MediaMetadataRetriever when duration, essential tags, or cover art are still missing.
        // On remote cloud MP3s (e.g. Google Drive) where ID3v2 already gave us core tags & art, skip MMR
        // so we don't trigger slow random-seek downloads on every chapter just for durSecs; ExoPlayer
        // computes exact duration lazily when playback starts.
        // Keep the ParcelFileDescriptor OPEN until after extractMetadata() & embeddedPicture finish!
        val isCloud = isCloudUri(uri)
        val hasCoreTags = (artist.isNotBlank() || albumArtist.isNotBlank()) && album.isNotBlank()
        val isHeaderFormat = ext == "mp3" || ext == "m4b" || ext == "m4a" || ext == "mp4"
        val needMmr = if (isCloud && isHeaderFormat && hasCoreTags && (art != null || hasFolderCover)) {
            false
        } else {
            durSecs <= 0f ||
                (artist.isBlank() && albumArtist.isBlank()) ||
                album.isBlank() ||
                (art == null && !hasFolderCover)
        }

        if (needMmr) {
            val mmr = MediaMetadataRetriever()
            try {
                val pfd = runCatching { context.contentResolver.openFileDescriptor(uri, "r") }
                    .onFailure { Log.w("NarratorScan", "openFileDescriptor failed for $fileName: ${it.javaClass.simpleName}: ${it.message}") }
                    .getOrNull()
                if (pfd != null) {
                    pfd.use { fd ->
                        val ok = runCatching {
                            if (fd.statSize > 0L) {
                                mmr.setDataSource(fd.fileDescriptor, 0L, fd.statSize)
                            } else {
                                mmr.setDataSource(fd.fileDescriptor)
                            }
                            true
                        }.onFailure {
                            Log.w("NarratorScan", "mmr.setDataSource(fd statSize=${fd.statSize}) failed for $fileName: ${it.javaClass.simpleName}: ${it.message}")
                        }.getOrDefault(false)
                        if (ok) {
                            extractFromMmr(mmr, stem, { title }, { title = it },
                                { artist }, { artist = it },
                                { albumArtist }, { albumArtist = it },
                                { album }, { album = it },
                                { genre }, { genre = it },
                                { year }, { year = it },
                                { trackNum }, { trackNum = it },
                                { discNum }, { discNum = it },
                                { composer }, { composer = it },
                                { durSecs }, { durSecs = it },
                                { art }, { art = it })
                        }
                    }
                } else {
                    val ok = runCatching {
                        mmr.setDataSource(context, uri)
                        true
                    }.getOrDefault(false)
                    if (ok) {
                        extractFromMmr(mmr, stem, { title }, { title = it },
                            { artist }, { artist = it },
                            { albumArtist }, { albumArtist = it },
                            { album }, { album = it },
                            { genre }, { genre = it },
                            { year }, { year = it },
                            { trackNum }, { trackNum = it },
                            { discNum }, { discNum = it },
                            { composer }, { composer = it },
                            { durSecs }, { durSecs = it },
                            { art }, { art = it })
                    }
                }
            } catch (_: Throwable) {
            } finally {
                runCatching { mmr.release() }
            }
        }

        // If MMR returned nothing via pfd on a cloud URI (e.g. non-seekable fd), try content URI fallback once.
        if (durSecs <= 0f && artist.isBlank() && albumArtist.isBlank() && art == null && ext !in setOf("mp3", "m4b", "m4a", "mp4")) {
            val mmr = MediaMetadataRetriever()
            try {
                mmr.setDataSource(context, uri)
                extractFromMmr(mmr, stem, { title }, { title = it },
                    { artist }, { artist = it },
                    { albumArtist }, { albumArtist = it },
                    { album }, { album = it },
                    { genre }, { genre = it },
                    { year }, { year = it },
                    { trackNum }, { trackNum = it },
                    { discNum }, { discNum = it },
                    { composer }, { composer = it },
                    { durSecs }, { durSecs = it },
                    { art }, { art = it })
            } catch (_: Throwable) {
            } finally {
                runCatching { mmr.release() }
            }
        }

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

    @Suppress("LongParameterList")
    private fun extractFromMmr(
        mmr: MediaMetadataRetriever,
        stem: String,
        getTitle: () -> String, setTitle: (String) -> Unit,
        getArtist: () -> String, setArtist: (String) -> Unit,
        getAlbumArtist: () -> String, setAlbumArtist: (String) -> Unit,
        getAlbum: () -> String, setAlbum: (String) -> Unit,
        getGenre: () -> String, setGenre: (String) -> Unit,
        getYear: () -> Int?, setYear: (Int?) -> Unit,
        getTrackNum: () -> Int?, setTrackNum: (Int?) -> Unit,
        getDiscNum: () -> Int?, setDiscNum: (Int?) -> Unit,
        getComposer: () -> String, setComposer: (String) -> Unit,
        getDurSecs: () -> Float, setDurSecs: (Float) -> Unit,
        getArt: () -> ByteArray?, setArt: (ByteArray?) -> Unit
    ) {
        if (getTitle() == stem) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)?.trim()?.takeIf { it.isNotEmpty() }?.let(setTitle)
        }
        if (getArtist().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)?.trim()?.takeIf { it.isNotEmpty() }?.let(setArtist)
        }
        if (getAlbumArtist().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUMARTIST)?.trim()?.takeIf { it.isNotEmpty() }?.let(setAlbumArtist)
        }
        // Audiobook files (.m4b/.m4a) often store the author/narrator under AUTHOR
        if (getArtist().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_AUTHOR)?.trim()?.takeIf { it.isNotEmpty() }?.let(setArtist)
        }
        if (getAlbumArtist().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_AUTHOR)?.trim()?.takeIf { it.isNotEmpty() }?.let(setAlbumArtist)
        }
        if (getAlbum().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)?.trim()?.takeIf { it.isNotEmpty() }?.let(setAlbum)
        }
        if (getGenre().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_GENRE)?.trim()?.takeIf { it.isNotEmpty() }?.let(setGenre)
        }
        if (getYear() == null) {
            val dateStr = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_YEAR)
                ?: mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DATE)
            dateStr?.trim()?.take(4)?.toIntOrNull()?.let(setYear)
        }
        if (getTrackNum() == null) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CD_TRACK_NUMBER)
                ?.substringBefore('/')?.trim()?.toIntOrNull()?.let(setTrackNum)
        }
        if (getDiscNum() == null) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DISC_NUMBER)
                ?.substringBefore('/')?.trim()?.toIntOrNull()?.let(setDiscNum)
        }
        if (getComposer().isBlank()) {
            mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_COMPOSER)?.trim()?.takeIf { it.isNotEmpty() }?.let(setComposer)
        }
        if (getDurSecs() <= 0f) {
            val d = (mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L) / 1000f
            if (d > 0f) setDurSecs(d)
        }
        if (getArt() == null) {
            runCatching { mmr.embeddedPicture }.getOrNull()?.let(setArt)
        }
    }

    private fun buildChapteredBook(
        context: Context,
        rootUriString: String,
        sf: ScannedFile,
        folderCoverUri: Uri?
    ): AudioBookEntry {
        val id = fnv1aHex(sf.uri.toString())
        val cover = resolveCover(context, id, sf.embeddedArt, folderCoverUri, sf.uri)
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
        val hasMeta = sf.artist.isNotBlank() || sf.albumArtist.isNotBlank() ||
            sf.genre.isNotBlank() || cover != null || total > 0f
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
            dominantRgb = cover?.dominantRgb,
            enriched = hasMeta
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
        val id = fnv1aHex("$rootUriString|$folderPath")
        val firstArt = sorted.firstNotNullOfOrNull { it.embeddedArt }
        val first = sorted.first()
        val cover = resolveCover(context, id, firstArt, folderCoverUri, first.uri)
        val folderTitle = folderPath.substringAfterLast('/').ifBlank { first.fileName.substringBeforeLast('.') }
        val bookTitle = sorted.firstOrNull { it.album.isNotBlank() }?.album ?: folderTitle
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
        val hasMeta = author.isNotBlank() || albumArtist.isNotBlank() ||
            genre.isNotBlank() || cover != null || tracks.any { it.durSecs > 0f }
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
            dominantRgb = cover?.dominantRgb,
            enriched = hasMeta
        )
    }

    private fun resolveCover(
        context: Context,
        bookId: String,
        embedded: ByteArray?,
        folderCoverUri: Uri?,
        fallbackDocUri: Uri?
    ): CoverUtils.ProcessedCover? {
        val bytes = embedded
            ?: folderCoverUri?.let { readUriBytes(context, it) }
            ?: fallbackDocUri?.let { readProviderThumbnailBytes(context, it) }
            ?: return null
        return CoverUtils.saveProcessedCover(context, bookId, bytes)
    }

    /**
     * Falls back to provider-served thumbnails (e.g. Google Drive cached art) when neither
     * embedded artwork nor a folder cover file could be read directly.
     */
    private fun readProviderThumbnailBytes(context: Context, uri: Uri): ByteArray? = runCatching {
        if (uri.scheme != "content") return null
        // Google Drive's SAF provider does not expose audio cover thumbnails and throws FileNotFoundException.
        if (uri.authority == GOOGLE_DRIVE_AUTHORITY) return null
        val bmp = DocumentsContract.getDocumentThumbnail(
            context.contentResolver,
            uri,
            Point(320, 320),
            null
        ) ?: return null
        val out = ByteArrayOutputStream()
        bmp.compress(Bitmap.CompressFormat.JPEG, 88, out)
        bmp.recycle()
        out.toByteArray().takeIf { it.isNotEmpty() }
    }.getOrNull()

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
