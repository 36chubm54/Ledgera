package app.ledgera.runtime

import java.nio.file.Path
import kotlin.test.Test
import kotlin.test.assertEquals

class DefaultDatabasePathTest {
    private val noEnv: (String) -> String? = { null }

    @Test
    fun windowsUsesLocalAppData() {
        val env: (String) -> String? = { if (it == "LOCALAPPDATA") "/data/local" else "/data/roaming" }
        assertEquals(
            Path.of("/data/local", "Ledgera", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Windows 11", env, "/home/max"),
        )
    }

    @Test
    fun windowsFallsBackToHomeWithoutEnvironment() {
        assertEquals(
            Path.of("/home/max", "AppData", "Local", "Ledgera", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Windows 11", noEnv, "/home/max"),
        )
    }

    @Test
    fun linuxFollowsXdgDataHome() {
        assertEquals(
            Path.of("/xdg", "Ledgera", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Linux", { if (it == "XDG_DATA_HOME") "/xdg" else null }, "/home/max"),
        )
        assertEquals(
            Path.of("/home/max", ".local", "share", "Ledgera", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Linux", { if (it == "XDG_DATA_HOME") " " else null }, "/home/max"),
        )
    }

    @Test
    fun aTestProfileHasItsOwnLedger() {
        assertEquals(
            Path.of("/home/max", ".local", "share", "Ledgera", "test-profiles", "relay", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Linux", noEnv, "/home/max", profile = "relay"),
        )
    }

    @Test
    fun macUsesApplicationSupport() {
        assertEquals(
            Path.of("/Users/max", "Library", "Application Support", "Ledgera", "v3", "ledgera.db"),
            DefaultDatabasePath.resolve("Mac OS X", noEnv, "/Users/max"),
        )
    }
}
