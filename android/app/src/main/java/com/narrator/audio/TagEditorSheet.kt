package com.narrator.audio

import android.graphics.BitmapFactory
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Photo
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import java.io.File

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TagEditorSheet(
    entry: AudioBookEntry,
    scope: TagEditScope,
    preset: ThemePreset,
    accent: Color,
    onAccent: Color,
    onSave: (TagSaveRequest) -> Unit,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    val isTrack = scope is TagEditScope.Track
    val isChaptered = (scope as? TagEditScope.Track)?.isChaptered == true
    val track = if (scope is TagEditScope.Track) entry.tracks.getOrNull(scope.trackIndex) else null

    var title by remember(entry.id, scope) { mutableStateOf(track?.title ?: "") }
    var artist by remember(entry.id, scope) { mutableStateOf(track?.artist ?: entry.author) }
    var album by remember(entry.id, scope) { mutableStateOf(entry.title) }
    var albumArtist by remember(entry.id, scope) { mutableStateOf(entry.albumArtist.ifBlank { entry.author }) }
    var genre by remember(entry.id, scope) { mutableStateOf(track?.genre?.ifBlank { entry.genre } ?: entry.genre) }
    var year by remember(entry.id, scope) { mutableStateOf(entry.year?.toString() ?: "") }
    var trackNum by remember(entry.id, scope) { mutableStateOf(track?.trackNum?.toString() ?: "") }
    var discNum by remember(entry.id, scope) { mutableStateOf(track?.discNum?.toString() ?: "") }
    var composer by remember(entry.id, scope) { mutableStateOf(track?.composer ?: "") }
    var comment by remember(entry.id, scope) { mutableStateOf(track?.comment ?: "") }
    var numberTracksSeq by remember(entry.id, scope) { mutableStateOf(false) }
    var coverAction by remember(entry.id, scope) { mutableStateOf<CoverAction>(CoverAction.Unchanged) }
    var errorMsg by remember { mutableStateOf("") }

    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            runCatching {
                context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            }.getOrNull()?.let { bytes ->
                if (bytes.size <= 10 * 1024 * 1024) {
                    coverAction = CoverAction.Replace(bytes)
                    errorMsg = ""
                } else {
                    errorMsg = "Image is too large (max 10 MB)."
                }
            }
        }
    }

    val previewBitmap = remember(coverAction, entry.coverPath) {
        when (val ca = coverAction) {
            CoverAction.Remove -> null
            is CoverAction.Replace -> runCatching {
                BitmapFactory.decodeByteArray(ca.bytes, 0, ca.bytes.size)?.asImageBitmap()
            }.getOrNull()
            CoverAction.Unchanged -> entry.coverPath?.let { path ->
                runCatching {
                    val f = File(path)
                    if (f.exists()) BitmapFactory.decodeFile(f.absolutePath)?.asImageBitmap() else null
                }.getOrNull()
            }
        }
    }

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
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Text(
                text = if (isTrack) "Edit track metadata" else "Edit album metadata",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                color = preset.textColor
            )

            // Cover picker row
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(104.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(preset.surfaceColor)
                        .clickable { imagePicker.launch("image/*") },
                    contentAlignment = Alignment.Center
                ) {
                    if (previewBitmap != null) {
                        Image(
                            bitmap = previewBitmap,
                            contentDescription = "Cover preview",
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize()
                        )
                    } else {
                        Icon(Icons.Default.Photo, "Choose cover", tint = preset.secondaryColor, modifier = Modifier.size(36.dp))
                    }
                }
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { imagePicker.launch("image/*") }) {
                        Text("Choose image")
                    }
                    OutlinedButton(onClick = { coverAction = CoverAction.Remove }) {
                        Text("Remove cover")
                    }
                }
            }

            if (isTrack) {
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text("Title") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = artist,
                    onValueChange = { artist = it },
                    label = { Text("Artist") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )
            }

            OutlinedTextField(
                value = album,
                onValueChange = { album = it },
                label = { Text("Album") },
                singleLine = true,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth()
            )
            OutlinedTextField(
                value = albumArtist,
                onValueChange = { albumArtist = it },
                label = { Text("Album artist") },
                singleLine = true,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth()
            )

            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = genre,
                    onValueChange = { genre = it },
                    label = { Text("Genre") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.weight(1f)
                )
                OutlinedTextField(
                    value = year,
                    onValueChange = { year = it },
                    label = { Text("Year") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.weight(0.7f)
                )
            }

            if (isTrack) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedTextField(
                        value = trackNum,
                        onValueChange = { trackNum = it },
                        label = { Text("Track #") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.weight(1f)
                    )
                    OutlinedTextField(
                        value = discNum,
                        onValueChange = { discNum = it },
                        label = { Text("Disc #") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.weight(1f)
                    )
                }
                OutlinedTextField(
                    value = composer,
                    onValueChange = { composer = it },
                    label = { Text("Composer") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = comment,
                    onValueChange = { comment = it },
                    label = { Text("Comment") },
                    singleLine = false,
                    maxLines = 3,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth()
                )
                if (isChaptered) {
                    Text(
                        "Chapter titles are updated inside Narrator's library (file-level .m4b chapter rewriting requires desktop ffmpeg).",
                        style = MaterialTheme.typography.bodySmall,
                        color = preset.secondaryColor
                    )
                }
            } else {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { numberTracksSeq = !numberTracksSeq }
                        .padding(vertical = 4.dp)
                ) {
                    Checkbox(
                        checked = numberTracksSeq,
                        onCheckedChange = { numberTracksSeq = it }
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        "Number tracks sequentially (1, 2, 3...) across album files",
                        style = MaterialTheme.typography.bodyMedium,
                        color = preset.textColor
                    )
                }
            }

            if (errorMsg.isNotEmpty()) {
                Text(
                    errorMsg,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    fontWeight = FontWeight.Medium
                )
            }

            Spacer(Modifier.height(6.dp))

            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                OutlinedButton(
                    onClick = onDismiss,
                    modifier = Modifier.weight(1f)
                ) {
                    Text("Cancel")
                }
                Button(
                    onClick = {
                        fun parseOptInt(raw: String, err: String): Result<Int?> {
                            val t = raw.trim()
                            if (t.isEmpty()) return Result.success(null)
                            val n = t.toIntOrNull()
                            return if (n != null && n >= 0) Result.success(n) else Result.failure(IllegalArgumentException(err))
                        }
                        val yRes = parseOptInt(year, "Year must be a valid number (e.g. 2024).")
                        val tRes = parseOptInt(trackNum, "Track # must be a valid number.")
                        val dRes = parseOptInt(discNum, "Disc # must be a valid number.")
                        val firstErr = yRes.exceptionOrNull() ?: tRes.exceptionOrNull() ?: dRes.exceptionOrNull()
                        if (firstErr != null) {
                            errorMsg = firstErr.message ?: "Invalid number"
                        } else {
                            onSave(
                                TagSaveRequest(
                                    scope = scope,
                                    title = title.trim(),
                                    artist = artist.trim(),
                                    album = album.trim(),
                                    albumArtist = albumArtist.trim(),
                                    genre = genre.trim(),
                                    year = yRes.getOrNull(),
                                    trackNum = tRes.getOrNull(),
                                    discNum = dRes.getOrNull(),
                                    composer = composer.trim(),
                                    comment = comment.trim(),
                                    numberTracksSeq = numberTracksSeq,
                                    coverAction = coverAction
                                )
                            )
                            onDismiss()
                        }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = onAccent),
                    modifier = Modifier.weight(1f)
                ) {
                    Text("Save", fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}
