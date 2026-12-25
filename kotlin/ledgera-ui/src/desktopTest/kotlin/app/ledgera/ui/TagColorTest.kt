package app.ledgera.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import kotlin.math.max
import kotlin.math.min
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class TagColorTest {
    // Mirrors TAG_PALETTE in rust/ledgera_engine/storage/src/tag_palette.rs.
    private val tagPalette = listOf(
        "#fc5c66", "#ea3b5a", "#99132a", "#fc9644", "#fb8231", "#a44b11", "#fed32f", "#f7b731",
        "#a07210", "#26dd81", "#20bf6b", "#0a7c40", "#2acbb9", "#0fb8b1", "#057873", "#45aaf2",
        "#2d99da", "#105e8d", "#4c7bed", "#3868d6", "#13378b", "#a55eea", "#8854d0", "#4a148c",
        "#d878e6", "#bd4acc", "#781884", "#a5b0c2", "#778ba2", "#4b6684", "#a0887e", "#795547",
    )

    @Test
    fun tagTextMeetsWcagAaOnEveryPaletteColor() {
        for (hex in tagPalette) {
            val background = assertNotNullColor(hex)
            val text = tagContentColorFor(background)
            val ratio = contrast(text, background)
            assertTrue(ratio >= 4.5f, "tag $hex: text $text contrast $ratio < 4.5")
        }
    }

    @Test
    fun textColorDependsOnBackgroundNotTheme() {
        assertEquals(Color.White, tagContentColorFor(Color(0xFF13378B)))
        assertEquals(Color.Black, tagContentColorFor(Color(0xFFFED32F)))
    }

    private fun assertNotNullColor(hex: String): Color =
        hex.toComposeTagColor() ?: error("palette color $hex does not parse")

    private fun contrast(a: Color, b: Color): Float {
        val la = a.luminance() + 0.05f
        val lb = b.luminance() + 0.05f
        return max(la, lb) / min(la, lb)
    }
}
