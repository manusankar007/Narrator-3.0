package com.narrator.audio

import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.MenuBook
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File

@Composable
private fun rememberBitmap(path: String?): ImageBitmap? {
    return remember(path) {
        if (path == null) null
        else runCatching {
            val f = File(path)
            if (f.exists()) BitmapFactory.decodeFile(f.absolutePath)?.asImageBitmap() else null
        }.getOrNull()
    }
}

@Composable
fun CoverArt(
    coverPath: String?,
    modifier: Modifier = Modifier,
    cornerDp: Int = 14,
    surfaceColor: Color,
    iconTint: Color
) {
    val bmp = rememberBitmap(coverPath)
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(cornerDp.dp))
            .background(surfaceColor),
        contentAlignment = Alignment.Center
    ) {
        if (bmp != null) {
            Image(
                bitmap = bmp,
                contentDescription = "Book cover",
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        } else {
            Icon(
                imageVector = Icons.AutoMirrored.Filled.MenuBook,
                contentDescription = null,
                tint = iconTint,
                modifier = Modifier.fillMaxSize(0.36f)
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NarratorAppScreen(
    ctl: NarratorController,
    onPickFolder: () -> Unit,
    onPickFiles: () -> Unit
) {
    val preset = ctl.saved.theme
    val accent = rgbToColor(ctl.activeAccentRgb())
    val onAccent = contrastText(accent)

    var activeTab by remember { mutableStateOf(LibraryTab.Albums) }
    var settingsOpen by remember { mutableStateOf(false) }
    var searchOpen by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var sortMode by remember { mutableStateOf(SortMode.ByArtist) }
    var artistMode by remember { mutableStateOf(ArtistMode.AlbumArtists) }
    var artistAsc by remember { mutableStateOf(true) }
    var selectedArtist by remember { mutableStateOf<String?>(null) }
    var selectedGenre by remember { mutableStateOf<String?>(null) }
    var selectedFolderPath by remember { mutableStateOf<String?>(null) }
    var selectedBookId by remember { mutableStateOf<String?>(null) }
    var playerSheetOpen by remember { mutableStateOf(false) }
    var eqSheetOpen by remember { mutableStateOf(false) }
    var addMenuOpen by remember { mutableStateOf(false) }
    var tagEditorTarget by remember { mutableStateOf<Pair<AudioBookEntry, TagEditScope>?>(null) }

    // Hoisted scroll states so navigating into an album or settings and coming back
    // restores the exact scroll position instead of jumping back to the top.
    val albumsGridState = rememberLazyGridState()
    val artistsListState = rememberLazyListState()
    val genresListState = rememberLazyListState()
    val foldersListState = rememberLazyListState()

    val selectedBook = selectedBookId?.let { id -> ctl.library.firstOrNull { it.id == id } }
    BackHandler(enabled = settingsOpen || selectedBook != null) {
        if (settingsOpen) {
            settingsOpen = false
        } else {
            selectedBookId = null
        }
    }

    val snackbarHostState = remember { SnackbarHostState() }
    LaunchedEffect(ctl.toastMessage) {
        val msg = ctl.toastMessage
        if (msg != null) {
            snackbarHostState.showSnackbar(msg)
            ctl.clearToast()
        }
    }

    NarratorTheme(preset = preset, accent = accent) {
        val bgBmp = rememberBitmap(
            if (!preset.isAmoled) ctl.currentEntry?.backdropPath else null
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(listOf(preset.baseColor, preset.baseToColor))
                )
        ) {
            if (bgBmp != null && preset.wallpaperStrength > 0f) {
                Image(
                    bitmap = bgBmp,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .fillMaxSize()
                        .alpha(preset.wallpaperStrength)
                )
            }

            Scaffold(
                containerColor = Color.Transparent,
                snackbarHost = { SnackbarHost(snackbarHostState) },
                bottomBar = {
                    ctl.currentEntry?.let { entry ->
                        MiniPlayerBar(
                            entry = entry,
                            state = ctl.currentBookState,
                            isPlaying = ctl.isPlaying,
                            posMs = ctl.posMs,
                            durMs = ctl.durMs,
                            preset = preset,
                            accent = accent,
                            onAccent = onAccent,
                            onExpand = { playerSheetOpen = true },
                            onTogglePlay = { ctl.togglePlayPause() },
                            onBack10 = { ctl.skipSecs(-10) },
                            onForward30 = { ctl.skipSecs(30) }
                        )
                    }
                }
            ) { padding ->
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(padding)
                ) {
                    // Top bar
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Image(
                            painter = painterResource(R.drawable.narrator_logo),
                            contentDescription = "Narrator logo",
                            modifier = Modifier
                                .size(38.dp)
                                .clip(RoundedCornerShape(10.dp))
                        )
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                "Narrator",
                                style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.Bold,
                                color = preset.textColor
                            )
                            if (ctl.scanning) {
                                Text(
                                    ctl.scanProgress ?: "Scanning library...",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = accent
                                )
                            } else {
                                Text(
                                    "${ctl.library.size} audiobook${if (ctl.library.size == 1) "" else "s"}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = preset.secondaryColor
                                )
                            }
                        }
                        IconButton(onClick = { eqSheetOpen = true }) {
                            Icon(
                                Icons.Default.Equalizer,
                                contentDescription = "Equalizer",
                                tint = if (ctl.saved.eq.enabled) accent else preset.textColor
                            )
                        }
                        IconButton(onClick = { searchOpen = !searchOpen; if (!searchOpen) searchQuery = "" }) {
                            Icon(
                                if (searchOpen) Icons.Default.Close else Icons.Default.Search,
                                contentDescription = "Search",
                                tint = preset.textColor
                            )
                        }
                        Box {
                            IconButton(onClick = { addMenuOpen = true }) {
                                Icon(
                                    Icons.Default.CreateNewFolder,
                                    contentDescription = "Add folder or files",
                                    tint = preset.textColor
                                )
                            }
                            DropdownMenu(expanded = addMenuOpen, onDismissRequest = { addMenuOpen = false }) {
                                DropdownMenuItem(
                                    text = { Text("Add folder (local storage)") },
                                    onClick = { addMenuOpen = false; onPickFolder() },
                                    leadingIcon = { Icon(Icons.Default.CreateNewFolder, null) }
                                )
                                DropdownMenuItem(
                                    text = { Text("Add audio files (Cloud / Drive)") },
                                    onClick = { addMenuOpen = false; onPickFiles() },
                                    leadingIcon = { Icon(Icons.Default.CloudQueue, null) }
                                )
                            }
                        }
                        IconButton(onClick = { settingsOpen = !settingsOpen }) {
                            Icon(
                                Icons.Default.Settings,
                                contentDescription = "Settings",
                                tint = if (settingsOpen) accent else preset.textColor
                            )
                        }
                    }

                    if (searchOpen) {
                        OutlinedTextField(
                            value = searchQuery,
                            onValueChange = { searchQuery = it },
                            placeholder = { Text("Search title, author, genre...") },
                            singleLine = true,
                            leadingIcon = { Icon(Icons.Default.Search, null) },
                            trailingIcon = {
                                if (searchQuery.isNotEmpty()) {
                                    IconButton(onClick = { searchQuery = "" }) {
                                        Icon(Icons.Default.Clear, "Clear")
                                    }
                                }
                            },
                            shape = RoundedCornerShape(16.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 4.dp)
                        )
                    }

                    // Navigation pills (Settings moved to top-right gear button)
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        items(LibraryTab.entries.filter { it != LibraryTab.Settings }) { tab ->
                            val selected = !settingsOpen && selectedBook == null && tab == activeTab
                            Surface(
                                shape = RoundedCornerShape(20.dp),
                                color = if (selected) accent else preset.surfaceColor,
                                border = androidx.compose.foundation.BorderStroke(
                                    1.dp,
                                    if (selected) accent else preset.borderColor
                                ),
                                modifier = Modifier.clickable {
                                    settingsOpen = false
                                    selectedBookId = null
                                    activeTab = tab
                                }
                            ) {
                                Text(
                                    text = tab.label,
                                    color = if (selected) onAccent else preset.textColor,
                                    style = MaterialTheme.typography.labelLarge,
                                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp)
                                )
                            }
                        }
                    }

                    if (settingsOpen) {
                        SettingsTabView(
                            ctl = ctl,
                            preset = preset,
                            accent = accent,
                            onAccent = onAccent,
                            onPickFolder = onPickFolder,
                            onPickFiles = onPickFiles
                        )
                    } else if (selectedBook != null) {
                        AlbumDetailView(
                            book = selectedBook,
                            ctl = ctl,
                            preset = preset,
                            accent = accent,
                            onAccent = onAccent,
                            onBack = { selectedBookId = null },
                            onEditTags = { scope -> tagEditorTarget = selectedBook to scope }
                        )
                    } else if (ctl.library.isEmpty() && activeTab != LibraryTab.Visualizer) {
                        EmptyLibraryView(
                            preset = preset,
                            accent = accent,
                            onAccent = onAccent,
                            scanning = ctl.scanning,
                            onPickFolder = onPickFolder,
                            onPickFiles = onPickFiles
                        )
                    } else {
                        when (activeTab) {
                            LibraryTab.Albums -> AlbumsTabView(
                                ctl = ctl,
                                gridState = albumsGridState,
                                query = searchQuery,
                                sortMode = sortMode,
                                onSortChange = { sortMode = it },
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent,
                                onOpenBook = { selectedBookId = it.id },
                                onPlayBook = { ctl.openBook(it, autoplay = true) },
                                onEditTags = { book -> tagEditorTarget = book to TagEditScope.Album(book.id) }
                            )
                            LibraryTab.Artists -> ArtistsTabView(
                                ctl = ctl,
                                listState = artistsListState,
                                query = searchQuery,
                                artistMode = artistMode,
                                onArtistModeChange = { artistMode = it; selectedArtist = null },
                                asc = artistAsc,
                                onToggleAsc = { artistAsc = !artistAsc },
                                selectedArtist = selectedArtist,
                                onSelectArtist = { selectedArtist = it },
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent,
                                onOpenBook = { selectedBookId = it.id }
                            )
                            LibraryTab.Genres -> GenresTabView(
                                ctl = ctl,
                                listState = genresListState,
                                query = searchQuery,
                                selectedGenre = selectedGenre,
                                onSelectGenre = { selectedGenre = it },
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent,
                                onOpenBook = { selectedBookId = it.id }
                            )
                            LibraryTab.Folders -> FoldersTabView(
                                ctl = ctl,
                                listState = foldersListState,
                                selectedFolder = selectedFolderPath,
                                onSelectFolder = { selectedFolderPath = it },
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent,
                                onPickFolder = onPickFolder,
                                onPickFiles = onPickFiles,
                                onOpenBook = { selectedBookId = it.id }
                            )
                            LibraryTab.Visualizer -> VisualizerTabView(
                                ctl = ctl,
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent
                            )
                            LibraryTab.Settings -> SettingsTabView(
                                ctl = ctl,
                                preset = preset,
                                accent = accent,
                                onAccent = onAccent,
                                onPickFolder = onPickFolder,
                                onPickFiles = onPickFiles
                            )
                        }
                    }
                }
            }

            if (playerSheetOpen && ctl.currentEntry != null) {
                FullPlayerSheet(
                    ctl = ctl,
                    entry = ctl.currentEntry!!,
                    preset = preset,
                    accent = accent,
                    onAccent = onAccent,
                    onOpenEq = { eqSheetOpen = true },
                    onEditTags = { scope -> tagEditorTarget = ctl.currentEntry!! to scope },
                    onDismiss = { playerSheetOpen = false }
                )
            }

            if (eqSheetOpen) {
                EqualizerSheet(
                    cfg = ctl.saved.eq,
                    preset = preset,
                    accent = accent,
                    onAccent = onAccent,
                    onConfigChange = { ctl.setEqConfig(it) },
                    onDismiss = { eqSheetOpen = false }
                )
            }

            tagEditorTarget?.let { (book, scope) ->
                TagEditorSheet(
                    entry = book,
                    scope = scope,
                    preset = preset,
                    accent = accent,
                    onAccent = onAccent,
                    onSave = { req -> ctl.saveMetadata(req) },
                    onDismiss = { tagEditorTarget = null }
                )
            }
        }
    }
}

