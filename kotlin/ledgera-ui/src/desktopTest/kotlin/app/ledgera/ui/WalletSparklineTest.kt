package app.ledgera.ui

import androidx.compose.ui.graphics.Color
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.money
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class WalletSparklineTest {
    @Test
    fun geometrySpansWidthAndScalesMinMaxIntoInsetHeight() {
        val geometry = sparklineGeometry(listOf(10.0, 30.0, 20.0), width = 100f, height = 22f, inset = 1f)

        assertEquals(listOf(0f, 50f, 100f), geometry.points.map { it.x })
        assertEquals(listOf(21f, 1f, 11f), geometry.points.map { it.y })
        assertNull(geometry.zeroY, "a series that stays positive draws no zero line")
    }

    @Test
    fun flatSeriesSitsInTheMiddle() {
        val geometry = sparklineGeometry(List(30) { 300.0 }, width = 64f, height = 20f, inset = 1f)

        assertEquals(30, geometry.points.size)
        geometry.points.forEach { assertEquals(10f, it.y) }
        assertNull(geometry.zeroY)
    }

    @Test
    fun zeroLineAppearsOnlyWhenSeriesCrossesZero() {
        val crossing = sparklineGeometry(listOf(-10.0, 10.0), width = 10f, height = 22f, inset = 1f)
        assertEquals(11f, assertNotNull(crossing.zeroY))

        assertNull(sparklineGeometry(listOf(0.0, 10.0), width = 10f, height = 22f, inset = 1f).zeroY)
        assertNull(sparklineGeometry(listOf(-10.0, -5.0), width = 10f, height = 22f, inset = 1f).zeroY)
    }

    @Test
    fun changeLabelHasExplicitSignAndCurrency() {
        val region = RegionFormatRuntime.regionCode
        try {
            RegionFormatRuntime.regionCode = "US"
            assertEquals("+1,250.50 KZT", series(change = "1250.50").signedChangeLabel())
            assertEquals("-50.00 KZT", series(change = "-50.00").signedChangeLabel())
            assertEquals("0.00 KZT", series(change = "0.00").signedChangeLabel())
        } finally {
            RegionFormatRuntime.regionCode = region
        }
    }

    private fun series(change: String) = WalletBalanceSeries(
        walletId = 1,
        currency = "KZT",
        startDate = "2026-11-10",
        endDate = "2026-12-09",
        balances = listOf(0.0, 1.0),
        change = money(change),
    )

    @Test
    fun trendFollowsTheSignOfTheChange() {
        fun series(change: String?) =
            WalletBalanceSeries(1, "KZT", "2026-11-13", "2026-12-12", listOf(1.0, 2.0), change?.let { money(it) })

        assertEquals(SparklineTrend.Up, series("92000.00").trend())
        assertEquals(SparklineTrend.Down, series("-49000.00").trend())
        assertEquals(SparklineTrend.Flat, series("0.00").trend())
        assertEquals(SparklineTrend.Flat, series("-0.00").trend())
        assertEquals(SparklineTrend.Flat, series(null).trend())
    }

    @Test
    fun saturatedKeepsGrayAndRaisesSaturationUpToFull() {
        val gray = Color(0.5f, 0.5f, 0.5f, 0.8f)
        assertEquals(gray, gray.saturated(1.6f), "a gray has no hue to saturate")

        // hsl(140, 0.4, 0.7): a pastel green like the dark-theme income color.
        val pastel = Color.hsl(140f, 0.4f, 0.7f, alpha = 0.9f)
        assertHsl(pastel.saturated(1.6f), hue = 140f, saturation = 0.64f, lightness = 0.7f, alpha = 0.9f)
        assertHsl(pastel.saturated(5f), hue = 140f, saturation = 1f, lightness = 0.7f, alpha = 0.9f)

        // hsl(6, 0.7, 0.84): a light dark-theme expense color, pulled down to the lightness cap.
        val pink = Color.hsl(6f, 0.7f, 0.84f)
        assertHsl(pink.saturated(1.6f, maxLightness = 0.7f), hue = 6f, saturation = 1f, lightness = 0.7f, alpha = 1f)
        assertHsl(pastel.saturated(1.6f, maxLightness = 0.8f), hue = 140f, saturation = 0.64f, lightness = 0.7f, alpha = 0.9f)
    }

    @Test
    fun vividTrendColorsApplyTheSparklineRuleOnDarkSurfaces() {
        val income = Color.hsl(140f, 0.45f, 0.70f)
        val lightExpense = Color.hsl(6f, 0.70f, 0.84f)

        assertHsl(vividIncome(income, darkSurface = true), hue = 140f, saturation = 0.72f, lightness = 0.70f, alpha = 1f)
        val down = vividExpense(lightExpense, income, darkSurface = true)
        assertHsl(down, hue = 6f, saturation = 1f, lightness = 0.70f, alpha = 1f)

        val darkerExpense = Color.hsl(6f, 0.50f, 0.55f)
        val kept = vividExpense(darkerExpense, income, darkSurface = true)
        assertHsl(kept, hue = 6f, saturation = 0.80f, lightness = 0.55f, alpha = 1f)
    }

    @Test
    fun vividTrendColorsStayUnchangedOnLightSurfaces() {
        val income = Color.hsl(140f, 0.45f, 0.70f)
        val expense = Color.hsl(6f, 0.70f, 0.84f)

        assertEquals(income, vividIncome(income, darkSurface = false))
        assertEquals(expense, vividExpense(expense, income, darkSurface = false))
    }

    private fun assertHsl(color: Color, hue: Float, saturation: Float, lightness: Float, alpha: Float) {
        val expected = Color.hsl(hue, saturation, lightness, alpha)
        val tolerance = 0.01f
        listOf(
            color.red to expected.red,
            color.green to expected.green,
            color.blue to expected.blue,
            color.alpha to expected.alpha,
        ).forEach { (actual, wanted) ->
            assertTrue(kotlin.math.abs(actual - wanted) < tolerance, "expected $expected, got $color")
        }
    }
}
