package app.ledgera.shell

import app.ledgera.bridge.RuntimeEngine
import app.ledgera.model.EngineStatus
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class AppShellViewModelTest {
    @Test
    fun startsWithNineRoadmapSections() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        assertEquals(
            listOf(
                DesktopSection.Operations,
                DesktopSection.Reports,
                DesktopSection.Analytics,
                DesktopSection.Dashboard,
                DesktopSection.Budget,
                DesktopSection.Debts,
                DesktopSection.Distribution,
                DesktopSection.Mandatory,
                DesktopSection.Settings,
            ),
            viewModel.state.value.sections,
        )
    }

    @Test
    fun nothingIsSaidAboutTheEngineBeforeItAnswers() {
        val state = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined)).state.value

        assertEquals("", state.engineMessage)
        assertNull(state.error)
    }

    @Test
    fun refreshStatusMapsEngineMessage() {
        val viewModel = AppShellViewModel(
            FakeRuntimeEngine(EngineStatus(ok = true, dbPath = "ledger.db", message = "ready")),
            CoroutineScope(Dispatchers.Unconfined),
        )

        viewModel.refreshStatus()

        assertEquals("ready", viewModel.state.value.engineMessage)
        assertNull(viewModel.state.value.error)
    }

    @Test
    fun refreshStatusMapsEngineFailure() {
        val viewModel = AppShellViewModel(FailingRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.refreshStatus()

        assertEquals("Engine unavailable", viewModel.state.value.engineMessage)
        assertEquals("boom", viewModel.state.value.error)
    }
}

private class FakeRuntimeEngine(
    private val status: EngineStatus = EngineStatus(ok = true, dbPath = "ledger.db", message = "ready"),
) : RuntimeEngine {
    override suspend fun status(): EngineStatus = status
}

private class FailingRuntimeEngine : RuntimeEngine {
    override suspend fun status(): EngineStatus = error("boom")
}