@Composable
private fun EmptyLibraryView(
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    scanning: Boolean,
    onPickFolder: () -> Unit,
    onPickFiles: () -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Image(
            painter = painterResource(R.drawable.narrator_logo),
            contentDescription = "Narrator logo",
            modifier = Modifier
                .size(92.dp)
                .clip(RoundedCornerShape(22.dp))
        )
        Spacer(Modifier.height(18.dp))
        Text(
            "Your library is ready for a story",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            color = preset.textColor
        )
        Spacer(Modifier.height(6.dp))
        Text(
            "Add a local folder or pick audio files directly from Google Drive, OneDrive, Dropbox, or any cloud app.",
            style = MaterialTheme.typography.bodyMedium,
            color = preset.secondaryColor
        )
        Spacer(Modifier.height(20.dp))
        Button(
            onClick = onPickFolder,
            enabled = !scanning,
            colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = onAccent),
            shape = RoundedCornerShape(14.dp)
        ) {
            Icon(Icons.Default.CreateNewFolder, null, Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(if (scanning) "Scanning..." else "Add audio folder", fontWeight = FontWeight.SemiBold)
        }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(
            onClick = onPickFiles,
            enabled = !scanning,
            shape = RoundedCornerShape(14.dp)
        ) {
            Icon(Icons.Default.CloudQueue, null, Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text("Add audio files (Cloud / Drive)")
        }
    }
}

