package app.ledgera.runtime

import java.nio.file.Path
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import kotlin.test.assertEquals
import kotlin.test.assertNull

class DesktopInstallationTest {
    private val installed = mapOf(
        "jpackage.app-path" to Path.of("programs", "LedgeraBeta", "LedgeraBeta.exe").toString(),
        "jpackage.app-version" to "3.0.57",
        "os.name" to "Windows 11",
        "compose.application.resources.dir" to "resources",
    )

    @Test
    fun anInstalledCopyKnowsItsFolderAndBuild() {
        val found = DesktopInstallation.find(installed::get) { true }
        assertEquals(57, found?.build)
        assertEquals(Path.of("programs", "LedgeraBeta"), found?.directory)
        assertEquals(Path.of("resources", "ledgera-update-helper.exe"), found?.helper)
    }

    @Test
    fun aCopyThatCannotBeUpdatedIsNotAnInstallation() {
        assertNull(DesktopInstallation.find({ null }) { true })
        assertNull(DesktopInstallation.find(installed::get) { false })
        assertNull(DesktopInstallation.find((installed + ("os.name" to "Linux"))::get) { true })
        assertNull(DesktopInstallation.find((installed + ("jpackage.app-version" to "3.0.0"))::get) { true })
    }

    @Test
    fun ownsEveryProgramInItsFolder() {
        val installation = assertNotNull(DesktopInstallation.find(installed::get) { true })
        val folder = installation.directory

        assertTrue(installation.owns(installation.launcher))
        assertTrue(installation.owns(folder.resolve("runtime/bin/javaw.exe")))
        assertFalse(installation.owns(folder.resolveSibling("Other").resolve("javaw.exe")))
    }
}
