package app.ledgera.validation

import app.ledgera.localization.RegionFormatRuntime

object MoneyValidation {
    fun validatePositiveAmount(value: String): String? =
        if (isPositiveMoneyAmount(value)) null else "Amount must be a positive number"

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

    private fun isUnsignedMoneyText(value: String): Boolean =
        Regex("\\+?(\\d+(\\.\\d*)?|\\.\\d+)").matches(value)

    /**
     * Accept the decimal separator users get from the selected region, but keep Rust input canonical.
     * A lone comma is a decimal comma, except in period-decimal regions where `1,000` or
     * `1,234,567` is thousands grouping: reading it as 1.000 would silently store 1.00.
     */
    fun normalizeDecimalText(value: String, region: String = RegionFormatRuntime.regionCode): String {
        val compact = value.trim().filterNot { it == ' ' || it == '\u00A0' || it == '\u202F' || it == '\'' }
        val comma = compact.lastIndexOf(',')
        val period = compact.lastIndexOf('.')
        return when {
            comma >= 0 && period >= 0 && comma > period -> compact.replace(".", "").replace(',', '.')
            comma >= 0 && period >= 0 -> compact.replace(",", "")
            comma >= 0 && RegionFormatRuntime.decimalSeparator(region) == '.' &&
                COMMA_GROUPED_INTEGER.matches(compact) -> compact.replace(",", "")
            comma >= 0 -> compact.replace(',', '.')
            else -> compact
        }
    }

    private val COMMA_GROUPED_INTEGER = Regex("[+-]?\\d{1,3}(,\\d{3})+")

    fun parseFiniteDecimal(value: String): Double? =
        normalizeDecimalText(value).toDoubleOrNull()?.takeIf { it.isFinite() }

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
