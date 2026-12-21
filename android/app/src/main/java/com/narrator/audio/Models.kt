package com.narrator.audio

import androidx.compose.ui.graphics.Color

enum class ThemePreset(
    val label: String,
    val isDark: Boolean,
    val isAmoled: Boolean,
    val defaultAccentRgb: Triple<Int, Int, Int>,
    val baseColor: Color,
    val baseToColor: Color,
    val surfaceColor: Color,
    val surfaceAltColor: Color,
    val textColor: Color,
    val secondaryColor: Color,
    val borderColor: Color,
    val wallpaperStrength: Float
) {
    SlateNight(
        label = "Slate Night",
        isDark = true,
        isAmoled = false,
        defaultAccentRgb = Triple(129, 140, 248),
        baseColor = Color(15, 23, 42),
        baseToColor = Color(30, 41, 59),
        surfaceColor = Color(26, 35, 56, 224),
        surfaceAltColor = Color(36, 48, 74, 230),
        textColor = Color(241, 245, 249),
        secondaryColor = Color(163, 177, 198),
        borderColor = Color(255, 255, 255, 34),
        wallpaperStrength = 0.30f
    ),
    AmoledObsidian(
        label = "AMOLED Obsidian",
        isDark = true,
        isAmoled = true,
        defaultAccentRgb = Triple(232, 168, 73),
        baseColor = Color.Black,
        baseToColor = Color.Black,
        surfaceColor = Color(14, 14, 18, 245),
        surfaceAltColor = Color(24, 24, 30, 250),
        textColor = Color(244, 244, 248),
        secondaryColor = Color(165, 165, 176),
        borderColor = Color(255, 255, 255, 38),
        wallpaperStrength = 0.0f
    ),
    WarmPaper(
        label = "Warm Paper",
        isDark = false,
        isAmoled = false,
        defaultAccentRgb = Triple(196, 93, 62),
        baseColor = Color(245, 241, 232),
        baseToColor = Color(232, 224, 208),
        surfaceColor = Color(253, 250, 244, 225),
        surfaceAltColor = Color(239, 232, 218, 235),
        textColor = Color(28, 25, 23),
        secondaryColor = Color(102, 92, 82),
        borderColor = Color(28, 25, 23, 28),
        wallpaperStrength = 0.22f
    ),
    CrispFrost(
        label = "Crisp Frost",
        isDark = false,
        isAmoled = false,
        defaultAccentRgb = Triple(59, 110, 245),
        baseColor = Color(241, 244, 249),
        baseToColor = Color(222, 230, 244),
        surfaceColor = Color(255, 255, 255, 220),
        surfaceAltColor = Color(235, 241, 250, 235),
        textColor = Color(20, 24, 34),
        secondaryColor = Color(92, 102, 122),
        borderColor = Color(20, 24, 34, 26),
        wallpaperStrength = 0.20f
    );

    companion object {
        fun fromName(name: String?): ThemePreset =
            entries.firstOrNull { it.name == name } ?: SlateNight
    }
}

data class AccentSwatch(val name: String, val rgb: Triple<Int, Int, Int>)

val ACCENT_SWATCHES = listOf(
    AccentSwatch("Warm Gold", Triple(232, 168, 73)),
    AccentSwatch("Cobalt", Triple(79, 125, 243)),
    AccentSwatch("Emerald", Triple(52, 179, 126)),
    AccentSwatch("Rose", Triple(224, 90, 109)),
    AccentSwatch("Lavender", Triple(155, 123, 247))
)

enum class LibraryTab(val label: String) {
    Albums("Albums"),
    Artists("Artists"),
    Genres("Genres"),
    Folders("Folders"),
    Visualizer("3D Viz"),
    Settings("Settings")
}

enum class SortMode(val label: String) {
    ByArtist("By album artist"),
    ByTitle("By title"),
    ByYear("By year")
}

enum class ArtistMode(val label: String) {
    AlbumArtists("Album artists"),
    SongArtists("Song artists"),
    AllArtists("All artists")
}

