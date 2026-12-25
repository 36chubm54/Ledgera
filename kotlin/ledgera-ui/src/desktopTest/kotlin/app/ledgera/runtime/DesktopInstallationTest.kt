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
    fun aPackageOnLinuxIsUpdatedWithThePassword() {
        val deb = installed + mapOf(
            "jpackage.app-path" to "/opt/ledgera-beta/bin/LedgeraBeta",
            "os.name" to "Linux",
            "os.arch" to "amd64",
        )
        val found = DesktopInstallation.find(deb::get) { true }
        assertEquals(Path.of("/opt/ledgera-beta"), found?.directory)
        assertEquals("linux-x64-deb", found?.platform)
        assertEquals(true, found?.asksForPassword)
        val dpkgList = Path.of("/var/lib/dpkg/info/ledgera-beta.list")
        assertNull(DesktopInstallation.find(deb::get) { it != dpkgList })
        assertNull(DesktopInstallation.find((deb + ("os.arch" to "aarch64"))::get) { true })
        assertNull(DesktopInstallation.find((deb + ("user.name" to "root"))::get) { true })
    }

    @Test
    fun aCopyThatCannotBeUpdatedIsNotAnInstallation() {
        assertNull(DesktopInstallation.find({ null }) { true })
        assertNull(DesktopInstallation.find(installed::get) { false })
        assertNull(DesktopInstallation.find((installed + ("os.name" to "Mac OS X"))::get) { true })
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
