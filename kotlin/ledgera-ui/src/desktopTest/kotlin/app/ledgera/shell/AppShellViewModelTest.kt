package app.ledgera.shell

import app.ledgera.bridge.RuntimeEngine
import app.ledgera.model.EngineStatus
import app.ledgera.settings.SettingsPage
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class AppShellViewModelTest {
    @Test
    fun startsWithNineRoadmapSectionsAndOperationsSelected() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        assertEquals(DesktopSection.Operations, viewModel.state.value.selectedSection)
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
    fun selectChangesCurrentSection() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.select(DesktopSection.Reports)

        assertEquals(DesktopSection.Reports, viewModel.state.value.selectedSection)
    }

    @Test
    fun settingsPageSurvivesLeavingTheTabAndStaysOutOfTheHistory() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.select(DesktopSection.Settings)
        viewModel.selectSettingsPage(SettingsPage.Currencies)
        viewModel.select(DesktopSection.Reports)

        viewModel.goBack()

        assertEquals(DesktopSection.Settings, viewModel.state.value.selectedSection)
        assertEquals(SettingsPage.Currencies, viewModel.state.value.settingsPage)
        assertEquals(listOf(DesktopSection.Operations), viewModel.state.value.backStack)
    }

    @Test
    fun backAndForwardWalkTheVisitedTabs() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.select(DesktopSection.Reports)
        viewModel.select(DesktopSection.Budget)

        viewModel.goBack()
        assertEquals(DesktopSection.Reports, viewModel.state.value.selectedSection)
        viewModel.goBack()
        assertEquals(DesktopSection.Operations, viewModel.state.value.selectedSection)
        assertFalse(viewModel.state.value.canGoBack)

        viewModel.goForward()
        viewModel.goForward()
        assertEquals(DesktopSection.Budget, viewModel.state.value.selectedSection)
        assertFalse(viewModel.state.value.canGoForward)
    }

    @Test
    fun openingATabAfterGoingBackDropsTheForwardPath() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.select(DesktopSection.Reports)
        viewModel.goBack()

        viewModel.select(DesktopSection.Debts)

        assertFalse(viewModel.state.value.canGoForward)
        assertEquals(listOf(DesktopSection.Operations), viewModel.state.value.backStack)
    }

    @Test
    fun historyIgnoresTheOpenTabAndEmptyEnds() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        viewModel.select(DesktopSection.Operations)
        viewModel.goBack()
        viewModel.goForward()

        assertEquals(AppShellUiState(), viewModel.state.value)
    }

    @Test
    fun historyKeepsOnlyTheNewestTabs() {
        val viewModel = AppShellViewModel(FakeRuntimeEngine(), CoroutineScope(Dispatchers.Unconfined))

        repeat(MAX_TAB_HISTORY) {
            viewModel.select(DesktopSection.Reports)
            viewModel.select(DesktopSection.Operations)
        }

        assertEquals(MAX_TAB_HISTORY, viewModel.state.value.backStack.size)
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
