package app.ledgera.settings

import app.ledgera.bridge.UpdaterEngine
import app.ledgera.model.AppBuild
import app.ledgera.model.UpdateMessages
import app.ledgera.model.UpdateOffer
import app.ledgera.model.UpdateOutcome
import app.ledgera.model.UpdatePhase
import app.ledgera.model.UpdateResult
import app.ledgera.model.UpdateStatus
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class UpdateViewModelTest {
    private val offer = UpdateOffer(version = "3.0.0-beta.2", build = 58, page = "https://example.org", sizeBytes = 100)

    private fun viewModel(engine: UpdaterEngine?) = UpdateViewModel(
        engine = engine,
        app = AppBuild("3.0.0-beta.1", 57),
        scope = CoroutineScope(Dispatchers.Unconfined),
        pollIntervalMillis = null,
    )

    @Test
    fun theDailyCheckDownloadsAndWaitsForTheUser() = runBlocking {
        val engine = FakeUpdater(server = offer)
        val vm = viewModel(engine)
        vm.start()
        assertEquals(listOf("confirm", "check", "download"), engine.calls)
        assertEquals(UpdatePhase.Ready, vm.state.value.status.phase)
        assertTrue(vm.state.value.labelVisible)
        assertTrue(vm.takeAnnouncement())
        assertFalse(vm.takeAnnouncement())
    }

    @Test
    fun aBackgroundFailureIsSilentAndARequestedOneIsNot() {
        val engine = FakeUpdater(server = offer, failure = "[update:network] no answer")
        val vm = viewModel(engine)
        vm.start()
        assertNull(vm.state.value.error)
        vm.checkNow()
        assertEquals(friendlyUpdateError("[update:network] x"), vm.state.value.error)
        assertEquals(UpdatePhase.UpToDate, vm.state.value.status.phase)
        engine.failure = null
        vm.checkNow()
        assertNull(vm.state.value.error)
        assertEquals(UpdatePhase.Ready, vm.state.value.status.phase)
    }

    @Test
    fun withTheBackgroundOffNothingHappensByItself() {
        val engine = FakeUpdater(server = offer, automatic = false)
        val vm = viewModel(engine)
        vm.start()
        assertEquals(listOf("confirm"), engine.calls)
        vm.checkNow()
        assertEquals(UpdatePhase.Available, vm.state.value.status.phase)
        assertTrue(vm.state.value.labelVisible)
        vm.download()
        assertEquals(UpdatePhase.Ready, vm.state.value.status.phase)
    }

    @Test
    fun aSkippedOrUninstallableVersionIsNotDownloaded() {
        val skipped = FakeUpdater(server = offer.copy(skipped = true))
        val vm = viewModel(skipped)
        vm.start()
        assertFalse("download" in skipped.calls)
        assertFalse(vm.state.value.labelVisible)

        val manual = FakeUpdater(server = offer.copy(installable = false))
        val other = viewModel(manual)
        other.start()
        assertFalse("download" in manual.calls)
        assertTrue(other.state.value.labelVisible)
    }

    @Test
    fun aRestartIsRequestedOnceTheFilesAreReady() = runBlocking {
        val engine = FakeUpdater(server = offer)
        val vm = viewModel(engine)
        var exits = 0
        vm.requestInstall { exits++ }
        assertEquals(0, exits)
        vm.start()
        vm.requestInstall { exits++ }
        assertEquals(1, exits)
        assertTrue(vm.state.value.installRequested)
        vm.installDeclined()
        assertFalse(vm.state.value.installRequested)

        vm.requestInstall { exits++ }
        assertTrue(vm.handOver(UpdateMessages("", "", "")))
        engine.failure = "[update:data_in_program_folder] x"
        assertFalse(vm.handOver(UpdateMessages("", "", "")))
        assertFalse(vm.state.value.installing || vm.state.value.installRequested)
        assertEquals(friendlyUpdateError("[update:data_in_program_folder]"), vm.state.value.error)
    }

    @Test
    fun theEndOfAnInstallationIsShownUntilDismissed() {
        val result = UpdateResult(UpdateOutcome.RolledBack, "3.0.0-beta.2", "did_not_start")
        val vm = viewModel(FakeUpdater(result = result))
        vm.start()
        assertEquals(result, vm.state.value.result)
        vm.dismissResult()
        assertNull(vm.state.value.result)
    }

    @Test
    fun anImportantUpdateReminds() {
        val vm = viewModel(FakeUpdater(server = offer.copy(important = true)))
        vm.start()
        assertTrue(vm.state.value.reminder)
        vm.dismissReminder()
        assertFalse(vm.state.value.reminder)
    }

    @Test
    fun aCopyWithoutAnInstallerDoesNothing() {
        val vm = viewModel(null)
        vm.start()
        vm.checkNow()
        assertFalse(vm.state.value.supported)
        assertNull(vm.state.value.error)
    }

    @Test
    fun textsOfTheCard() {
        assertEquals("Beta.1", AppBuild("3.0.0-beta.1").shortName)
        assertEquals("3.0.0", AppBuild("3.0.0").shortName)
        assertNull(friendlyUpdateError("[update:cancelled] stopped"))
        assertEquals("Checked just now", lastCheckText(1_000, 1_100))
        assertEquals("Checked 5 h ago", lastCheckText(0, 5 * 3_600))
        assertEquals("Checked 3 days ago", lastCheckText(0, 3 * 86_400))
        assertEquals("en", mapOf("en" to "en", "ru" to "ru").inLanguage("kk"))
    }

    private class FakeUpdater(
        private val server: UpdateOffer? = null,
        private val automatic: Boolean = true,
        private var result: UpdateResult? = null,
        var failure: String? = null,
    ) : UpdaterEngine {
        val calls = mutableListOf<String>()
        private var current = UpdateStatus(automatic = automatic)
        private var announced = false

        private fun call(name: String) {
            calls += name
            failure?.let { error(it) }
        }

        override suspend fun status() = current
        override suspend fun checkDue() = automatic
        override suspend fun check(): Boolean {
            call("check")
            current = current.copy(
                phase = if (server == null) UpdatePhase.UpToDate else UpdatePhase.Available,
                offer = server,
                lastCheckSeconds = 1,
            )
            return server != null
        }
        override suspend fun download() {
            call("download")
            current = current.copy(phase = UpdatePhase.Ready)
        }
        override suspend fun cancelDownload() = Unit
        override suspend fun setSkipped(build: Long, skipped: Boolean) = Unit
        override suspend fun setAutomatic(automatic: Boolean) = Unit
        override suspend fun takeReminder() = current.offer?.important == true
        override suspend fun takeAnnouncement() = !announced.also { announced = true }
        override suspend fun install(messages: UpdateMessages) = call("install")
        override suspend fun confirmStarted(): UpdateResult? {
            calls += "confirm"
            return result.also { result = null }
        }
    }
}
