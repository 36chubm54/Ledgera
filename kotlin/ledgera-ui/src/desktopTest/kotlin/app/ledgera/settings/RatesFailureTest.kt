package app.ledgera.settings

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class RatesFailureTest {
    @Test
    fun theReasonComesFirstAndTheAnswersOfTheProvidersBelow() {
        assertNull(ratesFailure(""))
        assertEquals("The rates could not be loaded\nnbk: no route", ratesFailure("nbk: no route"))
        assertEquals(
            "The rates could not be loaded: the provider needs an API key\nexchange_rate: ExchangeRate API key is required",
            ratesFailure("exchange_rate: ExchangeRate API key is required"),
        )
        val spareWithoutKey = "nbk: timed out; exchange_rate: ExchangeRate API key is required"
        assertEquals("The rates could not be loaded\n$spareWithoutKey", ratesFailure(spareWithoutKey))
    }
}
