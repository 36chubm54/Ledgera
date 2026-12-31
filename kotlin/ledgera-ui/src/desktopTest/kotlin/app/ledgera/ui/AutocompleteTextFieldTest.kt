package app.ledgera.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class AutocompleteTextFieldTest {
    @Test
    fun aTakenColorNamesTheTagsThatHaveIt() {
        val saved = mapOf("family" to "#a", "food" to "#b", "plain" to "", "cafe" to "#b")
        assertEquals(mapOf("#a" to listOf("family"), "#b" to listOf("cafe", "food")), takenTagColors("family, new", saved, emptyMap()))
        assertEquals(mapOf("#b" to listOf("cafe", "food")), takenTagColors("food, family", saved, mapOf("family" to "#a")))
        // Recolored in the form, and typed over before it was saved.
        assertEquals(
            mapOf("#c" to listOf("family"), "#b" to listOf("cafe", "food")),
            takenTagColors("family, new", saved, mapOf("family" to "#c", "ne" to "#d")),
        )
    }

    @Test
    fun theColorsNoTagHasComeFirst() {
        val some = tagColorChoices(listOf("#a", "#b", "#c", "#d"), setOf("#a", "#b"))
        assertEquals(listOf("#c", "#d", ""), some.free)
        assertEquals(listOf("#a", "#b"), some.taken)
        val all = tagColorChoices(listOf("#a"), setOf("#a"))
        assertEquals(listOf(""), all.free)
        assertEquals(listOf("#a"), all.taken)
    }

    @Test
    fun theLastTagIsColoredAlsoAfterItsComma() {
        assertEquals("", tagForColor(" , "))
        assertEquals("trip", tagForColor("#Trip"))
        assertEquals("trip", tagForColor("food, Trip, "))
        assertEquals("tr", tagForColor("food, Tr"))
    }

    @Test
    fun enterAcceptsOnlyAHighlightedSuggestion() {
        val suggestions = listOf("Seafood", "Food court")

        assertEquals(null, enterSuggestion(selectedIndex = -1, suggestions = suggestions))
        assertEquals("Food court", enterSuggestion(selectedIndex = 1, suggestions = suggestions))
        assertEquals(null, enterSuggestion(selectedIndex = 5, suggestions = suggestions))
    }

    @Test
    fun autocompleteCanHideSuggestionsForBlankNoteInput() {
        val suggestions = listOf("Lunch", "Salary")

        assertEquals(
            emptyList(),
            autocompleteSuggestions(
                value = "",
                suggestions = suggestions,
                maxSuggestions = 6,
                showSuggestionsOnBlank = false,
            ),
        )
        assertEquals(
            listOf("Lunch"),
            autocompleteSuggestions(
                value = "lun",
                suggestions = suggestions,
                maxSuggestions = 6,
                showSuggestionsOnBlank = false,
            ),
        )
    }

    @Test
    fun filtersCaseInsensitivelyAndRemovesDuplicateLabels() {
        assertEquals(
            listOf("Food", "Food delivery"),
            autocompleteSuggestions(
                value = "food",
                suggestions = listOf("Food", "food", "Food delivery", "Transport"),
                maxSuggestions = 6,
                showSuggestionsOnBlank = true,
            ),
        )
    }

    @Test
    fun autocompleteTrimsDeduplicatesAndCapsSuggestions() {
        assertEquals(
            listOf("Food", "Fuel"),
            autocompleteSuggestions(
                value = "f",
                suggestions = listOf(" Food ", "food", "", "Fuel", "Fees"),
                maxSuggestions = 2,
                showSuggestionsOnBlank = true,
            ),
        )
    }

    @Test
    fun keepsExactMatchAndRespectsLimit() {
        assertEquals(
            listOf("Food", "Food delivery"),
            autocompleteSuggestions(
                value = "Food",
                suggestions = listOf("Food", "Food delivery", "Food market", "Food court"),
                maxSuggestions = 2,
                showSuggestionsOnBlank = true,
            ),
        )
    }

    @Test
    fun blankInputCanDisableSuggestions() {
        assertEquals(
            emptyList(),
            autocompleteSuggestions(
                value = "   ",
                suggestions = listOf("Food"),
                maxSuggestions = 6,
                showSuggestionsOnBlank = false,
            ),
        )
    }

    @Test
    fun tagAutocompleteReplacesOnlyCurrentToken() {
        assertEquals("home, grocery", replaceCurrentTagTokenForAutocomplete("home, gro", "grocery"))
        assertEquals("grocery", replaceCurrentTagTokenForAutocomplete("gro", "grocery"))
    }
}
