package app.ledgera.dashboard

import app.ledgera.model.GoalRequest
import androidx.compose.foundation.ScrollState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.use
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutController
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

@OptIn(ExperimentalComposeUiApi::class)
class DashboardRevealTest {
    @Test
    fun thePageScrollsToANewAssetAndLeavesAVisibleGoalWhereItIs() {
        val viewModel = DashboardViewModel(
            FakeDashboardEngine(assets = (1L..40L).map { asset(it) }),
            CoroutineScope(Dispatchers.Unconfined),
        )
        val scroll = ScrollState(0)
        ImageComposeScene(1200, 900) {
            CompositionLocalProvider(LocalShortcutController provides ShortcutController()) { DashboardScreen(viewModel, scroll) }
        }.use { scene ->
            var time = 0L
            fun run(millis: Int) = repeat(millis / 16) { scene.render(++time * 16_000_000).close() }
            run(200)

            viewModel.createGoal(GoalRequest("Emergency", "100", "KZT", null))
            run(3000)
            assertEquals(0, scroll.value, "the goals are on screen")
            assertNull(viewModel.state.value.highlight)

            viewModel.createAsset("Savings", "bank", "KZT", "10", "2026-01-01", "")
            run(3000)
            assertTrue(scroll.value > 300, "scrolled to ${scroll.value}")
            assertNull(viewModel.state.value.highlight)
        }
    }
}
