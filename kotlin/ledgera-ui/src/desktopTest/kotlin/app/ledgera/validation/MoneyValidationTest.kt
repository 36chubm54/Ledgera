package app.ledgera.validation

import kotlin.test.Test
import kotlin.test.assertEquals

class MoneyValidationTest {
    @Test
    fun validatePositiveAmountRejectsInvalidAndRoundedZeroValues() {
        assertEquals("Amount is required", MoneyValidation.validatePositiveAmount(" "))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("ten"))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("-1"))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("0.004"))
    }

    @Test
    fun validatePositiveAmountAllowsValuesThatRoundToPositiveMoney() {
        assertEquals(null, MoneyValidation.validatePositiveAmount("0.005"))
        assertEquals(null, MoneyValidation.validatePositiveAmount(".005"))
        assertEquals(null, MoneyValidation.validatePositiveAmount("+.005"))
        assertEquals(null, MoneyValidation.validatePositiveAmount("1."))
        assertEquals(null, MoneyValidation.validatePositiveAmount("10.005"))
        assertEquals(null, MoneyValidation.validatePositiveAmount("10,005"))
    }

    @Test
    fun validateNonNegativeAmountAllowsZeroAndPositiveValues() {
        assertEquals(null, MoneyValidation.validateNonNegativeAmount("0"))
        assertEquals(null, MoneyValidation.validateNonNegativeAmount("0.004"))
        assertEquals(null, MoneyValidation.validateNonNegativeAmount("+1.25"))
    }

    @Test
    fun validateNonNegativeAmountRejectsInvalidAndNegativeValues() {
        assertEquals("Amount must be zero or a positive number", MoneyValidation.validateNonNegativeAmount("ten"))
        assertEquals("Amount must be zero or a positive number", MoneyValidation.validateNonNegativeAmount("-0.01"))
    }

    @Test
    fun amountValidatorRejectsValuesThatDoNotFitMinorUnits() {
        assertEquals(
            "Amount must be a positive number",
            MoneyValidation.validatePositiveAmount("92233720368547758.08"),
        )
        assertEquals(
            "Amount must be zero or a positive number",
            MoneyValidation.validateNonNegativeAmount("92233720368547758.08"),
        )
    }

    @Test
    fun normalizeDecimalTextProducesRustCompatibleInput() {
        assertEquals("10.50", MoneyValidation.normalizeDecimalText(" 10,50 "))
    }

    @Test
    fun parseFiniteDecimalAcceptsLocalizedValuesAndRejectsNonFiniteValues() {
        assertEquals(12.5, MoneyValidation.parseFiniteDecimal("12,5"))
        assertEquals(null, MoneyValidation.parseFiniteDecimal("NaN"))
        assertEquals(null, MoneyValidation.parseFiniteDecimal("Infinity"))
    }

    @Test
    fun parseFiniteDecimalRejectsJvmOnlyNumberSyntax() {
        listOf("1e2", "1E2", "5f", "5d", "0x10", "1.5.2", "").forEach { value ->
            assertEquals(null, MoneyValidation.parseFiniteDecimal(value), "\"$value\" must not parse")
        }
        assertEquals(-5.0, MoneyValidation.parseFiniteDecimal("-5"))
        assertEquals(0.5, MoneyValidation.parseFiniteDecimal(".5"))
    }

    @Test
    fun normalizeDecimalTextUsesOneRegionIndependentStandard() {
        // A comma is always the decimal separator; only spaces and apostrophes group digits.
        assertEquals("1.5", MoneyValidation.normalizeDecimalText("1,5"))
        assertEquals("1.000", MoneyValidation.normalizeDecimalText("1,000"))
        assertEquals("1234.5", MoneyValidation.normalizeDecimalText("1 234,5"))
        assertEquals("1234.5", MoneyValidation.normalizeDecimalText("1 234.5"))
        assertEquals("1234567", MoneyValidation.normalizeDecimalText("1'234'567"))
        listOf("KZ", "US", "DE").forEach { region ->
            val previous = app.ledgera.localization.RegionFormatRuntime.regionCode
            app.ledgera.localization.RegionFormatRuntime.regionCode = region
            try {
                assertEquals("1.000", MoneyValidation.normalizeDecimalText("1,000"), region)
            } finally {
                app.ledgera.localization.RegionFormatRuntime.regionCode = previous
            }
        }
    }

    @Test
    fun mixedSeparatorsAreRejectedInsteadOfGuessed() {
        assertEquals("1.234.5", MoneyValidation.normalizeDecimalText("1,234.5"))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("1,234.5"))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("1.234,5"))
        assertEquals("Amount must be a positive number", MoneyValidation.validatePositiveAmount("1,234,567"))
        assertEquals(null, MoneyValidation.parseFiniteDecimal("1,234.5"))
    }
}
