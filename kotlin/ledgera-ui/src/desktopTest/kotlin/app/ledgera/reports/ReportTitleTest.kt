package app.ledgera.reports

import app.ledgera.localization.RegionFormatRuntime
import kotlin.test.Test
import kotlin.test.assertEquals

class ReportTitleTest {
    @Test
    fun statementPeriodFollowsTheRegionDateFormat() {
        val previous = RegionFormatRuntime.regionCode
        try {
            val title = "Transaction statement (2026-01-01 - 2026-12-16)"
            RegionFormatRuntime.regionCode = "KZ"
            assertEquals("Transaction statement (01.01.2026 - 16.12.2026)", reportTitleForDisplay(title))
            RegionFormatRuntime.regionCode = "US"
            assertEquals("Transaction statement (01/01/2026 - 12/16/2026)", reportTitleForDisplay(title))
            assertEquals("Transaction statement", reportTitleForDisplay("Transaction statement"))
        } finally {
            RegionFormatRuntime.regionCode = previous
        }
    }
}