val PLAYBACK_SPEEDS = listOf(0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f)

data class AudioTrack(
    val uriString: String,
    val title: String,
    val artist: String = "",
    val genre: String = "",
    val durSecs: Float = 0f,
    val startSecs: Float = 0f,
    val folderPath: String = "",
    val fileName: String = "",
    val trackNum: Int? = null,
    val discNum: Int? = null,
    val composer: String = "",
    val comment: String = ""
)

sealed class TagEditScope {
    data class Album(val entryId: String) : TagEditScope()
    data class Track(val entryId: String, val trackIndex: Int, val isChaptered: Boolean) : TagEditScope()
}

sealed class CoverAction {
    data object Unchanged : CoverAction()
    data class Replace(val bytes: ByteArray) : CoverAction()
    data object Remove : CoverAction()
}

data class TagSaveRequest(
    val scope: TagEditScope,
    val title: String,
    val artist: String,
    val album: String,
    val albumArtist: String,
    val genre: String,
    val year: Int?,
    val trackNum: Int?,
    val discNum: Int?,
    val composer: String,
    val comment: String,
    val numberTracksSeq: Boolean,
    val coverAction: CoverAction
)

data class AudioBookEntry(
    val id: String,
    val title: String,
    val author: String = "",
    val albumArtist: String = "",
    val genre: String = "",
    val year: Int? = null,
    val rootUriString: String = "",
    val folderPath: String = "",
    val tracks: List<AudioTrack> = emptyList(),
    val coverPath: String? = null,
    val backdropPath: String? = null,
    val dominantRgb: Triple<Int, Int, Int>? = null,
    val enriched: Boolean = false
) {
    fun hasMetadata(): Boolean =
        author.isNotBlank() || albumArtist.isNotBlank() || genre.isNotBlank() ||
            coverPath != null || tracks.any { it.durSecs > 0f }
    fun effectiveAlbumArtist(): String = when {
        albumArtist.isNotBlank() -> albumArtist
        author.isNotBlank() -> author
        else -> "Unknown artist"
    }

    fun effectiveGenre(): String = genre.ifBlank { "Unknown genre" }

    fun totalSecs(): Float = tracks.sumOf { it.durSecs.toDouble() }.toFloat()
}

data class Bookmark(
    val fileIndex: Int,
    val secs: Long,
    val note: String
)

data class BookState(
    val index: Int = 0,
    val secs: Long = 0L,
    val speed: Float? = null,
    val bookmarks: List<Bookmark> = emptyList()
)

data class RootFolder(
    val uriString: String,
    val name: String
)

data class SavedState(
    val lastBookId: String? = null,
    val speed: Float = 1.0f,
    val volume: Float = 1.0f,
    val theme: ThemePreset = ThemePreset.SlateNight,
    val accentRgb: Triple<Int, Int, Int> = ThemePreset.SlateNight.defaultAccentRgb,
    val autoAccent: Boolean = false,
    val roots: List<RootFolder> = emptyList(),
    val recent: List<String> = emptyList(),
    val books: Map<String, BookState> = emptyMap(),
    val eq: EqConfig = EqConfig()
)

fun formatClock(totalSeconds: Long): String {
    val s = totalSeconds.coerceAtLeast(0L)
    val h = s / 3600
    val m = (s % 3600) / 60
    val sec = s % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, sec) else "%d:%02d".format(m, sec)
}

fun bookProgress(entry: AudioBookEntry, state: BookState?): Float {
    val st = state ?: return 0f
    val total = entry.totalSecs()
    if (total <= 0f || entry.tracks.isEmpty()) return 0f
    val idx = st.index.coerceIn(0, entry.tracks.lastIndex)
    var elapsed = 0f
    for (i in 0 until idx) {
        elapsed += entry.tracks[i].durSecs
    }
    elapsed += st.secs.toFloat().coerceAtMost(entry.tracks[idx].durSecs)
    return (elapsed / total).coerceIn(0f, 1f)
}
