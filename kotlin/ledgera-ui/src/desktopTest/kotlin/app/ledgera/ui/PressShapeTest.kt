package app.ledgera.ui

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * What is pressed darkens in its own shape. A click modifier without a clip before it darkens the whole
 * rectangle, corners of a card included.
 */
class PressShapeTest {
    private val sources: File = generateSequence(File("").absoluteFile) { it.parentFile }
        .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
        .first { File(it, "src/commonMain").isDirectory }
        .let { File(it, "src/commonMain/kotlin") }

    /** They fill a card, and the card cuts them. */
    private val insideCards = mapOf("InitialSetupWizard.kt" to 2, "PhoneWallets.kt" to 1, "ExpandingCard.kt" to 1)

    @Test
    fun everyPressedElementIsCutToItsShape() {
        val click = Regex("""\.(clickable|combinedClickable|selectable|toggleable)\s*[({]""")
        val square = sources.walkTopDown().filter { it.extension == "kt" }.flatMap { file ->
            val text = file.readText()
            click.findAll(text)
                .filterNot { ".clip(" in chainBefore(text, it.range.first) }
                .filterNot { "indication = null" in text.substring(it.range.last, minOf(text.length, it.range.last + 200)) }
                .map { file.name }
        }.groupingBy { it }.eachCount()
        assertEquals(insideCards.filterKeys { name -> sources.walkTopDown().any { it.name == name } }, square)
    }

    /** The border of the outlined button of Material is hardly seen, see [OutlinedButton]. */
    @Test
    fun everyOutlinedButtonIsThatOfTheApp() {
        val others = sources.walkTopDown().filter { it.extension == "kt" && it.name != "OutlinedButton.kt" }
            .filter { "material3.OutlinedButton" in it.readText() }.map { it.name }.toList()
        assertEquals(emptyList(), others)
    }

    /** The modifiers of the same chain before [end]: back to the bracket, the comma or the "=" that opens it. */
    private fun chainBefore(text: String, end: Int): String {
        var depth = 0
        var at = end
        while (at > 0) {
            when (text[at - 1]) {
                ')', '}' -> depth++
                '(', '{' -> if (depth-- == 0) break
                ',', '=' -> if (depth == 0) break
            }
            at--
        }
        return text.substring(at, end)
    }
}
