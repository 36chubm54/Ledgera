package app.ledgera.runtime

/**
 * Whether the Linux desktop is in dark mode. The freedesktop portal answers on GNOME, KDE and
 * others; GNOME's own settings are asked where there is no portal or it has no preference.
 */
internal class LinuxTheme(
    private val runner: CommandLineSecretStore.CommandRunner = ProcessCommandRunner(),
) {
    fun isDark(): Boolean =
        when (portalScheme()) {
            1 -> true
            2 -> false
            else -> gsetting("color-scheme").contains("dark") || gsetting("gtk-theme").lowercase().contains("dark")
        }

    /** 1 is dark, 2 is light, 0 is no preference; null without a portal. */
    private fun portalScheme(): Int? =
        run(PORTAL_COMMAND)?.let { PORTAL_ANSWER.find(it) }?.groupValues?.get(1)?.toIntOrNull()

    private fun gsetting(key: String): String =
        run(listOf("gsettings", "get", "org.gnome.desktop.interface", key)).orEmpty()

    private fun run(command: List<String>): String? =
        runner.run(command, stdin = null)?.takeIf { it.exitCode == 0 }?.stdout

    private companion object {
        val PORTAL_COMMAND = listOf(
            "gdbus", "call", "--session", "--timeout", "1",
            "--dest", "org.freedesktop.portal.Desktop",
            "--object-path", "/org/freedesktop/portal/desktop",
            "--method", "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance", "color-scheme",
        )
        val PORTAL_ANSWER = Regex("uint32 (\\d+)")
    }
}
