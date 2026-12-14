package app.ledgera.settings

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class InitialSetupValidationTest {
    @Test
    fun regionCurrencyLeadsQuickPicksAndBecomesDefault() {
        assertEquals(listOf("GBP", "KZT", "USD", "EUR", "RUB"), InitialSetupValidation.quickCurrencies("gbp"))
        assertEquals(InitialSetupValidation.QUICK_CURRENCIES, InitialSetupValidation.quickCurrencies("RUB"))
        assertEquals(InitialSetupValidation.QUICK_CURRENCIES, InitialSetupValidation.quickCurrencies(null))
        assertEquals("GBP", InitialSetupValidation.defaultCurrency("gbp"))
        assertEquals("KZT", InitialSetupValidation.defaultCurrency(null))
        assertEquals("KZT", InitialSetupValidation.defaultCurrency("XX"))
    }

    @Test
    fun validationRejectsBadCurrencyNameAndBalance() {
        assertEquals(
            "Currency code must contain 3 letters",
            InitialSetupValidation.validate(InitialSetupInput("US", "Main", "0")),
        )
        assertEquals("Enter a wallet name", InitialSetupValidation.validate(InitialSetupInput("USD", "  ", "0")))
        assertEquals(
            "Enter a valid non-negative number",
            InitialSetupValidation.validate(InitialSetupInput("USD", "Main", "-5")),
        )
        assertNull(InitialSetupValidation.validate(InitialSetupInput("usd", " Main ", "")))
    }

    @Test
    fun canonicalInputIsNormalizedForTheEngine() {
        assertEquals(
            InitialSetupInput("USD", "Main", "0"),
            InitialSetupValidation.canonical(InitialSetupInput(" usd ", " Main ", "")),
        )
    }
}
