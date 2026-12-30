package app.ledgera.runtime

import com.sun.jna.Function
import com.sun.jna.ptr.IntByReference

/** Whether the person turned animations off in the settings of the system. False when it cannot say. */
internal class ReducedMotion(
    private val system: String = System.getProperty("os.name").orEmpty(),
    private val runner: CommandLineSecretStore.CommandRunner = ProcessCommandRunner(),
) {
    fun isAsked(): Boolean = runCatching {
        when {
            system.startsWith("Windows") -> !windowsAnimates()
            system.startsWith("Mac") -> answer("defaults", "read", "com.apple.universalaccess", "reduceMotion") == "1"
            else -> answer("gsettings", "get", "org.gnome.desktop.interface", "enable-animations") == "false"
        }
    }.getOrDefault(false)

    private fun windowsAnimates(): Boolean {
        val on = IntByReference(1)
        val known = Function.getFunction("user32", "SystemParametersInfoW")
            .invokeInt(arrayOf<Any>(SPI_GETCLIENTAREAANIMATION, 0, on, 0))
        return known == 0 || on.value != 0
    }

    private fun answer(vararg command: String): String? =
        runner.run(command.toList(), stdin = null)?.takeIf { it.exitCode == 0 }?.stdout?.trim()

    private companion object {
        const val SPI_GETCLIENTAREAANIMATION = 0x1042
    }
}
