package com.narrator.audio

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.documentfile.provider.DocumentFile
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.atomic.AtomicInteger

class NarratorController(
    private val context: Context,
    private val scope: CoroutineScope
) {
    var saved by mutableStateOf(StateStore.loadState(context))
        private set
    val library = mutableStateListOf<AudioBookEntry>().apply {
        addAll(StateStore.loadLibrary(context))
    }

    var currentEntry by mutableStateOf<AudioBookEntry?>(null)
        private set
    var currentBookState by mutableStateOf(BookState())
        private set
    var isPlaying by mutableStateOf(false)
        private set
    var posMs by mutableLongStateOf(0L)
        private set
    var durMs by mutableLongStateOf(0L)
        private set
    var scanning by mutableStateOf(false)
        private set
    var scanProgress by mutableStateOf<String?>(null)
        private set
    var toastMessage by mutableStateOf<String?>(null)

    // Sleep timer state
    var sleepEndElapsedMs by mutableLongStateOf(0L)
        private set
    var sleepEndOfChapter by mutableStateOf(false)
        private set
    var sleepRemainingSecs by mutableLongStateOf(0L)
        private set

    private var controllerFuture: ListenableFuture<MediaController>? = null
    private var controller: MediaController? = null
    private var pollJob: Job? = null
    private var scanJob: Job? = null
    private var lastPersistElapsedMs = 0L
    private var lastResumeScanMs = 0L
    private val lazyTrackEnrichIds = mutableSetOf<String>()

    private val playerListener = object : Player.Listener {
        override fun onIsPlayingChanged(playing: Boolean) {
            isPlaying = playing
            if (!playing) {
                syncPositionFromPlayer()
                persistCurrentProgress()
            }
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            val ctrl = controller ?: return
            val entry = currentEntry ?: return
            val newIdx = ctrl.currentMediaItemIndex.coerceIn(0, entry.tracks.lastIndex.coerceAtLeast(0))
            if (sleepEndOfChapter && reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) {
                ctrl.pause()
                clearSleepTimer()
                showToast("Sleep timer paused at end of chapter")
            }
            if (newIdx != currentBookState.index) {
                currentBookState = currentBookState.copy(index = newIdx, secs = 0L)
                posMs = 0L
                durMs = ctrl.duration.takeIf { it > 0 } ?: (entry.tracks.getOrNull(newIdx)?.durSecs?.times(1000f)?.toLong() ?: 0L)
                persistCurrentProgress()
            }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_READY) {
                val ctrl = controller ?: return
                val entry = currentEntry ?: return
                val trackDur = entry.tracks.getOrNull(currentBookState.index)?.durSecs ?: 0f
                durMs = ctrl.duration.takeIf { it > 0 } ?: (trackDur * 1000f).toLong()
            } else if (playbackState == Player.STATE_ENDED) {
                isPlaying = false
                persistCurrentProgress()
            }
        }
    }

    fun connect() {
        AudioEngineBridge.syncEq(saved.eq)
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        controllerFuture = future
        future.addListener({
            val ctrl = runCatching { future.get() }.getOrNull() ?: return@addListener
            controller = ctrl
            ctrl.addListener(playerListener)
            restoreLastBookIfIdle()
            startPolling()
            resumeMissingMetadataIfNeeded()
        }, ContextCompat.getMainExecutor(context))
    }

    fun release() {
        pollJob?.cancel()
        persistCurrentProgress()
        controller?.removeListener(playerListener)
        controllerFuture?.let { MediaController.releaseFuture(it) }
        controllerFuture = null
        controller = null
    }

    private fun startPolling() {
        pollJob?.cancel()
        pollJob = scope.launch {
            while (isActive) {
                syncPositionFromPlayer()
                checkSleepTimer()
                val now = SystemClock.elapsedRealtime()
                if (isPlaying && now - lastPersistElapsedMs >= 3000L) {
                    lastPersistElapsedMs = now
                    persistCurrentProgress()
                }
                delay(400L)
            }
        }
    }

    private fun syncPositionFromPlayer() {
        val ctrl = controller ?: return
        val entry = currentEntry ?: return
        if (ctrl.mediaItemCount > 0) {
            val idx = ctrl.currentMediaItemIndex.coerceIn(0, entry.tracks.lastIndex.coerceAtLeast(0))
            val p = ctrl.currentPosition.coerceAtLeast(0L)
            val d = ctrl.duration.takeIf { it > 0 }
                ?: (entry.tracks.getOrNull(idx)?.durSecs?.times(1000f)?.toLong() ?: 0L)
            posMs = p
            durMs = d
            isPlaying = ctrl.isPlaying
            if (idx != currentBookState.index || (p / 1000L) != currentBookState.secs) {
                currentBookState = currentBookState.copy(index = idx, secs = p / 1000L)
            }
        }
    }

    private fun checkSleepTimer() {
        if (sleepEndElapsedMs > 0L) {
            val rem = ((sleepEndElapsedMs - SystemClock.elapsedRealtime()) / 1000L).coerceAtLeast(0L)
            sleepRemainingSecs = rem
            if (rem == 0L) {
                controller?.pause()
                clearSleepTimer()
                showToast("Sleep timer finished")
            }
        }
    }

    private fun restoreLastBookIfIdle() {
        val ctrl = controller ?: return
        if (ctrl.mediaItemCount > 0 && currentEntry != null) return
        val lastId = saved.lastBookId ?: return
        val entry = library.firstOrNull { it.id == lastId } ?: return
        openBook(entry, autoplay = false)
    }

    fun showToast(msg: String) {
        toastMessage = msg
    }

    fun clearToast() {
        toastMessage = null
    }

    fun effectiveSpeed(): Float = currentBookState.speed ?: saved.speed

    fun activeAccentRgb(): Triple<Int, Int, Int> {
        val base = if (saved.autoAccent) {
            currentEntry?.dominantRgb ?: saved.accentRgb
        } else {
            saved.accentRgb
        }
        return clampAccentForTheme(base, saved.theme.isDark)
    }

    fun setThemePreset(preset: ThemePreset) {
        saved = saved.copy(
            theme = preset,
            accentRgb = preset.defaultAccentRgb
        )
        StateStore.saveState(context, saved)
    }

    fun setAccentRgb(rgb: Triple<Int, Int, Int>) {
        saved = saved.copy(accentRgb = rgb, autoAccent = false)
        StateStore.saveState(context, saved)
    }

    fun setAutoAccent(enabled: Boolean) {
        saved = saved.copy(autoAccent = enabled)
        StateStore.saveState(context, saved)
    }

    fun setEqConfig(cfg: EqConfig) {
        saved = saved.copy(eq = cfg)
        AudioEngineBridge.syncEq(cfg)
        StateStore.saveState(context, saved)
    }

    fun saveMetadata(req: TagSaveRequest) {
        val entryId = when (val s = req.scope) {
            is TagEditScope.Album -> s.entryId
            is TagEditScope.Track -> s.entryId
        }
        val libIdx = library.indexOfFirst { it.id == entryId }
        if (libIdx < 0) {
            showToast("Book not found in library")
            return
        }
        val oldEntry = library[libIdx]
        val wasCurrent = currentEntry?.id == entryId
        val resumeIdx = currentBookState.index
        val resumeMs = posMs
        val resumePlaying = isPlaying

        scope.launch {
            // Update cover cache on IO thread
            var newCoverPath = oldEntry.coverPath
            var newBackdropPath = oldEntry.backdropPath
            var newDominant = oldEntry.dominantRgb
            when (val ca = req.coverAction) {
                CoverAction.Unchanged -> {}
                CoverAction.Remove -> {
                    withContext(Dispatchers.IO) {
                        oldEntry.coverPath?.let { File(it).delete() }
                        oldEntry.backdropPath?.let { File(it).delete() }
                    }
                    newCoverPath = null
                    newBackdropPath = null
                    newDominant = null
                }
                is CoverAction.Replace -> {
                    val processed = withContext(Dispatchers.IO) {
                        CoverUtils.saveProcessedCover(context, oldEntry.id, ca.bytes)
                    }
                    if (processed != null) {
                        newCoverPath = processed.coverPath
                        newBackdropPath = processed.backdropPath
                        newDominant = processed.dominantRgb
                    }
                }
            }

            // Update in-memory entry & tracks
            val updatedTracks = oldEntry.tracks.mapIndexed { idx, t ->
                when (val s = req.scope) {
                    is TagEditScope.Album -> t.copy(
                        genre = req.genre.ifBlank { t.genre },
                        trackNum = if (req.numberTracksSeq) idx + 1 else t.trackNum
                    )
                    is TagEditScope.Track -> if (idx == s.trackIndex) {
                        t.copy(
                            title = req.title.ifBlank { t.title },
                            artist = req.artist,
                            genre = req.genre,
                            trackNum = req.trackNum,
                            discNum = req.discNum,
                            composer = req.composer,
                            comment = req.comment
                        )
                    } else t
                }
            }

            val updatedEntry = oldEntry.copy(
                title = req.album.ifBlank { oldEntry.title },
                albumArtist = req.albumArtist,
                author = when (val s = req.scope) {
                    is TagEditScope.Album -> req.albumArtist.ifBlank { oldEntry.author }
                    is TagEditScope.Track -> if (req.albumArtist.isNotBlank()) req.albumArtist else oldEntry.author
                },
                genre = req.genre,
                year = req.year,
                tracks = updatedTracks,
                coverPath = newCoverPath,
                backdropPath = newBackdropPath,
                dominantRgb = newDominant,
                enriched = true
            )

            // Best-effort ID3v2.3 file write for MP3 tracks
            val mp3Targets = when (val s = req.scope) {
                is TagEditScope.Album -> updatedEntry.tracks.mapIndexedNotNull { idx, t ->
                    if (t.fileName.lowercase().endsWith(".mp3")) idx to t else null
                }
                is TagEditScope.Track -> {
                    val t = updatedEntry.tracks.getOrNull(s.trackIndex)
                    if (t != null && !s.isChaptered && t.fileName.lowercase().endsWith(".mp3")) {
                        listOf(s.trackIndex to t)
                    } else emptyList()
                }
            }

            var writtenCount = 0
            var failedWrite = false
            if (mp3Targets.isNotEmpty()) {
                val affectsCurrent = wasCurrent && mp3Targets.any { it.first == resumeIdx }
                if (affectsCurrent) {
                    controller?.stop()
                    controller?.clearMediaItems()
                }
                withContext(Dispatchers.IO) {
                    val seenUris = mutableSetOf<String>()
                    for ((idx, t) in mp3Targets) {
                        if (!seenUris.add(t.uriString)) continue
                        val patch = when (req.scope) {
                            is TagEditScope.Album -> Mp3TagWriter.Patch(
                                album = req.album.ifBlank { null },
                                albumArtist = req.albumArtist,
                                genre = req.genre,
                                year = req.year,
                                trackNum = if (req.numberTracksSeq) idx + 1 else null,
                                coverAction = req.coverAction
                            )
                            is TagEditScope.Track -> Mp3TagWriter.Patch(
                                title = req.title.ifBlank { null },
                                artist = req.artist,
                                album = req.album.ifBlank { null },
                                albumArtist = req.albumArtist,
                                genre = req.genre,
                                year = req.year,
                                trackNum = req.trackNum,
                                discNum = req.discNum,
                                composer = req.composer,
                                comment = req.comment,
                                coverAction = req.coverAction
                            )
                        }
                        val res = Mp3TagWriter.write(context, Uri.parse(t.uriString), patch)
                        if (res.isSuccess) writtenCount++ else failedWrite = true
                    }
                }
                if (affectsCurrent) {
                    currentEntry = updatedEntry
                    loadMediaItemsIntoPlayer(updatedEntry, resumeIdx, resumeMs, resumePlaying)
                }
            }

            library[libIdx] = updatedEntry
            if (wasCurrent) {
                currentEntry = updatedEntry
            }
            StateStore.saveLibrary(context, library)

            val msg = when {
                writtenCount > 0 && !failedWrite -> "Saved tags to library and $writtenCount MP3 file${if (writtenCount == 1) "" else "s"}."
                writtenCount > 0 -> "Saved to library ($writtenCount MP3 updated; some files read-only)."
                mp3Targets.isNotEmpty() && failedWrite -> "Saved in library (audio file is read-only)."
                else -> "Tags saved in library."
            }
            showToast(msg)
        }
    }

    fun addRootFolder(uri: Uri) {
        val takenWrite = runCatching {
            context.contentResolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
            )
        }.isSuccess
        if (!takenWrite) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION
                )
            }
        }
        val uriStr = uri.toString()
        if (saved.roots.any { it.uriString == uriStr }) {
            rescanLibrary()
            return
        }
        val doc = DocumentFile.fromTreeUri(context, uri)
        val name = doc?.name?.takeIf { it.isNotBlank() } ?: "Audiobooks"
        saved = saved.copy(roots = saved.roots + RootFolder(uriStr, name))
        StateStore.saveState(context, saved)
        rescanLibrary()
    }

    fun removeRootFolder(index: Int) {
        if (index !in saved.roots.indices) return
        val updated = saved.roots.toMutableList().apply { removeAt(index) }
        saved = saved.copy(roots = updated)
        StateStore.saveState(context, saved)
        rescanLibrary()
    }

    fun addAudioFiles(uris: List<Uri>) {
        if (uris.isEmpty()) return
        scanning = true
        showToast("Importing ${uris.size} audio file${if (uris.size == 1) "" else "s"}...")
        scope.launch {
            val resolved = withContext(Dispatchers.IO) {
                uris.mapNotNull { uri ->
                    val displayName = runCatching {
                        context.contentResolver.query(
                            uri,
                            arrayOf(android.provider.OpenableColumns.DISPLAY_NAME),
                            null, null, null
                        )?.use { c ->
                            if (c.moveToFirst()) c.getString(0) else null
                        }
                    }.getOrNull() ?: uri.lastPathSegment?.substringAfterLast('/') ?: "Audio"

                    val persisted = runCatching {
                        context.contentResolver.takePersistableUriPermission(
                            uri,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION
                        )
                    }.isSuccess

                    val finalUri = if (persisted) {
                        uri
                    } else {
                        LibraryScanner.copyUriToInternal(context, uri, displayName)
                    }
                    finalUri?.let { it to displayName }
                }
            }
            val addedEntries = withContext(Dispatchers.IO) {
                LibraryScanner.scanSingleFiles(context, resolved)
            }
            val existingIds = library.map { it.id }.toSet()
            val fresh = addedEntries.filter { it.id !in existingIds }
            library.addAll(fresh)
            StateStore.saveLibrary(context, library)
            scanning = false
            val msg = when {
                fresh.isNotEmpty() -> "Added ${fresh.size} item${if (fresh.size == 1) "" else "s"} from files/cloud."
                addedEntries.isNotEmpty() -> "Selected files are already in your library."
                else -> "Couldn't read the selected files from that provider."
            }
            showToast(msg)
        }
    }

    fun removeBook(bookId: String) {
        val removed = library.firstOrNull { it.id == bookId }
        if (removed?.rootUriString == LibraryScanner.IMPORTED_ROOT) {
            removed.tracks.forEach { t ->
                val u = Uri.parse(t.uriString)
                if (u.scheme == "file") {
                    u.path?.let { File(it).takeIf { f -> f.absolutePath.startsWith(context.filesDir.absolutePath) }?.delete() }
                }
            }
        }
        library.removeAll { it.id == bookId }
        val newRecent = saved.recent.filter { it != bookId }
        val newBooks = saved.books.toMutableMap().apply { remove(bookId) }
        val newLast = if (saved.lastBookId == bookId) null else saved.lastBookId
        saved = saved.copy(recent = newRecent, books = newBooks, lastBookId = newLast)
        if (currentEntry?.id == bookId) {
            controller?.stop()
            controller?.clearMediaItems()
            currentEntry = null
            currentBookState = BookState()
            posMs = 0L
            durMs = 0L
        }
        StateStore.saveLibrary(context, library)
        StateStore.saveState(context, saved)
        showToast("Removed from library")
    }

    fun onAppForeground() {
        val now = SystemClock.elapsedRealtime()
        if (now - lastResumeScanMs < 12_000L) return
        resumeMissingMetadataIfNeeded()
    }

    /**
     * Automatically resumes metadata enrichment when returning to foreground if any cloud or
     * local folders are still missing tags (e.g., if Google Drive was blocked while screen-off).
     */
    private fun resumeMissingMetadataIfNeeded() {
        if (scanning || saved.roots.isEmpty()) return
        val hasMissing = library.any {
            it.rootUriString != LibraryScanner.IMPORTED_ROOT && !it.enriched && !it.hasMetadata()
        }
        if (hasMissing) {
            lastResumeScanMs = SystemClock.elapsedRealtime()
            rescanLibrary(onlyMissing = true)
        }
    }

    fun rescanLibrary(onlyMissing: Boolean = false) {
        scanJob?.cancel()
        val imported = library.filter { it.rootUriString == LibraryScanner.IMPORTED_ROOT }
        if (saved.roots.isEmpty()) {
            library.clear()
            library.addAll(imported)
            StateStore.saveLibrary(context, library)
            scanning = false
            scanProgress = null
            return
        }
        val previousByFolder = library
            .filter { it.rootUriString != LibraryScanner.IMPORTED_ROOT }
            .groupBy { "${it.rootUriString}|${it.folderPath}" }
        scanning = true
        scanProgress = if (onlyMissing) "Resuming tag scan..." else "Scanning folders..."
        if (!onlyMissing) showToast("Scanning folders...")
        val roots = saved.roots
        scanJob = scope.launch {
            // Phase 1: fast DocumentsContract folder discovery -> show books immediately while
            // preserving any already-enriched entries (including chaptered .m4b books).
            val folders = withContext(Dispatchers.IO) {
                LibraryScanner.discoverFolders(context, roots)
            }
            if (folders.isEmpty() && imported.isEmpty()) {
                scanning = false
                scanProgress = null
                if (!onlyMissing) {
                    library.clear()
                    StateStore.saveLibrary(context, library)
                    showToast("No audio files found. For cloud apps (Drive, OneDrive, Dropbox), use Add audio files.")
                }
                return@launch
            }
            if (onlyMissing && folders.isEmpty()) {
                scanning = false
                scanProgress = null
                return@launch
            }
            val placeholders = folders.flatMap { df ->
                LibraryScanner.placeholderEntries(
                    df,
                    previousByFolder["${df.rootUriString}|${df.folderPath}"].orEmpty()
                )
            }
            val merged = (placeholders + imported).distinctBy { it.id }.sortedBy { it.title.lowercase() }
            library.clear()
            library.addAll(merged)
            val snap = library.toList()
            withContext(Dispatchers.IO) { StateStore.saveLibrary(context, snap) }

            // Phase 2: prioritize lightweight MP3 header folders before heavy single-file M4B/MP4
            // containers so fast books populate immediately instead of starving behind 1GB+ M4Bs.
            fun containerTier(df: LibraryScanner.DiscoveredFolder): Int {
                val ext = df.files.firstOrNull()?.fileName?.substringAfterLast('.', "")?.lowercase() ?: ""
                return if (df.files.size == 1 && ext in setOf("m4b", "m4a", "mp4")) 1 else 0
            }

            val targets = if (onlyMissing) {
                folders.filter { df ->
                    val prev = previousByFolder["${df.rootUriString}|${df.folderPath}"].orEmpty()
                    prev.isEmpty() || prev.any { !it.enriched && !it.hasMetadata() }
                }.sortedWith(compareBy<LibraryScanner.DiscoveredFolder> { containerTier(it) }.thenBy { it.folderPath.lowercase() })
            } else {
                folders.sortedWith(
                    compareBy<LibraryScanner.DiscoveredFolder> { df ->
                        val prev = previousByFolder["${df.rootUriString}|${df.folderPath}"].orEmpty()
                        if (prev.any { it.enriched || it.hasMetadata() }) 1 else 0
                    }.thenBy { containerTier(it) }.thenBy { it.folderPath.lowercase() }
                )
            }
            Log.i("NarratorScan", "phase2 targets count=${targets.size} first3=${targets.take(3).map { it.folderPath.substringAfterLast('/') }}")

            if (targets.isEmpty()) {
                scanning = false
                scanProgress = null
                return@launch
            }

            val total = targets.size
            val done = AtomicInteger(0)
            val semaphore = Semaphore(2)
            val largeContainerMutex = Mutex()
            scanProgress = "Reading tags 0/$total..."
            if (roots.any { it.uriString.contains("docs.storage") }) {
                // Give OS netpolicy / Drive provider a brief beat to transition to BTOP allowlist.
                delay(350L)
            }
            Log.i("NarratorScan", "Start phase 2: folders=${folders.size} targets=$total onlyMissing=$onlyMissing")

            targets.map { df ->
                async {
                    val folderKey = "${df.rootUriString}|${df.folderPath}"
                    val placeholderId = LibraryScanner.fnv1aHex(folderKey)
                    val prevEntries = previousByFolder[folderKey].orEmpty()
                    val isLargeContainer = containerTier(df) == 1
                    val enriched = semaphore.withPermit {
                        if (isLargeContainer) {
                            largeContainerMutex.withLock {
                                withContext(Dispatchers.IO) {
                                    LibraryScanner.enrichFolder(context, df)
                                }
                            }
                        } else {
                            withContext(Dispatchers.IO) {
                                LibraryScanner.enrichFolder(context, df) { preview ->
                                    scope.launch {
                                        val idx = library.indexOfFirst { it.id == preview.id }
                                        if (idx >= 0) {
                                            library[idx] = preview
                                        }
                                    }
                                }
                            }
                        }
                    }
                    val count = done.incrementAndGet()
                    scanProgress = "Reading tags $count/$total..."
                    Log.i("NarratorScan", "Done $count/$total: ${df.folderPath.substringAfterLast('/')} enriched=${enriched.size} meta=${enriched.any { it.hasMetadata() }}")

                    if (enriched.isNotEmpty()) {
                        val gotUsefulMeta = enriched.any { it.hasMetadata() }
                        val hadUsefulMeta = prevEntries.any { it.hasMetadata() }
                        if (gotUsefulMeta || !hadUsefulMeta) {
                            library.removeAll { it.id == placeholderId }
                            for (entry in enriched) {
                                val existingIdx = library.indexOfFirst { it.id == entry.id }
                                if (existingIdx >= 0) {
                                    library[existingIdx] = entry
                                } else {
                                    library.add(entry)
                                }
                                if (currentEntry?.id == entry.id) {
                                    currentEntry = entry
                                }
                            }
                        }
                    }
                    // Persist incrementally so enriched tags aren't lost if closed mid-scan
                    if (isLargeContainer || count % 2 == 0 || count == total) {
                        val snapNow = library.toList()
                        withContext(Dispatchers.IO) { StateStore.saveLibrary(context, snapNow) }
                    }
                }
            }.awaitAll()

            val validIds = library.map { it.id }.toSet()
            saved = saved.copy(recent = saved.recent.filter { it in validIds })
            StateStore.saveLibrary(context, library)
            StateStore.saveState(context, saved)
            scanning = false
            scanProgress = null
            val stillMissing = library.count { !it.enriched && !it.hasMetadata() }
            if (stillMissing > 0) {
                val hasDrive = saved.roots.any { it.uriString.contains("docs.storage") }
                val hint = if (hasDrive) " (allow Google Drive Unrestricted battery/data or tap Rescan)" else ""
                showToast("Found ${library.size} books · $stillMissing couldn't be read$hint")
            } else {
                showToast("Found ${library.size} audiobook${if (library.size == 1) "" else "s"}")
            }
        }
    }

    fun openBook(entry: AudioBookEntry, autoplay: Boolean = true) {
        persistCurrentProgress()
        val existing = saved.books[entry.id] ?: BookState()
        val startIdx = existing.index.coerceIn(0, entry.tracks.lastIndex.coerceAtLeast(0))
        val startSecs = existing.secs.coerceAtLeast(0L)
        currentEntry = entry
        currentBookState = existing.copy(index = startIdx, secs = startSecs)

        val newRecent = (listOf(entry.id) + saved.recent.filter { it != entry.id }).take(12)
        saved = saved.copy(lastBookId = entry.id, recent = newRecent)
        StateStore.saveState(context, saved)

        loadMediaItemsIntoPlayer(entry, startIdx, startSecs * 1000L, autoplay)
        lazyEnrichTracksIfNeeded(entry)
    }

    private fun lazyEnrichTracksIfNeeded(entry: AudioBookEntry) {
        if (entry.tracks.size <= 1) return
        val needsTracks = entry.tracks.drop(1).any { it.artist.isBlank() && it.durSecs <= 0f && it.trackNum == null }
        if (!needsTracks || !lazyTrackEnrichIds.add(entry.id)) return
        scope.launch {
            val updated = withContext(Dispatchers.IO) {
                LibraryScanner.enrichBookTracks(context, entry)
            }
            val idx = library.indexOfFirst { it.id == entry.id }
            if (idx >= 0) {
                library[idx] = updated
            }
            if (currentEntry?.id == entry.id) {
                currentEntry = updated
            }
            val snap = library.toList()
            withContext(Dispatchers.IO) { StateStore.saveLibrary(context, snap) }
        }
    }

    fun openBookAtTrack(entry: AudioBookEntry, trackIndex: Int, seekSecs: Long = 0L, autoplay: Boolean = true) {
        if (entry.tracks.isEmpty()) return
        val safeIdx = trackIndex.coerceIn(0, entry.tracks.lastIndex)
        val safeSecs = seekSecs.coerceAtLeast(0L)
        if (currentEntry?.id == entry.id && (controller?.mediaItemCount ?: 0) == entry.tracks.size) {
            playTrack(safeIdx, safeSecs, autoplay)
            return
        }
        persistCurrentProgress()
        val existing = saved.books[entry.id] ?: BookState()
        currentEntry = entry
        currentBookState = existing.copy(index = safeIdx, secs = safeSecs)

        val newRecent = (listOf(entry.id) + saved.recent.filter { it != entry.id }).take(12)
        saved = saved.copy(lastBookId = entry.id, recent = newRecent)
        StateStore.saveState(context, saved)

        loadMediaItemsIntoPlayer(entry, safeIdx, safeSecs * 1000L, autoplay)
        lazyEnrichTracksIfNeeded(entry)
    }

    fun playTrack(trackIndex: Int, seekSecs: Long = 0L, autoplay: Boolean = true) {
        val entry = currentEntry ?: return
        if (trackIndex !in entry.tracks.indices) return
        val ctrl = controller ?: return
        currentBookState = currentBookState.copy(index = trackIndex, secs = seekSecs)
        posMs = seekSecs * 1000L
        durMs = (entry.tracks[trackIndex].durSecs * 1000f).toLong()
        ctrl.seekTo(trackIndex, seekSecs * 1000L)
        ctrl.playWhenReady = autoplay
        if (autoplay) ctrl.play() else ctrl.pause()
        persistCurrentProgress()
    }

    private fun loadMediaItemsIntoPlayer(
        entry: AudioBookEntry,
        startIdx: Int,
        startPosMs: Long,
        autoplay: Boolean
    ) {
        val ctrl = controller ?: return
        if (entry.tracks.isEmpty()) return

        val uriCounts = entry.tracks.groupingBy { it.uriString }.eachCount()
        val artUri = entry.coverPath?.let { path ->
            File(path).takeIf { it.exists() }?.let { Uri.fromFile(it) }
        }

        val items = entry.tracks.mapIndexed { idx, track ->
            val isChaptered = (uriCounts[track.uriString] ?: 1) > 1
            val metadata = MediaMetadata.Builder()
                .setTitle(track.title)
                .setAlbumTitle(entry.title)
                .setArtist(entry.effectiveAlbumArtist())
                .setArtworkUri(artUri)
                .build()

            val builder = MediaItem.Builder()
                .setUri(Uri.parse(track.uriString))
                .setMediaId("${entry.id}:$idx")
                .setMediaMetadata(metadata)

            if (isChaptered) {
                val clipStart = (track.startSecs * 1000f).toLong().coerceAtLeast(0L)
                val clipEnd = if (idx < entry.tracks.lastIndex && track.durSecs > 0f) {
                    ((track.startSecs + track.durSecs) * 1000f).toLong()
                } else {
                    C.TIME_END_OF_SOURCE
                }
                builder.setClippingConfiguration(
                    MediaItem.ClippingConfiguration.Builder()
                        .setStartPositionMs(clipStart)
                        .setEndPositionMs(clipEnd)
                        .build()
                )
            }
            builder.build()
        }

        ctrl.setMediaItems(items, startIdx, startPosMs)
        ctrl.setPlaybackSpeed(effectiveSpeed())
        ctrl.playWhenReady = autoplay
        ctrl.prepare()
        posMs = startPosMs
        durMs = (entry.tracks[startIdx].durSecs * 1000f).toLong()
    }

    fun togglePlayPause() {
        val ctrl = controller ?: return
        if (ctrl.isPlaying) {
            ctrl.pause()
        } else {
            if (ctrl.mediaItemCount == 0 && currentEntry != null) {
                loadMediaItemsIntoPlayer(
                    currentEntry!!,
                    currentBookState.index,
                    currentBookState.secs * 1000L,
                    true
                )
            } else {
                ctrl.play()
            }
        }
    }

    fun seekToMs(ms: Long) {
        val ctrl = controller ?: return
        val target = ms.coerceIn(0L, durMs.coerceAtLeast(0L))
        ctrl.seekTo(target)
        posMs = target
        currentBookState = currentBookState.copy(secs = target / 1000L)
        persistCurrentProgress()
    }

    fun skipSecs(deltaSecs: Long) {
        val ctrl = controller ?: return
        val target = (ctrl.currentPosition + deltaSecs * 1000L).coerceIn(0L, durMs.coerceAtLeast(Long.MAX_VALUE / 2))
        ctrl.seekTo(target)
        posMs = target
        currentBookState = currentBookState.copy(secs = target / 1000L)
        persistCurrentProgress()
    }

    fun prevTrack() {
        val idx = currentBookState.index
        if (posMs > 5_000L) {
            seekToMs(0L)
        } else if (idx > 0) {
            playTrack(idx - 1, 0L, isPlaying)
        } else {
            seekToMs(0L)
        }
    }

    fun nextTrack() {
        val entry = currentEntry ?: return
        val idx = currentBookState.index
        if (idx < entry.tracks.lastIndex) {
            playTrack(idx + 1, 0L, isPlaying)
        }
    }

    fun setSpeed(newSpeed: Float) {
        controller?.setPlaybackSpeed(newSpeed)
        currentBookState = currentBookState.copy(speed = newSpeed)
        saved = saved.copy(speed = newSpeed)
        persistCurrentProgress()
    }

    fun addBookmark(note: String) {
        val entry = currentEntry ?: return
        val secs = (posMs / 1000L).coerceAtLeast(0L)
        val label = note.trim().ifBlank {
            entry.tracks.getOrNull(currentBookState.index)?.title ?: "Bookmark"
        }
        val bm = Bookmark(currentBookState.index, secs, label)
        currentBookState = currentBookState.copy(bookmarks = currentBookState.bookmarks + bm)
        persistCurrentProgress()
        showToast("Bookmark saved at ${formatClock(secs)}")
    }

    fun removeBookmark(index: Int) {
        if (index !in currentBookState.bookmarks.indices) return
        val list = currentBookState.bookmarks.toMutableList().apply { removeAt(index) }
        currentBookState = currentBookState.copy(bookmarks = list)
        persistCurrentProgress()
    }

    fun jumpToBookmark(bm: Bookmark) {
        playTrack(bm.fileIndex, bm.secs, true)
    }

    fun setSleepMinutes(minutes: Long) {
        sleepEndOfChapter = false
        sleepEndElapsedMs = SystemClock.elapsedRealtime() + minutes * 60_000L
        sleepRemainingSecs = minutes * 60L
        showToast("Sleep timer set for $minutes min")
    }

    fun setSleepAtEndOfChapter() {
        sleepEndElapsedMs = 0L
        sleepRemainingSecs = 0L
        sleepEndOfChapter = true
        showToast("Sleep timer: end of chapter")
    }

    fun clearSleepTimer() {
        sleepEndElapsedMs = 0L
        sleepRemainingSecs = 0L
        sleepEndOfChapter = false
    }

    private fun persistCurrentProgress() {
        val entry = currentEntry ?: return
        val updatedBooks = saved.books.toMutableMap()
        updatedBooks[entry.id] = currentBookState
        saved = saved.copy(lastBookId = entry.id, books = updatedBooks)
        StateStore.saveState(context, saved)
    }
}
