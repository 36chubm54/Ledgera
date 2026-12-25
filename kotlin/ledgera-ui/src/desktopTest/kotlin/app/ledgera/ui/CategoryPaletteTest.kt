package app.ledgera.ui

import androidx.compose.ui.graphics.Color
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class CategoryPaletteTest {
    private val tealLight = Color(0xFF285C52)
    private val tealDark = Color(0xFF8DD8C8)

    @Test
    fun firstColorTakesTheAccentHue() {
        val first = categoryPaletteColor(0, tealLight, darkSurface = false)
        assertEquals(tealLight.hslHue(), first.hslHue(), 1f)
    }

    @Test
    fun colorsAreSaturatedForEveryAccent() {
        val accents = listOf(tealLight, tealDark, Color(0xFF3D4650), Color(0xFF808080))
        for (accent in accents) {
            for (dark in listOf(false, true)) {
                repeat(12) { index ->
                    val color = categoryPaletteColor(index, accent, dark)
                    assertEquals(CategoryPaletteSaturation, color.hslSaturation(), 0.02f, "accent=$accent dark=$dark index=$index")
                }
            }
        }
    }

    @Test
    fun lightnessFollowsTheModeBand() {
        repeat(8) { index ->
            val light = categoryPaletteColor(index, tealLight, darkSurface = false).hslLightness()
            val dark = categoryPaletteColor(index, tealDark, darkSurface = true).hslLightness()
            assertTrue(light in 0.43f..0.53f, "light lightness $light")
            assertTrue(dark in 0.59f..0.69f, "dark lightness $dark")
        }
    }

    @Test
    fun neighbouringCategoriesGetDistinctHues() {
        val hues = (0 until 8).map { categoryPaletteColor(it, tealLight, darkSurface = false).hslHue() }
        for (i in hues.indices) {
            for (j in i + 1 until hues.size) {
                val distance = abs(hues[i] - hues[j]).let { minOf(it, 360f - it) }
                assertTrue(distance >= 20f, "hues $i and $j are $distance° apart")
            }
        }
    }

    private fun Color.hslSaturation(): Float {
        val max = maxOf(red, green, blue)
        val min = minOf(red, green, blue)
        val lightness = (max + min) / 2f
        if (max == min) return 0f
        return (max - min) / (1f - abs(2f * lightness - 1f))
    }
}
