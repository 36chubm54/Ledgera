package app.ledgera.runtime

import java.nio.file.Path

/**
 * Where the ledger lives when the app starts without `--db-path`, as it does from an installer
 * shortcut. A `v3` folder inside the per-user Ledgera data directory keeps the beta's database
 * apart from the Tkinter build's files there, and a [DesktopProfile] has a folder of its own.
 */
object DefaultDatabasePath {
    const val FILE_NAME = "ledgera.db"

    fun resolve(
        osName: String = System.getProperty("os.name").orEmpty(),
        env: (String) -> String? = System::getenv,
        userHome: String = System.getProperty("user.home").orEmpty(),
        profile: String? = DesktopProfile.name,
    ): Path {
        val data = dataFolder(osName, env, userHome)
        val folder = profile?.let { data.resolve("test-profiles").resolve(it) } ?: data
        return folder.resolve("v3").resolve(FILE_NAME)
    }

    /** Downloaded installers, ledger copies and the state of an update; never in the program folder. */
    fun updatesFolder(): Path = dataFolder().resolve("updates")

    /** The unpacked Rust library: code, so only in a folder other users of the computer cannot write to. */
    fun nativeFolder(): Path = dataFolder().resolve("native")

    /** Whether [file] would lie with the data of Ledgera or next to [ledger]. */
    fun isLedgeraFolder(file: Path, ledger: Path, data: Path = dataFolder()): Boolean {
        val folder = file.real().parent ?: return false
        return folder.startsWith(data.real()) || folder == ledger.real().parent
    }

    /** Links resolved as far as the path exists, so another spelling of a folder is still the same. */
    private fun Path.real(): Path {
        val absolute = toAbsolutePath().normalize()
        val parent = absolute.parent ?: return absolute
        return runCatching { absolute.toRealPath() }.getOrElse { parent.real().resolve(absolute.fileName) }
    }

    private fun dataFolder(
        osName: String = System.getProperty("os.name").orEmpty(),
        env: (String) -> String? = System::getenv,
        userHome: String = System.getProperty("user.home").orEmpty(),
    ): Path {
        val os = osName.lowercase()
        val home = Path.of(userHome.ifBlank { "." })
        val dataRoot = when {
            os.contains("win") -> env("LOCALAPPDATA").nonBlankPath()
                ?: env("APPDATA").nonBlankPath()
                ?: home.resolve("AppData").resolve("Local")
            os.contains("mac") -> home.resolve("Library").resolve("Application Support")
            else -> env("XDG_DATA_HOME").nonBlankPath()
                ?: home.resolve(".local").resolve("share")
        }
        return dataRoot.resolve("Ledgera")
    }

    private fun String?.nonBlankPath(): Path? = this?.takeIf { it.isNotBlank() }?.let { Path.of(it) }
}
