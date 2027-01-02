package app.ledgera.dashboard

import androidx.compose.runtime.Composable
import app.ledgera.bridge.DashboardEngine
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.model.DashboardAsset
import app.ledgera.model.GoalRequest
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** The ledger refuses what a form of the dashboard holds: the form stays, with what was typed and the reason. */
class RefusedFormTest {
    private val engine = FakeDashboardEngine(assets = listOf(asset(1).copy(currentSnapshotDate = "2026-02-01")))
    private val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
    private var closed = 0

    @Test
    fun anEditedAssetStaysOpen() = staysOpen({ AssetDialog(asset(1).copy(currentSnapshotDate = "2026-02-01"), viewModel) { closed++ } }, field = 1, typed = "USD", then = "EUR")

    @Test
    fun aNewGoalStaysOpen() {
        viewModel.createGoal(GoalRequest("Trip", "100", "KZT", null))
        val goal = viewModel.state.value.snapshot!!.goals.single()
        staysOpen({ GoalDialog(goal, viewModel) { closed++ } }, field = 0, typed = "Journey", then = "Voyage")
    }

    @Test
    fun theValuesOfSeveralAssetsStayOpen() =
        staysOpen({ AssetRefreshDialog(viewModel) { closed++ } }, field = 1, typed = "777", then = "778", save = "Save snapshots")

    private fun staysOpen(form: @Composable () -> Unit, field: Int, typed: String, then: String, save: String = "Save") = inFormScene(form, localization = knowing(REFUSAL)) {
        type(typed, field)
        engine.refusal = REFUSAL
        click(save)
        assertEquals(0, closed)
        assertEquals(typed, fields()[field])
        assertTrue(shows(REFUSAL))
        assertNull(viewModel.state.value.error, "the page under the form has no failure of its own")

        type(then, field)
        assertFalse(shows(REFUSAL), "what was refused is no longer in the form")
        engine.refusal = null
        click(save)
        assertEquals(1, closed)
        assertEquals("Dashboard updated", viewModel.state.value.notice)
    }

    @Test
    fun aFormLowerThanItsFieldsScrollsToTheReason() =
        inFormScene({ AssetDialog(asset(1).copy(currentSnapshotDate = "2026-02-01"), viewModel) {} }, height = 420, localization = knowing(REFUSAL)) {
            engine.refusal = REFUSAL
            click("Save")
            val seen = boundsOf(REFUSAL)
            assertTrue(seen.height > 10f && seen.bottom < 420f, "the reason is at $seen")
        }

    @Test
    fun aFormBeingSavedIsNotSentTwiceAndNotClosed() {
        val answer = CompletableDeferred<Unit>()
        var sent = 0
        val slow = object : DashboardEngine by engine {
            override suspend fun updateDashboardAsset(
                assetId: Long, name: String, category: String, currency: String, value: String, snapshotDate: String, note: String,
            ): DashboardAsset {
                sent++
                answer.await()
                return asset(assetId)
            }
        }
        val viewModel = DashboardViewModel(slow, CoroutineScope(Dispatchers.Unconfined))
        inFormScene({ AssetDialog(asset(1).copy(currentSnapshotDate = "2026-02-01"), viewModel) { closed++ } }) {
            pressEnter()
            pressEnter()
            click("Cancel")
            assertEquals(1, sent)
            assertEquals(0, closed)
            answer.complete(Unit)
            assertEquals(1, closed)
        }
    }

    /** A reason that no catalog has would be behind "Details". */
    private fun knowing(text: String): AppLocalization {
        val catalog = mapOf(text to text)
        return AppLocalization(AppLanguage.ENGLISH, "KZ", buildLocalizationCatalogs(catalog, catalog, catalog))
    }

    private companion object {
        const val REFUSAL = "Asset has a newer value: change its currency on that date or later"
    }
}
