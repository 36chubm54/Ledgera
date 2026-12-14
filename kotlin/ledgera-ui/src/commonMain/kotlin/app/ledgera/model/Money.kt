package app.ledgera.model

import kotlin.math.absoluteValue

/**
 * An amount of money: [minor] units (cents) of [currency], as the engine sends it.
 *
 * Amounts are added and compared only within one currency; converting between
 * currencies is the engine's job (ADR 0009). [toDouble] exists for drawing charts
 * and percentages, never for arithmetic that ends up on screen as an amount.
 */
data class Money(val minor: Long, val currency: String) : Comparable<Money> {
    val isZero: Boolean get() = minor == 0L
    val isPositive: Boolean get() = minor > 0L
    val isNegative: Boolean get() = minor < 0L

    operator fun plus(other: Money): Money = Money(minor + sameCurrency(other).minor, currency)

    operator fun minus(other: Money): Money = Money(minor - sameCurrency(other).minor, currency)

    operator fun unaryMinus(): Money = Money(-minor, currency)

    fun abs(): Money = Money(minor.absoluteValue, currency)

    override fun compareTo(other: Money): Int = minor.compareTo(sameCurrency(other).minor)

    /** Major units, for chart geometry and ratios only. */
    fun toDouble(): Double = minor / 100.0

    /** The engine's canonical decimal text, such as `1234.50` or `-0.05`. */
    fun toDecimalText(): String {
        val sign = if (minor < 0) "-" else ""
        val magnitude = minor.absoluteValue
        return "$sign${magnitude / 100}.${(magnitude % 100).toString().padStart(2, '0')}"
    }

    private fun sameCurrency(other: Money): Money {
        // Mixing currencies is a programming error, never something to show the user.
        require(other.currency.equals(currency, ignoreCase = true))
        return other
    }

    companion object {
        fun zero(currency: String): Money = Money(0, currency)
    }
}

/** Sum of amounts in [currency]; an empty list sums to zero. */
fun Iterable<Money>.sum(currency: String): Money = fold(Money.zero(currency)) { total, amount -> total + amount }
