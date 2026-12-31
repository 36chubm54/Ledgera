package app.ledgera.ui

import androidx.compose.ui.unit.IntRect
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class SuggestionMenuTest {
    private fun place(top: Int, bottom: Int) = suggestionPlace(IntRect(40, top, 1040, bottom), 100, 1590, enough = 440)

    @Test
    fun theSuggestionsEndAtTheKeyboard() {
        assertEquals(SuggestionPlace(below = true, room = 590), place(848, 1000))
    }

    @Test
    fun aFieldRightOverTheKeyboardOpensThemUpwards() {
        assertEquals(SuggestionPlace(below = false, room = 1150), place(1250, 1400))
    }

    @Test
    fun onALowScreenTheyTakeTheLargerSide() {
        val phoneOnItsSide = suggestionPlace(IntRect(0, 150, 800, 300), 60, 500, enough = 440)
        assertTrue(phoneOnItsSide.below)
        assertEquals(200, phoneOnItsSide.room)
        assertFalse(suggestionPlace(IntRect(0, 300, 800, 450), 60, 500, enough = 440).below)
    }

    @Test
    fun aHiddenFieldLeavesNoNegativeRoom() {
        assertEquals(0, suggestionPlace(IntRect(0, 20, 800, 700), 60, 500, enough = 440).room)
    }
}
