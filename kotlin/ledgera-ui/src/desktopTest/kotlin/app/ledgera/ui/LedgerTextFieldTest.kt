package app.ledgera.ui

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import kotlin.test.Test
import kotlin.test.assertEquals

class LedgerTextFieldTest {
    @Test
    fun theCursorFollowsWhatTheFormFillsIn() {
        assertEquals(TextFieldValue("180 000", TextRange(7)), TextFieldValue("0", TextRange(1)).showing("180 000"))
    }

    @Test
    fun aCursorInTheMiddleStaysWhenTheFormChangesTheLetters() {
        assertEquals(TextFieldValue("KZT", TextRange(1)), TextFieldValue("kZT", TextRange(1)).showing("KZT"))
    }

    @Test
    fun aShorterTextKeepsTheCursorInside() {
        assertEquals(TextRange(2), TextFieldValue("12,345", TextRange(3)).showing("12").selection)
    }
}
