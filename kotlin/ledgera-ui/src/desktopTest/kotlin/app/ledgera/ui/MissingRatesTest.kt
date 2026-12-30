package app.ledgera.ui

import app.ledgera.model.Money
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** An amount this device has no rate for never reads as a zero. */
class MissingRatesTest {
    private fun figure(minor: Long, incomplete: Boolean, check: FormScene.() -> Unit) = inFormScene({
        androidx.compose.material3.Text("sum " + ratedAmount(Money(minor, "KZT"), incomplete) { "${it.minor}" })
    }, check = check)

    @Test
    fun aFigureWithoutARateIsADash() = figure(0, true) { assertTrue(shows("sum —")) }

    @Test
    fun aPartialFigureIsMarked() = figure(500, true) { assertTrue(shows("sum 500 (incomplete)")) }

    @Test
    fun aWholeFigureIsItself() = figure(0, false) {
        assertTrue(shows("sum 0"))
        assertFalse(shows("incomplete"))
    }
}
