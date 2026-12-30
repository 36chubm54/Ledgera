package app.ledgera.ui

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class FormProblemTest {
    @Test
    fun onlyAFieldThatIsStillEmptyIsAHint() {
        listOf("Category is required", "Title is required", "Amount is required").forEach { assertTrue(isMissingInput(it), it) }
        listOf("Transfer amount must be positive", "Date must use the selected regional date format").forEach {
            assertFalse(isMissingInput(it), it)
        }
    }
}
