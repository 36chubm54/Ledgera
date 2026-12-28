package app.ledgera.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class OpenFormTest {
    private data class Entry(val id: Long, val name: String, val amount: String, val currency: String)

    private val opened = Entry(1, "Rent", "10", "KZT")
    private val form = OpenForm(
        FormField<Entry>({ it.name }, { into, from -> into.copy(name = from.name) }),
        FormField({ it.amount to it.currency }, { into, from -> into.copy(amount = from.amount, currency = from.currency) }),
    ).also { it.open(opened) }

    @Test
    fun anUntouchedFieldTakesTheNewValue() {
        val draft = form.follow(opened.copy(name = "Flat"), opened.copy(id = 4, amount = "20"))
        assertEquals(Entry(4, "Flat", "20", "KZT"), draft)
        assertFalse(form.disputed(draft))
        assertTrue(form.touched(draft))
    }

    @Test
    fun anAmountNeverComesWithTheCurrencyOfAnother() {
        val draft = form.follow(opened.copy(amount = "15"), opened.copy(currency = "USD"))
        assertEquals("15" to "KZT", draft.amount to draft.currency)
        assertTrue(form.disputed(draft))
    }

    @Test
    fun aDisputeLastsUntilTheFieldsAgree() {
        val typed = form.follow(opened.copy(name = "Flat"), opened.copy(name = "House"))
        assertEquals("Flat", typed.name)
        assertTrue(form.disputed(form.follow(typed, opened.copy(name = "House", amount = "20"))))
        assertFalse(form.disputed(typed.copy(name = "House")))
        // What the form opened with is by now an input like any other.
        assertTrue(form.disputed(typed.copy(name = "Rent")))
    }

    @Test
    fun theSameValueOnBothDevicesIsNoDispute() {
        val draft = form.follow(opened.copy(name = "Flat"), opened.copy(name = "Flat"))
        assertFalse(form.disputed(draft) || form.touched(draft))
        assertEquals("House", form.follow(draft, opened.copy(name = "House")).name)
    }

    @Test
    fun theNewVersionIsAnUntouchedForm() {
        form.follow(opened.copy(name = "Flat"), opened.copy(name = "House"))
        val draft = form.takeEntry()!!
        assertEquals("House", draft.name)
        assertFalse(form.touched(draft) || form.disputed(draft))
    }

    @Test
    fun theFormOfANewEntryFollowsNothing() {
        form.open(null)
        assertEquals(opened, form.follow(opened, opened.copy(name = "House")))
        assertFalse(form.touched(opened) || form.disputed(opened))
    }
}