private fun filterBooks(books: List<AudioBookEntry>, query: String): List<AudioBookEntry> {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return books
    return books.filter { b ->
        b.title.lowercase().contains(q) ||
            b.author.lowercase().contains(q) ||
            b.albumArtist.lowercase().contains(q) ||
            b.genre.lowercase().contains(q)
    }
}

@Composable
private fun AlbumsTabView(
    ctl: NarratorController,
    gridState: LazyGridState,
    query: String,
    sortMode: SortMode,
    onSortChange: (SortMode) -> Unit,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onOpenBook: (AudioBookEntry) -> Unit,
    onPlayBook: (AudioBookEntry) -> Unit,
    onEditTags: (AudioBookEntry) -> Unit
) {
    val filtered = remember(ctl.library.toList(), query, sortMode) {
        val list = filterBooks(ctl.library, query)
        when (sortMode) {
            SortMode.ByArtist -> list.sortedWith(compareBy<AudioBookEntry> { it.effectiveAlbumArtist().lowercase() }.thenBy { it.title.lowercase() })
            SortMode.ByTitle -> list.sortedBy { it.title.lowercase() }
            SortMode.ByYear -> list.sortedWith(compareBy<AudioBookEntry> { it.year ?: Int.MAX_VALUE }.thenBy { it.title.lowercase() })
        }
    }
    val recentBooks = remember(ctl.saved.recent, ctl.library.toList()) {
        ctl.saved.recent.mapNotNull { id -> ctl.library.firstOrNull { it.id == id } }
    }

    Column(Modifier.fillMaxSize()) {
        // Sort row
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text("Sort:", style = MaterialTheme.typography.labelMedium, color = preset.secondaryColor)
            SortMode.entries.forEach { mode ->
                val sel = mode == sortMode
                FilterChip(
                    selected = sel,
                    onClick = { onSortChange(mode) },
                    label = { Text(mode.label, maxLines = 1, fontSize = 11.sp) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = accent.copy(alpha = 0.22f),
                        selectedLabelColor = preset.textColor,
                        labelColor = preset.secondaryColor
                    )
                )
            }
        }

        LazyVerticalGrid(
            state = gridState,
            columns = GridCells.Adaptive(minSize = 156.dp),
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
            modifier = Modifier.fillMaxSize()
        ) {
            if (recentBooks.isNotEmpty() && query.isBlank()) {
                item(span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                    Column {
                        Text(
                            "RECENTLY PLAYED",
                            style = MaterialTheme.typography.labelSmall,
                            color = accent,
                            fontWeight = FontWeight.Bold
                        )
                        Spacer(Modifier.height(8.dp))
                        LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            items(recentBooks, key = { "rec_${it.id}" }) { book ->
                                RecentMiniCard(
                                    book = book,
                                    isCurrent = ctl.currentEntry?.id == book.id,
                                    progress = bookProgress(book, ctl.saved.books[book.id]),
                                    preset = preset,
                                    accent = accent,
                                    onClick = { onOpenBook(book) }
                                )
                            }
                        }
                        Spacer(Modifier.height(10.dp))
                        Text(
                            "ALL BOOKS",
                            style = MaterialTheme.typography.labelSmall,
                            color = preset.secondaryColor,
                            fontWeight = FontWeight.Bold
                        )
                    }
                }
            }

            items(filtered, key = { it.id }) { book ->
                BookGridCard(
                    book = book,
                    isCurrent = ctl.currentEntry?.id == book.id,
                    isLoadingMeta = ctl.scanning && !book.enriched && !book.hasMetadata(),
                    progress = bookProgress(book, ctl.saved.books[book.id]),
                    preset = preset,
                    accent = accent,
                    onAccent = onAccent,
                    onClick = { onOpenBook(book) },
                    onPlay = { onPlayBook(book) },
                    onEditTags = { onEditTags(book) },
                    onRemove = { ctl.removeBook(book.id) }
                )
            }
        }
    }
}

@Composable
private fun RecentMiniCard(
    book: AudioBookEntry,
    isCurrent: Boolean,
    progress: Float,
    preset: ThemePreset,
    accent: Color,
    onClick: () -> Unit
) {
    Column(
        modifier = Modifier
            .width(104.dp)
            .clickable(onClick = onClick)
    ) {
        Box(Modifier.size(104.dp)) {
            CoverArt(
                coverPath = book.coverPath,
                modifier = Modifier.fillMaxSize(),
                cornerDp = 12,
                surfaceColor = preset.surfaceColor,
                iconTint = preset.secondaryColor
            )
            if (progress > 0f) {
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(6.dp)
                        .height(3.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(Color.Black.copy(alpha = 0.45f))
                ) {
                    Box(
                        Modifier
                            .fillMaxHeight()
                            .fillMaxWidth(progress)
                            .background(accent)
                    )
                }
            }
        }
        Spacer(Modifier.height(4.dp))
        Text(
            book.title,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodySmall,
            fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
            color = if (isCurrent) accent else preset.textColor
        )
    }
}

