package com.narrator.audio

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

object StateStore {
    private const val STATE_FILE = "state.json"
    private const val LIBRARY_FILE = "library.json"

    private fun writeAtomic(file: File, content: String) {
        val tmp = File(file.parentFile, "${file.name}.tmp")
        tmp.writeText(content, Charsets.UTF_8)
        if (!tmp.renameTo(file)) {
            file.writeText(content, Charsets.UTF_8)
            tmp.delete()
        }
    }

    fun loadState(context: Context): SavedState {
        val file = File(context.filesDir, STATE_FILE)
        if (!file.exists()) return SavedState()
        return runCatching {
            val obj = JSONObject(file.readText(Charsets.UTF_8))
            val theme = ThemePreset.fromName(obj.optString("theme"))
            val accArr = obj.optJSONArray("accentRgb")
            val accent = if (accArr != null && accArr.length() == 3) {
                Triple(accArr.getInt(0), accArr.getInt(1), accArr.getInt(2))
            } else {
                theme.defaultAccentRgb
            }
            val roots = mutableListOf<RootFolder>()
            val rootsArr = obj.optJSONArray("roots")
            if (rootsArr != null) {
                for (i in 0 until rootsArr.length()) {
                    val r = rootsArr.getJSONObject(i)
                    roots.add(RootFolder(r.getString("uri"), r.optString("name", "Folder")))
                }
            }
            val recent = mutableListOf<String>()
            val recArr = obj.optJSONArray("recent")
            if (recArr != null) {
                for (i in 0 until recArr.length()) recent.add(recArr.getString(i))
            }
            val books = mutableMapOf<String, BookState>()
            val booksObj = obj.optJSONObject("books")
            if (booksObj != null) {
                val keys = booksObj.keys()
                while (keys.hasNext()) {
                    val id = keys.next()
                    val b = booksObj.getJSONObject(id)
                    val bms = mutableListOf<Bookmark>()
                    val bmArr = b.optJSONArray("bookmarks")
                    if (bmArr != null) {
                        for (i in 0 until bmArr.length()) {
                            val bm = bmArr.getJSONObject(i)
                            bms.add(
                                Bookmark(
                                    bm.optInt("fileIndex", 0),
                                    bm.optLong("secs", 0L),
                                    bm.optString("note", "")
                                )
                            )
                        }
                    }
                    books[id] = BookState(
                        index = b.optInt("index", 0),
                        secs = b.optLong("secs", 0L),
                        speed = if (b.has("speed") && !b.isNull("speed")) b.getDouble("speed").toFloat() else null,
                        bookmarks = bms
                    )
                }
            }
            val eqObj = obj.optJSONObject("eq")
            val eqCfg = if (eqObj != null) {
                val gainsArr = eqObj.optJSONArray("gains")
                val gains = List(10) { i ->
                    if (gainsArr != null && i < gainsArr.length()) gainsArr.getDouble(i).toFloat() else 0f
                }
                val customArr = eqObj.optJSONArray("customPresets")
                val customs = mutableListOf<EqPreset>()
                if (customArr != null) {
                    for (i in 0 until customArr.length()) {
                        val p = customArr.getJSONObject(i)
                        val pg = p.optJSONArray("gains")
                        val pGains = List(10) { k ->
                            if (pg != null && k < pg.length()) pg.getDouble(k).toFloat() else 0f
                        }
                        customs.add(EqPreset(p.getString("name"), pGains))
                    }
                }
                EqConfig(
                    enabled = eqObj.optBoolean("enabled", false),
                    activeProfile = eqObj.optString("activeProfile", "Flat"),
                    gains = gains,
                    customPresets = customs
                )
            } else EqConfig()

            SavedState(
                lastBookId = obj.optString("lastBookId").takeIf { it.isNotEmpty() },
                speed = obj.optDouble("speed", 1.0).toFloat(),
                volume = obj.optDouble("volume", 1.0).toFloat(),
                theme = theme,
                accentRgb = accent,
                autoAccent = obj.optBoolean("autoAccent", false),
                roots = roots,
                recent = recent,
                books = books,
                eq = eqCfg
            )
        }.getOrDefault(SavedState())
    }

    fun saveState(context: Context, s: SavedState) {
        runCatching {
            val obj = JSONObject()
            if (s.lastBookId != null) obj.put("lastBookId", s.lastBookId)
            obj.put("speed", s.speed.toDouble())
            obj.put("volume", s.volume.toDouble())
            obj.put("theme", s.theme.name)
            obj.put("accentRgb", JSONArray(listOf(s.accentRgb.first, s.accentRgb.second, s.accentRgb.third)))
            obj.put("autoAccent", s.autoAccent)
            val rootsArr = JSONArray()
            s.roots.forEach { r ->
                rootsArr.put(JSONObject().put("uri", r.uriString).put("name", r.name))
            }
            obj.put("roots", rootsArr)
            obj.put("recent", JSONArray(s.recent))
            val booksObj = JSONObject()
            s.books.forEach { (id, b) ->
                val bObj = JSONObject()
                bObj.put("index", b.index)
                bObj.put("secs", b.secs)
                if (b.speed != null) bObj.put("speed", b.speed.toDouble())
                val bmArr = JSONArray()
                b.bookmarks.forEach { bm ->
                    bmArr.put(
                        JSONObject()
                            .put("fileIndex", bm.fileIndex)
                            .put("secs", bm.secs)
                            .put("note", bm.note)
                    )
                }
                bObj.put("bookmarks", bmArr)
                booksObj.put(id, bObj)
            }
            obj.put("books", booksObj)
            val eqObj = JSONObject()
                .put("enabled", s.eq.enabled)
                .put("activeProfile", s.eq.activeProfile)
                .put("gains", JSONArray(s.eq.gains.map { it.toDouble() }))
            val customArr = JSONArray()
            s.eq.customPresets.forEach { p ->
                customArr.put(
                    JSONObject()
                        .put("name", p.name)
                        .put("gains", JSONArray(p.gains.map { it.toDouble() }))
                )
            }
            eqObj.put("customPresets", customArr)
            obj.put("eq", eqObj)
            writeAtomic(File(context.filesDir, STATE_FILE), obj.toString())
        }
    }

