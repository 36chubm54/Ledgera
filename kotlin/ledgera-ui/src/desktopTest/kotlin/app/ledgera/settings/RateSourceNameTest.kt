package app.ledgera.settings

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals

class RateSourceNameTest {
    @Test
    fun sourcesOfTheEngineAreNamedInWords() {
        listOf("nbk", "cbr", "exchange_rate", "static", "cache", "manual").forEach { assertNotEquals(it, rateSourceName(it)) }
        assertEquals("bank", rateSourceName("bank"))
    }
}
