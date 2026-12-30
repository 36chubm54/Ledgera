package app.ledgera.dashboard

import app.ledgera.localization.RegionFormatRuntime
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals

class AssetSharesTest {
    private val region = RegionFormatRuntime.regionCode

    @AfterTest
    fun restoreRegion() {
        RegionFormatRuntime.regionCode = region
    }

    @Test
    fun oneCategoryIsTheWholeAndSeveralDivideIt() {
        assertEquals(listOf(1.0), assetShares(listOf(500L)))
        assertEquals(listOf(.75, .25), assetShares(listOf(300L, 100L)))
    }

    @Test
    fun assetsWorthNothingDivideNothing() {
        assertEquals(listOf(0.0, 0.0), assetShares(listOf(0L, 0L)))
    }

    @Test
    fun shareIsReadableWhateverItsSize() {
        RegionFormatRuntime.regionCode = "KZ"
        assertEquals(listOf("100%", "62,4%", "<0,1%", "0%"), listOf(1.0, .624, .0001, 0.0).map(::shareText))
    }
}
