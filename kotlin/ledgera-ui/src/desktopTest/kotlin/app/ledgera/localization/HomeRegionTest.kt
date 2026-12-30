package app.ledgera.localization

import app.ledgera.runtime.DesktopHomeRegion
import java.util.Locale
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class HomeRegionTest {
    @Test
    fun whatTheDeviceSaysGoesBeforeItsTimeZone() {
        assertEquals("KZ", HomeRegion.of(listOf(null, "", "kz", "RU"), "Europe/Moscow"))
        assertEquals("KZ", HomeRegion.of(listOf("001"), "Asia/Almaty"))
    }

    @Test
    fun aTimeZoneNamesItsCountryAlsoByItsOldName() {
        val zones = mapOf(
            "Asia/Qyzylorda" to "KZ", "Asia/Tashkent" to "UZ", "Europe/Oslo" to "NO",
            "Asia/Calcutta" to "IN", "Europe/Kiev" to "UA", "US/Eastern" to "US",
        )
        zones.forEach { (zone, country) -> assertEquals(country, HomeRegion.of(emptyList(), zone), zone) }
        assertNull(HomeRegion.of(emptyList(), "UTC"))
        assertNull(HomeRegion.of(emptyList(), null))
    }

    @Test
    fun everyZoneLeadsToACountryTheRegionListHas() {
        assertEquals(emptySet(), TIME_ZONE_COUNTRIES.values.toSet() - Locale.getISOCountries().toSet())
    }

    @Test
    fun currencyIsTheOneOfTheCountry() {
        assertEquals(listOf("KZT", "RUB", "EUR", null), listOf("KZ", "RU", "DE", "AQ").map(::regionCurrency))
    }

    @Test
    fun computerAsksItsSystemFirst() {
        fun windows(country: () -> String?) =
            DesktopHomeRegion("Windows 11", { error("not asked") }, { "Asia/Tashkent" }, country).find()
        assertEquals("KZ", windows { "KZ" })
        assertEquals("UZ", windows { throw UnsatisfiedLinkError() })

        fun linux(money: String?) =
            DesktopHomeRegion("Linux", { name -> money.takeIf { name == "LC_MONETARY" } }, { "Asia/Almaty" }, { error("not asked") }).find()
        assertEquals("DE", linux("de_DE.UTF-8"))
        assertEquals("KZ", linux("C.UTF-8"))
        assertEquals("KZ", linux(null))
    }
}