    fun loadLibrary(context: Context): List<AudioBookEntry> {
        val file = File(context.filesDir, LIBRARY_FILE)
        if (!file.exists()) return emptyList()
        return runCatching {
            val arr = JSONArray(file.readText(Charsets.UTF_8))
            val out = mutableListOf<AudioBookEntry>()
            for (i in 0 until arr.length()) {
                val e = arr.getJSONObject(i)
                val tArr = e.optJSONArray("tracks") ?: JSONArray()
                val tracks = mutableListOf<AudioTrack>()
                for (j in 0 until tArr.length()) {
                    val t = tArr.getJSONObject(j)
                    tracks.add(
                        AudioTrack(
                            uriString = t.getString("uri"),
                            title = t.optString("title", "Track ${j + 1}"),
                            artist = t.optString("artist", ""),
                            genre = t.optString("genre", ""),
                            durSecs = t.optDouble("durSecs", 0.0).toFloat(),
                            startSecs = t.optDouble("startSecs", 0.0).toFloat(),
                            folderPath = t.optString("folderPath", ""),
                            fileName = t.optString("fileName", ""),
                            trackNum = if (t.has("trackNum") && !t.isNull("trackNum")) t.getInt("trackNum") else null,
                            discNum = if (t.has("discNum") && !t.isNull("discNum")) t.getInt("discNum") else null,
                            composer = t.optString("composer", ""),
                            comment = t.optString("comment", "")
                        )
                    )
                }
                val domArr = e.optJSONArray("dominantRgb")
                val dom = if (domArr != null && domArr.length() == 3) {
                    Triple(domArr.getInt(0), domArr.getInt(1), domArr.getInt(2))
                } else null
                val author = e.optString("author", "")
                val albumArtist = e.optString("albumArtist", "")
                val genre = e.optString("genre", "")
                val coverPath = e.optString("coverPath").takeIf { it.isNotEmpty() }
                val inferredEnriched = author.isNotBlank() || albumArtist.isNotBlank() ||
                    genre.isNotBlank() || coverPath != null || tracks.any { it.durSecs > 0f }
                val enriched = if (e.has("enriched")) e.optBoolean("enriched", inferredEnriched) else inferredEnriched
                out.add(
                    AudioBookEntry(
                        id = e.getString("id"),
                        title = e.getString("title"),
                        author = author,
                        albumArtist = albumArtist,
                        genre = genre,
                        year = if (e.has("year") && !e.isNull("year")) e.getInt("year") else null,
                        rootUriString = e.optString("rootUriString", ""),
                        folderPath = e.optString("folderPath", ""),
                        tracks = tracks,
                        coverPath = coverPath,
                        backdropPath = e.optString("backdropPath").takeIf { it.isNotEmpty() },
                        dominantRgb = dom,
                        enriched = enriched
                    )
                )
            }
            out
        }.getOrDefault(emptyList())
    }

    fun saveLibrary(context: Context, entries: List<AudioBookEntry>) {
        runCatching {
            val arr = JSONArray()
            entries.forEach { e ->
                val obj = JSONObject()
                obj.put("id", e.id)
                obj.put("title", e.title)
                obj.put("author", e.author)
                obj.put("albumArtist", e.albumArtist)
                obj.put("genre", e.genre)
                if (e.year != null) obj.put("year", e.year)
                obj.put("rootUriString", e.rootUriString)
                obj.put("folderPath", e.folderPath)
                obj.put("enriched", e.enriched)
                if (e.coverPath != null) obj.put("coverPath", e.coverPath)
                if (e.backdropPath != null) obj.put("backdropPath", e.backdropPath)
                if (e.dominantRgb != null) {
                    obj.put("dominantRgb", JSONArray(listOf(e.dominantRgb.first, e.dominantRgb.second, e.dominantRgb.third)))
                }
                val tArr = JSONArray()
                e.tracks.forEach { t ->
                    tArr.put(
                        JSONObject()
                            .put("uri", t.uriString)
                            .put("title", t.title)
                            .put("artist", t.artist)
                            .put("genre", t.genre)
                            .put("durSecs", t.durSecs.toDouble())
                            .put("startSecs", t.startSecs.toDouble())
                            .put("folderPath", t.folderPath)
                            .put("fileName", t.fileName)
                            .apply {
                                if (t.trackNum != null) put("trackNum", t.trackNum)
                                if (t.discNum != null) put("discNum", t.discNum)
                                if (t.composer.isNotEmpty()) put("composer", t.composer)
                                if (t.comment.isNotEmpty()) put("comment", t.comment)
                            }
                    )
                }
                obj.put("tracks", tArr)
                arr.put(obj)
            }
            writeAtomic(File(context.filesDir, LIBRARY_FILE), arr.toString())
        }
    }
}
