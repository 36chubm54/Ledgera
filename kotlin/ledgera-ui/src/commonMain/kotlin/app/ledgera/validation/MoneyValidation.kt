package app.ledgera.validation

object MoneyValidation {
    fun validatePositiveAmount(value: String): String? =
        when {
            value.isBlank() -> "Amount is required"
            isPositiveMoneyAmount(value) -> null
            else -> "Amount must be a positive number"
        }

    fun validateNonNegativeAmount(value: String): String? =
        if (isNonNegativeMoneyAmount(value)) null else "Amount must be zero or a positive number"

    fun isPositiveMoneyAmount(value: String): Boolean {
        val normalized = normalizeDecimalText(value)
        if (!isUnsignedMoneyText(normalized)) {
            return false
        }
        val unsigned = normalized.removePrefix("+")
        return roundedCents(unsigned)?.let { it > 0L } == true
    }

    fun isNonNegativeMoneyAmount(value: String): Boolean {
        val normalized = normalizeDecimalText(value)
        if (!isUnsignedMoneyText(normalized)) {
            return false
        }
        return roundedCents(normalized.removePrefix("+")) != null
    }

    private fun isUnsignedMoneyText(value: String): Boolean = UNSIGNED_DECIMAL.matches(value)

    /** Plain unsigned decimal: no exponent, no `f`/`d` suffix, no hex — only what users type. */
    internal val UNSIGNED_DECIMAL = Regex("\\+?(\\d+(\\.\\d*)?|\\.\\d+)")
    private val SIGNED_DECIMAL = Regex("[+-]?(\\d+(\\.\\d*)?|\\.\\d+)")

    /**
     * The single amount-input standard, the same in every region (ADR 0008): spaces and apostrophes
     * are grouping noise, and a comma is always a decimal separator rewritten to the engine's `.`.
     * Nothing else groups thousands, so `1,000` is 1.00 and `1,234.5` becomes `1.234.5`, which the
     * validators reject. A region-dependent guess would store a 1000x different amount silently.
     */
    fun normalizeDecimalText(value: String): String =
        value.trim()
            .filterNot { it == ' ' || it == '\u00A0' || it == '\u202F' || it == '\'' }
            .replace(',', '.')

    /**
     * `toDoubleOrNull` alone follows the JVM grammar and accepts `1e2`, `5f` or `5d`; those are not
     * numbers a user means in a percentage or amount field, so the text is screened first.
     */
    fun parseFiniteDecimal(value: String): Double? =
        normalizeDecimalText(value)
            .takeIf(SIGNED_DECIMAL::matches)
            ?.toDoubleOrNull()
            ?.takeIf { it.isFinite() }

    private fun roundedCents(unsigned: String): Long? {
        val integerPart = unsigned.substringBefore(".")
        var minorUnits = 0L
        for (digit in integerPart) {
            val value = digit - '0'
            if (minorUnits > (Long.MAX_VALUE - value) / 10L) {
                return null
            }
            minorUnits = minorUnits * 10L + value
        }
        if (minorUnits > Long.MAX_VALUE / 100L) {
            return null
        }
        minorUnits *= 100L
        val fractionalPart = unsigned.substringAfter(".", "")
        val centDigits = fractionalPart.take(2).padEnd(2, '0')
        val cents = centDigits.toInt()
        if (minorUnits > Long.MAX_VALUE - cents) {
            return null
        }
        minorUnits += cents
        if ((fractionalPart.getOrNull(2) ?: '0') >= '5') {
            if (minorUnits == Long.MAX_VALUE) {
                return null
            }
            minorUnits++
        }
        return minorUnits
    }
}
