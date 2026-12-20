package com.narrator.audio

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import kotlin.math.max
import kotlin.math.min

fun rgbToColor(rgb: Triple<Int, Int, Int>): Color =
    Color(rgb.first.coerceIn(0, 255), rgb.second.coerceIn(0, 255), rgb.third.coerceIn(0, 255))

fun contrastText(bg: Color): Color {
    val lum = 0.299f * bg.red * 255f + 0.587f * bg.green * 255f + 0.114f * bg.blue * 255f
    return if (lum > 148f) Color(20, 21, 28) else Color.White
}

fun clampAccentForTheme(rgb: Triple<Int, Int, Int>, dark: Boolean): Triple<Int, Int, Int> {
    var r = rgb.first.toFloat()
    var g = rgb.second.toFloat()
    var b = rgb.third.toFloat()
    val lum = 0.299f * r + 0.587f * g + 0.114f * b
    if (dark && lum < 105f) {
        val boost = min(2.6f, 115f / max(20f, lum))
        r = min(245f, r * boost + 25f)
        g = min(245f, g * boost + 25f)
        b = min(245f, b * boost + 25f)
        val lifted = 0.299f * r + 0.587f * g + 0.114f * b
        if (lifted < 105f) {
            val d = 105f - lifted
            r = min(245f, r + d)
            g = min(245f, g + d)
            b = min(245f, b + d)
        }
    } else if (!dark && lum > 165f) {
        val scale = 135f / lum
        r *= scale
        g *= scale
        b *= scale
    }
    return Triple(r.toInt().coerceIn(0, 255), g.toInt().coerceIn(0, 255), b.toInt().coerceIn(0, 255))
}

@Composable
fun NarratorTheme(
    preset: ThemePreset,
    accent: Color,
    content: @Composable () -> Unit
) {
    val onAccent = contrastText(accent)
    val scheme = if (preset.isDark) {
        darkColorScheme(
            primary = accent,
            onPrimary = onAccent,
            primaryContainer = accent.copy(alpha = 0.24f),
            onPrimaryContainer = preset.textColor,
            secondary = accent,
            onSecondary = onAccent,
            background = preset.baseColor,
            onBackground = preset.textColor,
            surface = preset.surfaceColor.copy(alpha = 1f),
            onSurface = preset.textColor,
            surfaceVariant = preset.surfaceAltColor.copy(alpha = 1f),
            onSurfaceVariant = preset.secondaryColor,
            outline = preset.borderColor
        )
    } else {
        lightColorScheme(
            primary = accent,
            onPrimary = onAccent,
            primaryContainer = accent.copy(alpha = 0.18f),
            onPrimaryContainer = preset.textColor,
            secondary = accent,
            onSecondary = onAccent,
            background = preset.baseColor,
            onBackground = preset.textColor,
            surface = preset.surfaceColor.copy(alpha = 1f),
            onSurface = preset.textColor,
            surfaceVariant = preset.surfaceAltColor.copy(alpha = 1f),
            onSurfaceVariant = preset.secondaryColor,
            outline = preset.borderColor
        )
    }
    MaterialTheme(colorScheme = scheme, content = content)
}
