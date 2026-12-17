package app.ledgera.ui

import androidx.compose.ui.graphics.Color

/** Golden angle in degrees: consecutive hues never repeat and stay evenly spread for any count. */
private const val GoldenAngle = 137.508f

/** Saturation of every palette color: vivid enough to tell slices apart, short of neon. */
internal const val CategoryPaletteSaturation = 0.68f

/** Lightness band per mode, so slices read on the theme's surface without glaring. */
private const val LightMinLightness = 0.44f
private const val LightMaxLightness = 0.52f
private const val DarkMinLightness = 0.60f
private const val DarkMaxLightness = 0.68f

/**
 * Color for the chart category at [index] when the category has no stored color.
 *
 * The palette grows out of the theme: the first color takes the hue of [accent] (the theme's
 * primary color), the next ones walk around the color wheel from it by the golden angle, and the
 * lightness follows the accent within a band that suits [darkSurface]. Every theme therefore gets
 * its own saturated palette that starts from its accent and keeps its tone.
 */
internal fun categoryPaletteColor(index: Int, accent: Color, darkSurface: Boolean): Color {
    val hue = (accent.hslHue() + index * GoldenAngle).mod(360f)
    val lightness = if (darkSurface) {
        accent.hslLightness().coerceIn(DarkMinLightness, DarkMaxLightness)
    } else {
        accent.hslLightness().coerceIn(LightMinLightness, LightMaxLightness)
    }
    return Color.hsl(hue, CategoryPaletteSaturation, lightness)
}

/** HSL hue of this color in degrees `[0, 360)`; 0 for a pure gray. */
internal fun Color.hslHue(): Float {
    val max = maxOf(red, green, blue)
    val min = minOf(red, green, blue)
    val delta = max - min
    if (delta == 0f) return 0f
    val hue = when (max) {
        red -> 60f * (((green - blue) / delta).mod(6f))
        green -> 60f * ((blue - red) / delta + 2f)
        else -> 60f * ((red - green) / delta + 4f)
    }
    return hue.mod(360f)
}
