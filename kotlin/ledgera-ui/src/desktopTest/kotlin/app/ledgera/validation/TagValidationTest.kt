package app.ledgera.validation

import kotlin.test.Test
import kotlin.test.assertEquals

class TagValidationTest {
    @Test
    fun validateTagTextRejectsNumericOnlyTags() {
        assertEquals(
            "Invalid tag: tags must not contain numbers only (\"123\")",
            TagValidation.validateTagText("#123, food"),
        )
    }

    @Test
    fun aFourthTagIsRefusedAndNotDropped() {
        assertEquals("An operation can have at most 3 tags", TagValidation.validateTagText("food, home, work, trip"))
        // Neither a repeat nor the comma after the last tag is a fourth one.
        assertEquals(null, TagValidation.validateTagText("food, home, work, #Food, "))
    }

    @Test
    fun parseTagTextMatchesBackendNormalization() {
        assertEquals(
            listOf("food", "дом", "work"),
            TagValidation.parseTagText("#Food, дом!, Work, food, fourth"),
        )
    }

    @Test
    fun parseTagTextDropsUnsupportedCharactersLikeBackend() {
        assertEquals(
            listOf("tag", "abc123"),
            TagValidation.parseTagText("t@a#g, !, abc-123"),
        )
    }

    @Test
    fun parseTagTextKeepsKazakhLettersAndYoLikeBackend() {
        assertEquals(
            listOf("қаржы", "ёлка", "әжеғңөұүһі"),
            TagValidation.parseTagText("#Қаржы, Ёлка, ӘжеҒҢӨҰҮҺІ"),
        )
        assertEquals(null, TagValidation.validateTagText("қ1"))
    }
}
