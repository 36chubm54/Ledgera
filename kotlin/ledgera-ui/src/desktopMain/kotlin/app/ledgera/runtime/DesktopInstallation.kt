package app.ledgera.runtime

import app.ledgera.model.AppBuild
import java.nio.file.Files
import java.nio.file.Path

/** How this copy of the app was started; null properties mean a Gradle or IDE run. */
internal data class DesktopInstallation(
    val launcher: Path,
    /** The folder the installer owns and empties. */
    val directory: Path,
    /** Runs outside that folder while it is being replaced. */
    val helper: Path,
    val build: Long,
    val platform: String,
) {
    /** True for a program that runs from [directory] and so keeps its files in use. */
    fun owns(program: Path): Boolean = program.normalize().startsWith(directory.normalize())

    companion object {
        const val CHANNEL = "beta"
        private const val DEFAULT_VERSION = "3.0.0-beta.1"

        val current: DesktopInstallation? by lazy { find() }

        /** The version comes from the build script; Gradle runs show the one under development. */
        val app: AppBuild by lazy {
            AppBuild(System.getProperty("ledgera.version") ?: DEFAULT_VERSION, current?.build ?: 0)
        }

        internal fun find(
            property: (String) -> String? = System::getProperty,
            exists: (Path) -> Boolean = Files::isRegularFile,
        ): DesktopInstallation? {
            val launcher = property("jpackage.app-path")?.let { Path.of(it) } ?: return null
            val build = buildNumber(property("jpackage.app-version")) ?: return null
            val directory = launcher.parent ?: return null
            if (!property("os.name").orEmpty().lowercase().contains("win")) return null
            val helper = property("compose.application.resources.dir")
                ?.let { Path.of(it, "ledgera-update-helper.exe") }
                ?.takeIf(exists)
                ?: return null
            return DesktopInstallation(launcher, directory, helper, build, "windows-x64-msi")
        }

        /** `3.0.57` → 57. */
        internal fun buildNumber(packageVersion: String?): Long? =
            packageVersion?.split('.')?.takeIf { it.size == 3 }?.last()?.toLongOrNull()?.takeIf { it > 0 }
    }
}
