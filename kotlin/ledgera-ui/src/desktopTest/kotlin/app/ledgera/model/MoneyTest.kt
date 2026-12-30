package app.ledgera.model

import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.inputText
import app.ledgera.localization.regionAmount
import app.ledgera.validation.MoneyValidation
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

class MoneyTest {
    @Test
    fun decimalTextKeepsCentsAndSign() {
        assertEquals("1234.50", Money(123_450, "KZT").toDecimalText())
        assertEquals("-0.05", Money(-5, "KZT").toDecimalText())
        assertEquals("0.00", Money.zero("KZT").toDecimalText())
    }

    @Test
    fun aFieldIsFilledTheWayTheRegionWritesAmountsAndReadsBackTheSame() {
        val region = RegionFormatRuntime.regionCode
        try {
            for (code in listOf("RU", "KZ", "US", "DE", "CH", "GB")) {
                RegionFormatRuntime.regionCode = code
                val amount = Money(18_000_050, "KZT")
                assertEquals("180000.50", MoneyValidation.normalizeDecimalText(amount.inputText()), code)
            }
            RegionFormatRuntime.regionCode = "RU"
            assertEquals("180 000,50", Money(18_000_050, "KZT").inputText().replace('\u00a0', ' '))
        } finally {
            RegionFormatRuntime.regionCode = region
        }
    }

    @Test
    fun arithmeticStaysInMinorUnits() {
        val tenCents = Money(10, "USD")
        val twentyCents = Money(20, "USD")
        // 0.1 + 0.2 in Double is 0.30000000000000004; in minor units it is exact.
        assertEquals(Money(30, "USD"), tenCents + twentyCents)
        assertEquals(Money(30, "USD"), listOf(tenCents, twentyCents).sum("USD"))
        assertEquals(Money(-10, "USD"), tenCents - twentyCents)
        assertTrue(twentyCents > tenCents)
    }

    @Test
    fun amountsInDifferentCurrenciesDoNotMix() {
        assertFailsWith<IllegalArgumentException> { Money(1, "USD") + Money(1, "KZT") }
    }

    @Test
    fun regionAmountUsesTheRegionSeparators() {
        val previous = RegionFormatRuntime.regionCode
        try {
            RegionFormatRuntime.regionCode = "KZ"
            assertEquals("-1 234,50", Money(-123_450, "KZT").regionAmount())
            RegionFormatRuntime.regionCode = "US"
            assertEquals("-1,234.50", Money(-123_450, "KZT").regionAmount())
        } finally {
            RegionFormatRuntime.regionCode = previous
        }
    }
}