@Composable
private fun BookGridCard(
    book: AudioBookEntry,
    isCurrent: Boolean,
    isLoadingMeta: Boolean = false,
    progress: Float,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onClick: () -> Unit,
    onPlay: () -> Unit,
    onEditTags: () -> Unit,
    onRemove: () -> Unit
) {
    var menuOpen by remember { mutableStateOf(false) }

    Surface(
        shape = RoundedCornerShape(16.dp),
        color = preset.surfaceColor,
        border = androidx.compose.foundation.BorderStroke(
            1.dp,
            if (isCurrent) accent.copy(alpha = 0.7f) else preset.borderColor
        ),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
    ) {
        Column(Modifier.padding(10.dp)) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .aspectRatio(1f)
            ) {
                CoverArt(
                    coverPath = book.coverPath,
                    modifier = Modifier.fillMaxSize(),
                    cornerDp = 12,
                    surfaceColor = preset.surfaceAltColor,
                    iconTint = preset.secondaryColor
                )
                if (isCurrent) {
                    Surface(
                        color = accent,
                        shape = RoundedCornerShape(9.dp),
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .padding(6.dp)
                    ) {
                        Text(
                            "Playing",
                            color = onAccent,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp)
                        )
                    }
                }
                if (progress > 0f) {
                    Box(
                        Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .padding(6.dp)
                            .height(4.dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(Color.Black.copy(alpha = 0.45f))
                    ) {
                        Box(
                            Modifier
                                .fillMaxHeight()
                                .fillMaxWidth(progress)
                                .background(accent)
                        )
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        book.title,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = preset.textColor
                    )
                    Text(
                        if (isLoadingMeta) "Loading metadata…" else book.effectiveAlbumArtist(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                        color = preset.secondaryColor
                    )
                }
                Box {
                    IconButton(onClick = { menuOpen = true }, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Default.MoreVert, "More", tint = preset.secondaryColor, modifier = Modifier.size(18.dp))
                    }
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                        DropdownMenuItem(
                            text = { Text("Open tracks") },
                            onClick = { menuOpen = false; onClick() },
                            leadingIcon = { Icon(Icons.AutoMirrored.Filled.QueueMusic, null) }
                        )
                        DropdownMenuItem(
                            text = { Text("Play") },
                            onClick = { menuOpen = false; onPlay() },
                            leadingIcon = { Icon(Icons.Default.PlayArrow, null) }
                        )
                        DropdownMenuItem(
                            text = { Text("Edit tags") },
                            onClick = { menuOpen = false; onEditTags() },
                            leadingIcon = { Icon(Icons.Default.Edit, null) }
                        )
                        DropdownMenuItem(
                            text = { Text("Remove from library") },
                            onClick = { menuOpen = false; onRemove() },
                            leadingIcon = { Icon(Icons.Default.DeleteOutline, null) }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ArtistsTabView(
    ctl: NarratorController,
    listState: LazyListState,
    query: String,
    artistMode: ArtistMode,
    onArtistModeChange: (ArtistMode) -> Unit,
    asc: Boolean,
    onToggleAsc: () -> Unit,
    selectedArtist: String?,
    onSelectArtist: (String?) -> Unit,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onOpenBook: (AudioBookEntry) -> Unit
) {
    val grouped = remember(ctl.library.toList(), query, artistMode, asc) {
        val map = linkedMapOf<String, MutableList<AudioBookEntry>>()
        for (book in filterBooks(ctl.library, query)) {
            val names = when (artistMode) {
                ArtistMode.AlbumArtists -> listOf(book.effectiveAlbumArtist())
                ArtistMode.SongArtists -> {
                    val s = book.tracks.mapNotNull { it.artist.takeIf(String::isNotBlank) }.distinct()
                    s.ifEmpty { listOf(book.effectiveAlbumArtist()) }
                }
                ArtistMode.AllArtists -> {
                    val s = (listOf(book.effectiveAlbumArtist()) + book.tracks.mapNotNull { it.artist.takeIf(String::isNotBlank) }).distinct()
                    s
                }
            }
            for (n in names) {
                map.getOrPut(n) { mutableListOf() }.add(book)
            }
        }
        val sortedKeys = if (asc) map.keys.sortedBy { it.lowercase() } else map.keys.sortedByDescending { it.lowercase() }
        sortedKeys.map { it to map[it]!!.toList() }
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            ArtistMode.entries.forEach { m ->
                FilterChip(
                    selected = m == artistMode,
                    onClick = { onArtistModeChange(m) },
                    label = { Text(m.label, maxLines = 1, fontSize = 11.sp) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = accent.copy(alpha = 0.22f),
                        selectedLabelColor = preset.textColor,
                        labelColor = preset.secondaryColor
                    )
                )
            }
            Spacer(Modifier.weight(1f))
            IconButton(onClick = onToggleAsc) {
                Icon(
                    if (asc) Icons.Default.ArrowUpward else Icons.Default.ArrowDownward,
                    "Sort direction",
                    tint = preset.textColor
                )
            }
        }

        if (selectedArtist != null) {
            val books = grouped.firstOrNull { it.first == selectedArtist }?.second ?: emptyList()
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                TextButton(onClick = { onSelectArtist(null) }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("All artists")
                }
                Spacer(Modifier.width(8.dp))
                Text(
                    selectedArtist,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    color = preset.textColor,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            BookListRows(books = books, ctl = ctl, preset = preset, accent = accent, onOpenBook = onOpenBook)
        } else {
            LazyColumn(state = listState, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(grouped, key = { it.first }) { (artist, list) ->
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = preset.surfaceColor,
                        border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelectArtist(artist) }
                    ) {
                        Row(
                            Modifier.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(Icons.Default.Person, null, tint = accent)
                            Spacer(Modifier.width(12.dp))
                            Text(
                                artist,
                                Modifier.weight(1f),
                                color = preset.textColor,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                "${list.size} book${if (list.size == 1) "" else "s"}",
                                style = MaterialTheme.typography.labelMedium,
                                color = preset.secondaryColor
                            )
                            Spacer(Modifier.width(4.dp))
                            Icon(Icons.Default.ChevronRight, null, tint = preset.secondaryColor)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun GenresTabView(
    ctl: NarratorController,
    listState: LazyListState,
    query: String,
    selectedGenre: String?,
    onSelectGenre: (String?) -> Unit,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onOpenBook: (AudioBookEntry) -> Unit
) {
    val grouped = remember(ctl.library.toList(), query) {
        filterBooks(ctl.library, query)
            .groupBy { it.effectiveGenre() }
            .entries
            .sortedBy { it.key.lowercase() }
            .map { it.key to it.value }
    }

    if (selectedGenre != null) {
        val books = grouped.firstOrNull { it.first == selectedGenre }?.second ?: emptyList()
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                TextButton(onClick = { onSelectGenre(null) }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("All genres")
                }
                Spacer(Modifier.width(8.dp))
                Text(selectedGenre, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = preset.textColor)
            }
            BookListRows(books = books, ctl = ctl, preset = preset, accent = accent, onOpenBook = onOpenBook)
        }
    } else {
        LazyColumn(state = listState, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(grouped, key = { it.first }) { (genre, list) ->
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = preset.surfaceColor,
                    border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onSelectGenre(genre) }
                ) {
                    Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Default.Category, null, tint = accent)
                        Spacer(Modifier.width(12.dp))
                        Text(genre, Modifier.weight(1f), color = preset.textColor, fontWeight = FontWeight.Medium)
                        Text("${list.size}", style = MaterialTheme.typography.labelMedium, color = preset.secondaryColor)
                        Spacer(Modifier.width(4.dp))
                        Icon(Icons.Default.ChevronRight, null, tint = preset.secondaryColor)
                    }
                }
            }
        }
    }
}

@Composable
private fun FoldersTabView(
    ctl: NarratorController,
    listState: LazyListState,
    selectedFolder: String?,
    onSelectFolder: (String?) -> Unit,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onPickFolder: () -> Unit,
    onPickFiles: () -> Unit,
    onOpenBook: (AudioBookEntry) -> Unit
) {
    val grouped = remember(ctl.library.toList()) {
        ctl.library.groupBy { it.folderPath.ifBlank { "Root" } }
            .entries
            .sortedBy { it.key.lowercase() }
            .map { it.key to it.value }
    }

    if (selectedFolder != null) {
        val books = grouped.firstOrNull { it.first == selectedFolder }?.second ?: emptyList()
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                TextButton(onClick = { onSelectFolder(null) }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Folders")
                }
                Spacer(Modifier.width(8.dp))
                Text(
                    selectedFolder,
                    style = MaterialTheme.typography.titleSmall,
                    color = preset.textColor,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            BookListRows(books = books, ctl = ctl, preset = preset, accent = accent, onOpenBook = onOpenBook)
        }
    } else {
        LazyColumn(state = listState, contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    item {
                        Button(
                            onClick = onPickFolder,
                            colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = onAccent)
                        ) {
                            Icon(Icons.Default.CreateNewFolder, null, Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Add folder")
                        }
                    }
                    item {
                        OutlinedButton(onClick = onPickFiles) {
                            Icon(Icons.Default.CloudQueue, null, Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Cloud files")
                        }
                    }
                    item {
                        OutlinedButton(onClick = { ctl.rescanLibrary() }, enabled = !ctl.scanning) {
                            Icon(Icons.Default.Refresh, null, Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Rescan")
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
            items(grouped, key = { it.first }) { (folder, list) ->
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = preset.surfaceColor,
                    border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onSelectFolder(folder) }
                ) {
                    Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Default.Folder, null, tint = accent)
                        Spacer(Modifier.width(12.dp))
                        Text(
                            folder,
                            Modifier.weight(1f),
                            color = preset.textColor,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text("${list.size}", style = MaterialTheme.typography.labelMedium, color = preset.secondaryColor)
                        Spacer(Modifier.width(4.dp))
                        Icon(Icons.Default.ChevronRight, null, tint = preset.secondaryColor)
                    }
                }
            }
        }
    }
}

@Composable
private fun AlbumDetailView(
    book: AudioBookEntry,
    ctl: NarratorController,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onBack: () -> Unit,
    onEditTags: (TagEditScope) -> Unit
) {
    val isCurrentBook = ctl.currentEntry?.id == book.id
    val bookState = if (isCurrentBook) ctl.currentBookState else (ctl.saved.books[book.id] ?: BookState())
    val prog = bookProgress(book, if (isCurrentBook) ctl.currentBookState else ctl.saved.books[book.id])
    val totalSecs = book.totalSecs().toLong()
    val hasProgress = prog > 0f || bookState.index > 0 || bookState.secs > 0L

    Column(Modifier.fillMaxSize()) {
        // Back bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            TextButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, null, Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text("Back")
            }
            Spacer(Modifier.weight(1f))
            IconButton(onClick = { onEditTags(TagEditScope.Album(book.id)) }) {
                Icon(Icons.Default.Edit, "Edit album tags", tint = preset.textColor)
            }
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            // Album header card
            item {
                Surface(
                    shape = RoundedCornerShape(18.dp),
                    color = preset.surfaceColor,
                    border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(Modifier.padding(14.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            CoverArt(
                                coverPath = book.coverPath,
                                modifier = Modifier.size(100.dp),
                                cornerDp = 14,
                                surfaceColor = preset.surfaceAltColor,
                                iconTint = preset.secondaryColor
                            )
                            Spacer(Modifier.width(14.dp))
                            Column(Modifier.weight(1f)) {
                                Text(
                                    book.title,
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold,
                                    color = preset.textColor,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis
                                )
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    if (ctl.scanning && !book.enriched && !book.hasMetadata()) {
                                        "Loading metadata…"
                                    } else {
                                        book.effectiveAlbumArtist()
                                    },
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = preset.secondaryColor,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                                val metaParts = buildList {
                                    if (book.genre.isNotBlank()) add(book.genre)
                                    book.year?.let { add(it.toString()) }
                                }
                                if (metaParts.isNotEmpty()) {
                                    Text(
                                        metaParts.joinToString(" · "),
                                        style = MaterialTheme.typography.labelSmall,
                                        color = preset.secondaryColor,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                }
                                Spacer(Modifier.height(4.dp))
                                val summary = buildString {
                                    append("${book.tracks.size} track${if (book.tracks.size == 1) "" else "s"}")
                                    if (totalSecs > 0L) append(" · ${formatClock(totalSecs)}")
                                }
                                Text(
                                    summary,
                                    style = MaterialTheme.typography.labelMedium,
                                    color = accent
                                )
                            }
                        }

                        if (prog > 0f) {
                            Spacer(Modifier.height(10.dp))
                            LinearProgressIndicator(
                                progress = { prog },
                                color = accent,
                                trackColor = preset.borderColor,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(2.dp))
                            )
                        }

                        Spacer(Modifier.height(12.dp))
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            Button(
                                onClick = {
                                    if (isCurrentBook) {
                                        ctl.togglePlayPause()
                                    } else {
                                        ctl.openBook(book, autoplay = true)
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = accent,
                                    contentColor = onAccent
                                ),
                                shape = RoundedCornerShape(12.dp),
                                modifier = Modifier.weight(1f)
                            ) {
                                Icon(
                                    if (isCurrentBook && ctl.isPlaying) Icons.Default.Pause else Icons.Default.PlayArrow,
                                    contentDescription = null,
                                    modifier = Modifier.size(20.dp)
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    when {
                                        isCurrentBook && ctl.isPlaying -> "Pause"
                                        hasProgress -> "Resume"
                                        else -> "Play"
                                    },
                                    fontWeight = FontWeight.SemiBold
                                )
                            }
                            if (hasProgress) {
                                OutlinedButton(
                                    onClick = { ctl.openBookAtTrack(book, 0, 0L, autoplay = true) },
                                    shape = RoundedCornerShape(12.dp)
                                ) {
                                    Icon(Icons.Default.Replay, null, Modifier.size(18.dp))
                                    Spacer(Modifier.width(6.dp))
                                    Text("Start")
                                }
                            }
                        }
                    }
                }
            }

            item {
                Spacer(Modifier.height(4.dp))
                Text(
                    "TRACKS (${book.tracks.size})",
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = FontWeight.Bold,
                    color = preset.secondaryColor,
                    modifier = Modifier.padding(horizontal = 4.dp)
                )
            }

            itemsIndexed(book.tracks) { idx, track ->
                val isCurrentTrack = isCurrentBook && idx == ctl.currentBookState.index
                val isTrackPlaying = isCurrentTrack && ctl.isPlaying
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = if (isCurrentTrack) accent.copy(alpha = 0.16f) else preset.surfaceColor,
                    border = androidx.compose.foundation.BorderStroke(
                        1.dp,
                        if (isCurrentTrack) accent.copy(alpha = 0.65f) else preset.borderColor
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            ctl.openBookAtTrack(book, idx, 0L, autoplay = true)
                        }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(
                            modifier = Modifier.width(30.dp),
                            contentAlignment = Alignment.CenterStart
                        ) {
                            if (isTrackPlaying) {
                                Icon(
                                    Icons.Default.GraphicEq,
                                    contentDescription = "Playing",
                                    tint = accent,
                                    modifier = Modifier.size(18.dp)
                                )
                            } else {
                                Text(
                                    "${track.trackNum ?: (idx + 1)}",
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = if (isCurrentTrack) FontWeight.Bold else FontWeight.Normal,
                                    color = if (isCurrentTrack) accent else preset.secondaryColor
                                )
                            }
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                track.title,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                style = MaterialTheme.typography.bodyMedium,
                                fontWeight = if (isCurrentTrack) FontWeight.Bold else FontWeight.Medium,
                                color = if (isCurrentTrack) accent else preset.textColor
                            )
                            val showArtist = track.artist.isNotBlank() && track.artist != book.effectiveAlbumArtist()
                            if (showArtist) {
                                Text(
                                    track.artist,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = preset.secondaryColor
                                )
                            }
                        }
                        if (track.durSecs > 0f) {
                            Spacer(Modifier.width(8.dp))
                            Text(
                                formatClock(track.durSecs.toLong()),
                                style = MaterialTheme.typography.labelSmall,
                                color = preset.secondaryColor
                            )
                        }
                        IconButton(
                            onClick = {
                                val isChap = book.tracks.count { it.uriString == track.uriString } > 1
                                onEditTags(TagEditScope.Track(book.id, idx, isChap))
                            },
                            modifier = Modifier.size(32.dp)
                        ) {
                            Icon(
                                Icons.Default.Edit,
                                contentDescription = "Edit track tags",
                                tint = preset.secondaryColor,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                    }
                }
            }

            item { Spacer(Modifier.height(12.dp)) }
        }
    }
}

@Composable
private fun BookListRows(
    books: List<AudioBookEntry>,
    ctl: NarratorController,
    preset: ThemePreset,
    accent: Color,
    onOpenBook: (AudioBookEntry) -> Unit
) {
    LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        items(books, key = { it.id }) { book ->
            val isCur = ctl.currentEntry?.id == book.id
            val prog = bookProgress(book, ctl.saved.books[book.id])
            Surface(
                shape = RoundedCornerShape(14.dp),
                color = preset.surfaceColor,
                border = androidx.compose.foundation.BorderStroke(1.dp, if (isCur) accent else preset.borderColor),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable { onOpenBook(book) }
            ) {
                Row(Modifier.padding(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    CoverArt(
                        coverPath = book.coverPath,
                        modifier = Modifier.size(56.dp),
                        cornerDp = 10,
                        surfaceColor = preset.surfaceAltColor,
                        iconTint = preset.secondaryColor
                    )
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            book.title,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            fontWeight = FontWeight.SemiBold,
                            color = if (isCur) accent else preset.textColor
                        )
                        Text(
                            "${book.effectiveAlbumArtist()} · ${book.tracks.size} part${if (book.tracks.size == 1) "" else "s"}",
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = MaterialTheme.typography.bodySmall,
                            color = preset.secondaryColor
                        )
                        if (prog > 0f) {
                            Spacer(Modifier.height(4.dp))
                            LinearProgressIndicator(
                                progress = { prog },
                                color = accent,
                                trackColor = preset.borderColor,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(3.dp)
                                    .clip(RoundedCornerShape(2.dp))
                            )
                        }
                    }
                    if (isCur && ctl.isPlaying) {
                        Icon(Icons.Default.GraphicEq, "Playing", tint = accent)
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsTabView(
    ctl: NarratorController,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onPickFolder: () -> Unit,
    onPickFiles: () -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        // Theme presets
        Surface(
            shape = RoundedCornerShape(16.dp),
            color = preset.surfaceColor,
            border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor)
        ) {
            Column(Modifier.padding(16.dp)) {
                Text("Theme", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = preset.textColor)
                Spacer(Modifier.height(10.dp))
                ThemePreset.entries.chunked(2).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        row.forEach { p ->
                            val sel = p == ctl.saved.theme
                            Surface(
                                shape = RoundedCornerShape(12.dp),
                                color = p.baseColor,
                                border = androidx.compose.foundation.BorderStroke(
                                    if (sel) 2.dp else 1.dp,
                                    if (sel) accent else preset.borderColor
                                ),
                                modifier = Modifier
                                    .weight(1f)
                                    .clickable { ctl.setThemePreset(p) }
                            ) {
                                Row(
                                    Modifier.padding(horizontal = 12.dp, vertical = 12.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Box(
                                        Modifier
                                            .size(14.dp)
                                            .clip(CircleShape)
                                            .background(rgbToColor(p.defaultAccentRgb))
                                    )
                                    Spacer(Modifier.width(8.dp))
                                    Text(
                                        p.label,
                                        color = p.textColor,
                                        style = MaterialTheme.typography.labelMedium,
                                        fontWeight = if (sel) FontWeight.Bold else FontWeight.Medium,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                }
                            }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                }

                Spacer(Modifier.height(6.dp))
                Text("Accent color", style = MaterialTheme.typography.labelLarge, color = preset.textColor)
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    ACCENT_SWATCHES.forEach { swatch ->
                        val c = rgbToColor(swatch.rgb)
                        val sel = !ctl.saved.autoAccent && ctl.saved.accentRgb == swatch.rgb
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .background(c)
                                .border(
                                    width = if (sel) 3.dp else 1.dp,
                                    color = if (sel) preset.textColor else preset.borderColor,
                                    shape = CircleShape
                                )
                                .clickable { ctl.setAccentRgb(swatch.rgb) }
                        )
                    }
                }
                Spacer(Modifier.height(10.dp))
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Match book cover", color = preset.textColor, style = MaterialTheme.typography.bodyMedium)
                        Text("Use the current cover's dominant color", color = preset.secondaryColor, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(
                        checked = ctl.saved.autoAccent,
                        onCheckedChange = { ctl.setAutoAccent(it) }
                    )
                }
            }
        }

        // Library folders
        Surface(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            color = preset.surfaceColor,
            border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor)
        ) {
            Column(Modifier.padding(16.dp)) {
                Text("Library folders", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = preset.textColor)
                Spacer(Modifier.height(8.dp))
                if (ctl.saved.roots.isEmpty()) {
                    Text("No audiobook folders added yet.", color = preset.secondaryColor, style = MaterialTheme.typography.bodySmall)
                } else {
                    ctl.saved.roots.forEachIndexed { idx, root ->
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(Icons.Default.Folder, null, tint = accent, modifier = Modifier.size(20.dp))
                            Spacer(Modifier.width(10.dp))
                            Text(root.name, Modifier.weight(1f), color = preset.textColor, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            IconButton(onClick = { ctl.removeRootFolder(idx) }) {
                                Icon(Icons.Default.DeleteOutline, "Remove folder", tint = preset.secondaryColor)
                            }
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    item {
                        Button(
                            onClick = onPickFolder,
                            colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = onAccent)
                        ) {
                            Text("Add folder")
                        }
                    }
                    item {
                        OutlinedButton(onClick = onPickFiles) {
                            Text("Cloud files")
                        }
                    }
                    item {
                        OutlinedButton(onClick = { ctl.rescanLibrary() }, enabled = !ctl.scanning) {
                            Text(if (ctl.scanning) "Scanning..." else "Rescan")
                        }
                    }
                }
            }
        }

        // About
        Surface(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            color = preset.surfaceColor,
            border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor)
        ) {
            Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                Image(
                    painter = painterResource(R.drawable.narrator_logo),
                    contentDescription = "Narrator logo",
                    modifier = Modifier
                        .size(44.dp)
                        .clip(RoundedCornerShape(11.dp))
                )
                Spacer(Modifier.width(12.dp))
                Column {
                    Text("Narrator 0.7.7", fontWeight = FontWeight.Bold, color = preset.textColor)
                    Text("Themes, Library, Fast Folder Scan, Cloud Audio Files, Chapters, Bookmarks, Sleep Timer, 10-Band EQ, 16-Variant 3D Mesh Visualizer & Tag Editor", style = MaterialTheme.typography.bodySmall, color = preset.secondaryColor)
                }
            }
        }
    }
}

@Composable
private fun MiniPlayerBar(
    entry: AudioBookEntry,
    state: BookState,
    isPlaying: Boolean,
    posMs: Long,
    durMs: Long,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onExpand: () -> Unit,
    onTogglePlay: () -> Unit,
    onBack10: () -> Unit,
    onForward30: () -> Unit
) {
    val trackTitle = entry.tracks.getOrNull(state.index)?.title ?: entry.title
    val frac = if (durMs > 0L) (posMs.toFloat() / durMs.toFloat()).coerceIn(0f, 1f) else 0f

    Surface(
        color = preset.surfaceAltColor.copy(alpha = 0.96f),
        border = androidx.compose.foundation.BorderStroke(1.dp, preset.borderColor),
        shape = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onExpand)
    ) {
        Column(Modifier.navigationBarsPadding()) {
            LinearProgressIndicator(
                progress = { frac },
                color = accent,
                trackColor = preset.borderColor,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(3.dp)
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                CoverArt(
                    coverPath = entry.coverPath,
                    modifier = Modifier.size(46.dp),
                    cornerDp = 10,
                    surfaceColor = preset.surfaceColor,
                    iconTint = preset.secondaryColor
                )
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        entry.title,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = preset.textColor
                    )
                    Text(
                        "$trackTitle · ${formatClock(posMs / 1000L)}",
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodySmall,
                        color = preset.secondaryColor
                    )
                }
                IconButton(onClick = onBack10) {
                    Icon(Icons.Default.Replay10, "Back 10s", tint = preset.textColor)
                }
                FilledIconButton(
                    onClick = onTogglePlay,
                    colors = IconButtonDefaults.filledIconButtonColors(containerColor = accent, contentColor = onAccent)
                ) {
                    Icon(if (isPlaying) Icons.Default.Pause else Icons.Default.PlayArrow, if (isPlaying) "Pause" else "Play")
                }
                IconButton(onClick = onForward30) {
                    Icon(Icons.Default.Forward30, "Forward 30s", tint = preset.textColor)
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FullPlayerSheet(
    ctl: NarratorController,
    entry: AudioBookEntry,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onOpenEq: () -> Unit,
    onEditTags: (TagEditScope) -> Unit,
    onDismiss: () -> Unit
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var sheetTab by remember { mutableIntStateOf(0) } // 0 = Chapters/Queue, 1 = Bookmarks
    var sleepDialogOpen by remember { mutableStateOf(false) }
    var bookmarkDialogOpen by remember { mutableStateOf(false) }
    var bookmarkNote by remember { mutableStateOf("") }
    var scrubbingPos by remember { mutableStateOf<Float?>(null) }

    val state = ctl.currentBookState
    val trackTitle = entry.tracks.getOrNull(state.index)?.title ?: entry.title
    val speed = ctl.effectiveSpeed()

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = preset.baseColor,
        contentColor = preset.textColor
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight(0.92f)
                .padding(horizontal = 20.dp)
        ) {
            // Book header + cover
            Row(verticalAlignment = Alignment.CenterVertically) {
                CoverArt(
                    coverPath = entry.coverPath,
                    modifier = Modifier.size(72.dp),
                    cornerDp = 14,
                    surfaceColor = preset.surfaceColor,
                    iconTint = preset.secondaryColor
                )
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(entry.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = preset.textColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(entry.effectiveAlbumArtist(), style = MaterialTheme.typography.bodySmall, color = preset.secondaryColor, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.height(2.dp))
                    Text(trackTitle, style = MaterialTheme.typography.labelMedium, color = accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                IconButton(onClick = { onEditTags(TagEditScope.Album(entry.id)) }) {
                    Icon(Icons.Default.Edit, "Edit album tags", tint = preset.secondaryColor)
                }
            }

            Spacer(Modifier.height(14.dp))

            // Scrubber
            val maxDur = ctl.durMs.coerceAtLeast(1L).toFloat()
            val sliderVal = (scrubbingPos ?: ctl.posMs.toFloat()).coerceIn(0f, maxDur)
            Slider(
                value = sliderVal,
                onValueChange = { scrubbingPos = it },
                onValueChangeFinished = {
                    scrubbingPos?.let { ctl.seekToMs(it.toLong()) }
                    scrubbingPos = null
                },
                valueRange = 0f..maxDur,
                colors = SliderDefaults.colors(thumbColor = accent, activeTrackColor = accent)
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(formatClock((sliderVal / 1000f).toLong()), style = MaterialTheme.typography.labelSmall, color = preset.secondaryColor)
                val remSecs = ((ctl.durMs - sliderVal.toLong()).coerceAtLeast(0L)) / 1000L
                Text("-${formatClock(remSecs)}", style = MaterialTheme.typography.labelSmall, color = preset.secondaryColor)
            }

            Spacer(Modifier.height(6.dp))

            // Transport controls
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(onClick = { ctl.prevTrack() }) {
                    Icon(Icons.Default.SkipPrevious, "Previous", tint = preset.textColor, modifier = Modifier.size(28.dp))
                }
                IconButton(onClick = { ctl.skipSecs(-10) }) {
                    Icon(Icons.Default.Replay10, "Back 10s", tint = preset.textColor, modifier = Modifier.size(30.dp))
                }
                FilledIconButton(
                    onClick = { ctl.togglePlayPause() },
                    colors = IconButtonDefaults.filledIconButtonColors(containerColor = accent, contentColor = onAccent),
                    modifier = Modifier.size(58.dp)
                ) {
                    Icon(
                        if (ctl.isPlaying) Icons.Default.Pause else Icons.Default.PlayArrow,
                        if (ctl.isPlaying) "Pause" else "Play",
                        modifier = Modifier.size(32.dp)
                    )
                }
                IconButton(onClick = { ctl.skipSecs(30) }) {
                    Icon(Icons.Default.Forward30, "Forward 30s", tint = preset.textColor, modifier = Modifier.size(30.dp))
                }
                IconButton(onClick = { ctl.nextTrack() }) {
                    Icon(Icons.Default.SkipNext, "Next", tint = preset.textColor, modifier = Modifier.size(28.dp))
                }
            }

            Spacer(Modifier.height(10.dp))

            // Speed, Sleep Timer, Bookmark, EQ row
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)
            ) {
                val nextSpeed = PLAYBACK_SPEEDS.firstOrNull { it > speed + 0.01f } ?: PLAYBACK_SPEEDS.first()
                AssistChip(
                    onClick = { ctl.setSpeed(nextSpeed) },
                    label = { Text("${"%.2g".format(speed)}×") },
                    leadingIcon = { Icon(Icons.Default.Speed, null, Modifier.size(16.dp)) }
                )
                val sleepLabel = when {
                    ctl.sleepEndOfChapter -> "End ch."
                    ctl.sleepRemainingSecs > 0L -> formatClock(ctl.sleepRemainingSecs)
                    else -> "Sleep"
                }
                AssistChip(
                    onClick = { sleepDialogOpen = true },
                    label = { Text(sleepLabel) },
                    leadingIcon = { Icon(Icons.Default.Bedtime, null, Modifier.size(16.dp)) }
                )
                AssistChip(
                    onClick = { bookmarkNote = ""; bookmarkDialogOpen = true },
                    label = { Text("Save") },
                    leadingIcon = { Icon(Icons.Default.BookmarkAdd, null, Modifier.size(16.dp)) }
                )
                AssistChip(
                    onClick = onOpenEq,
                    label = { Text(if (ctl.saved.eq.enabled) "EQ On" else "EQ") },
                    leadingIcon = { Icon(Icons.Default.Equalizer, null, Modifier.size(16.dp)) }
                )
            }

            Spacer(Modifier.height(10.dp))

            // Chapters vs Bookmarks tabs
            TabRow(
                selectedTabIndex = sheetTab,
                containerColor = Color.Transparent,
                contentColor = accent
            ) {
                Tab(selected = sheetTab == 0, onClick = { sheetTab = 0 }, text = { Text("Chapters (${entry.tracks.size})") })
                Tab(selected = sheetTab == 1, onClick = { sheetTab = 1 }, text = { Text("Bookmarks (${state.bookmarks.size})") })
            }

            if (sheetTab == 0) {
                LazyColumn(
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(vertical = 8.dp)
                ) {
                    itemsIndexed(entry.tracks) { idx, track ->
                        val active = idx == state.index
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (active) accent.copy(alpha = 0.16f) else Color.Transparent)
                                .clickable { ctl.playTrack(idx, 0L, true) }
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                "${idx + 1}.",
                                style = MaterialTheme.typography.labelMedium,
                                color = if (active) accent else preset.secondaryColor,
                                modifier = Modifier.width(34.dp)
                            )
                            Text(
                                track.title,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                                color = if (active) accent else preset.textColor
                            )
                            if (track.durSecs > 0f) {
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    formatClock(track.durSecs.toLong()),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = preset.secondaryColor
                                )
                            }
                            IconButton(
                                onClick = {
                                    val isChap = entry.tracks.count { it.uriString == track.uriString } > 1
                                    onEditTags(TagEditScope.Track(entry.id, idx, isChap))
                                },
                                modifier = Modifier.size(32.dp)
                            ) {
                                Icon(Icons.Default.Edit, "Edit track tags", tint = preset.secondaryColor, modifier = Modifier.size(16.dp))
                            }
                        }
                    }
                }
            } else {
                if (state.bookmarks.isEmpty()) {
                    Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        Text("No bookmarks yet. Tap Bookmark above to save this spot.", color = preset.secondaryColor, style = MaterialTheme.typography.bodySmall)
                    }
                } else {
                    LazyColumn(
                        modifier = Modifier.weight(1f),
                        contentPadding = PaddingValues(vertical = 8.dp)
                    ) {
                        itemsIndexed(state.bookmarks) { idx, bm ->
                            val chTitle = entry.tracks.getOrNull(bm.fileIndex)?.title ?: "Part ${bm.fileIndex + 1}"
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable { ctl.jumpToBookmark(bm) }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Icon(Icons.Default.Bookmark, null, tint = accent, modifier = Modifier.size(20.dp))
                                Spacer(Modifier.width(10.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(bm.note, fontWeight = FontWeight.Medium, color = preset.textColor, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text("$chTitle · ${formatClock(bm.secs)}", style = MaterialTheme.typography.bodySmall, color = preset.secondaryColor)
                                }
                                IconButton(onClick = { ctl.removeBookmark(idx) }) {
                                    Icon(Icons.Default.DeleteOutline, "Delete", tint = preset.secondaryColor)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (sleepDialogOpen) {
        AlertDialog(
            onDismissRequest = { sleepDialogOpen = false },
            title = { Text("Sleep timer") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    listOf(5L, 10L, 15L, 30L, 45L, 60L).forEach { mins ->
                        TextButton(
                            onClick = { ctl.setSleepMinutes(mins); sleepDialogOpen = false },
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("$mins minutes", modifier = Modifier.fillMaxWidth())
                        }
                    }
                    TextButton(
                        onClick = { ctl.setSleepAtEndOfChapter(); sleepDialogOpen = false },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("End of current chapter", modifier = Modifier.fillMaxWidth())
                    }
                    if (ctl.sleepRemainingSecs > 0L || ctl.sleepEndOfChapter) {
                        TextButton(
                            onClick = { ctl.clearSleepTimer(); sleepDialogOpen = false },
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("Turn off timer", color = MaterialTheme.colorScheme.error, modifier = Modifier.fillMaxWidth())
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { sleepDialogOpen = false }) { Text("Close") }
            }
        )
    }

    if (bookmarkDialogOpen) {
        AlertDialog(
            onDismissRequest = { bookmarkDialogOpen = false },
            title = { Text("Add bookmark") },
            text = {
                OutlinedTextField(
                    value = bookmarkNote,
                    onValueChange = { bookmarkNote = it },
                    label = { Text("Note (optional)") },
                    singleLine = true,
                    placeholder = { Text(trackTitle) }
                )
            },
            confirmButton = {
                Button(onClick = {
                    ctl.addBookmark(bookmarkNote)
                    bookmarkDialogOpen = false
                }) {
                    Text("Save")
                }
            },
            dismissButton = {
                TextButton(onClick = { bookmarkDialogOpen = false }) { Text("Cancel") }
            }
        )
    }
}
