package app.ledgera.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance

internal fun String.toComposeTagColor(): Color? {
    val value = removePrefix("#")
    if (value.length != 6) return null
    return Color(
        red = value.substring(0, 2).toIntOrNull(16)?.div(255f) ?: return null,
        green = value.substring(2, 4).toIntOrNull(16)?.div(255f) ?: return null,
        blue = value.substring(4, 6).toIntOrNull(16)?.div(255f) ?: return null,
    )
}

/**
 * Text colour for content drawn on a user-chosen tag colour (chips, badges).
 * Picks black or white, whichever gives the higher WCAG contrast against [background];
 * the theme's onPrimary must not be used here because tag colours do not follow the theme.
 */
internal fun tagContentColorFor(background: Color): Color {
    val luminance = background.luminance()
    val contrastWithWhite = 1.05f / (luminance + 0.05f)
    val contrastWithBlack = (luminance + 0.05f) / 0.05f
    return if (contrastWithBlack >= contrastWithWhite) Color.Black else Color.White
}
