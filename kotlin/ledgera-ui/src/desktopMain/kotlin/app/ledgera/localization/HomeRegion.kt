package app.ledgera.localization

import java.util.Currency
import java.util.Locale

/**
 * The country the device lives in, without asking where it is. The language of the system does not tell:
 * "Russian (Russia)" is common outside Russia.
 */
object HomeRegion {
    private val countries: Set<String> by lazy { Locale.getISOCountries().toSet() }

    /** The first country the device itself [told], or else the one of its [timeZone]. Null when neither is known. */
    fun of(told: List<String?>, timeZone: String?): String? =
        told.firstNotNullOfOrNull(::country) ?: TIME_ZONE_COUNTRIES[timeZone]

    /** Null also for what is no country: "001" is the whole world for Windows. */
    private fun country(code: String?): String? = code?.trim()?.uppercase(Locale.ROOT)?.takeIf { it in countries }
}

/** The currency of a country, offered as the base one of a new ledger. */
fun regionCurrency(region: String): String? = runCatching {
    Currency.getInstance(Locale.Builder().setRegion(region).build()).currencyCode
}.getOrNull()
