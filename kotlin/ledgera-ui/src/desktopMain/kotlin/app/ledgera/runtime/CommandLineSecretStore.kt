package app.ledgera.runtime

import java.io.File
import java.nio.charset.StandardCharsets
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

/**
 * Secure storage on Linux (libsecret through `secret-tool`) and macOS (Keychain through
 * `security`). The secret never goes on a command line: `secret-tool store` reads it from
 * stdin, and macOS gets the `add-generic-password` command on stdin of `security -i`.
 */
internal class CommandLineSecretStore(
    private val platform: Platform,
    private val runner: CommandRunner = ProcessCommandRunner,
    private val userName: String = System.getProperty("user.name").orEmpty(),
) {
    enum class Platform { LINUX, MAC }

    fun interface CommandRunner {
        /** Runs [command] with [stdin], returning the exit code and output, or null if it cannot start. */
        fun run(command: List<String>, stdin: String?): CommandResult?
    }

    data class CommandResult(val exitCode: Int, val stdout: String, val stderr: String = "")

    val isAvailable: Boolean
        get() = when (platform) {
            Platform.LINUX -> isOnPath("secret-tool")
            Platform.MAC -> isOnPath("security")
        }

    /** The stored secret, or null when nothing is stored. Throws when the store fails. */
    fun read(service: String): String? {
        val result = runner.run(readCommand(service), stdin = null)
            ?: error("Secure storage is not reachable")
        return when {
            result.exitCode == 0 -> result.stdout.trimEnd('\n', '\r').ifEmpty { null }
            isNotFound(result) -> null
            else -> error("Secure storage request failed (exit ${result.exitCode})")
        }
    }

    fun save(service: String, secret: String) {
        val (command, stdin) = saveCommand(service, secret)
        val result = runner.run(command, stdin) ?: error("Secure storage is not reachable")
        check(result.exitCode == 0) { "Secure storage refused the credential (exit ${result.exitCode})" }
    }

    /** Removes the stored secret; nothing stored is not an error. */
    fun delete(service: String) {
        val result = runner.run(deleteCommand(service), stdin = null) ?: error("Secure storage is not reachable")
        check(result.exitCode == 0 || isNotFound(result)) {
            "Secure storage refused to remove the credential (exit ${result.exitCode})"
        }
    }

    internal fun deleteCommand(service: String): List<String> = when (platform) {
        Platform.LINUX -> listOf("secret-tool", "clear", "application", "ledgera", "service", service)
        Platform.MAC -> listOf("security", "delete-generic-password", "-s", service, "-a", userName)
    }

    internal fun readCommand(service: String): List<String> = when (platform) {
        Platform.LINUX -> listOf("secret-tool", "lookup", "application", "ledgera", "service", service)
        Platform.MAC -> listOf("security", "find-generic-password", "-s", service, "-a", userName, "-w")
    }

    internal fun saveCommand(service: String, secret: String): Pair<List<String>, String> {
        require(secret.none { it == '\n' || it == '\r' }) { "Credential cannot contain line breaks" }
        return when (platform) {
            Platform.LINUX -> listOf(
                "secret-tool", "store", "--label", "Ledgera $service",
                "application", "ledgera", "service", service,
            ) to secret
            Platform.MAC -> {
                // `security -i` splits on spaces and honours double quotes without escapes.
                require('"' !in secret && '\\' !in secret) {
                    "Credential cannot contain quotes or backslashes on macOS"
                }
                val line = listOf("add-generic-password", "-U", "-s", quoted(service), "-a", quoted(userName), "-w", quoted(secret))
                    .joinToString(" ")
                listOf("security", "-i") to line + "\n"
            }
        }
    }

    private fun quoted(value: String): String = "\"" + value + "\""

    // secret-tool exits 1 both when nothing matches and when the keyring cannot be reached or stays
    // locked; only a failure is explained on stderr. `security` exits 44 (errSecItemNotFound).
    private fun isNotFound(result: CommandResult): Boolean = when (platform) {
        Platform.LINUX -> result.exitCode == 1 && result.stderr.lineSequence().none { it.startsWith("secret-tool: ") }
        Platform.MAC -> result.exitCode == 44
    }

    private fun isOnPath(tool: String): Boolean =
        System.getenv("PATH").orEmpty().split(File.pathSeparator)
            .any { directory -> directory.isNotBlank() && File(directory, tool).canExecute() }

    companion object {
        fun forCurrentOs(): CommandLineSecretStore? {
            val os = System.getProperty("os.name").orEmpty().lowercase()
            return when {
                os.contains("mac") -> CommandLineSecretStore(Platform.MAC)
                os.contains("linux") -> CommandLineSecretStore(Platform.LINUX)
                else -> null
            }
        }
    }
}

internal object ProcessCommandRunner : CommandLineSecretStore.CommandRunner {
    override fun run(command: List<String>, stdin: String?): CommandLineSecretStore.CommandResult? {
        val process = runCatching { ProcessBuilder(command).start() }.getOrNull() ?: return null
        // Read next to stdout: a full pipe would stop the command.
        val stderr = CompletableFuture.supplyAsync {
            process.errorStream.use { it.readBytes().toString(StandardCharsets.UTF_8) }
        }
        process.outputStream.use { input ->
            if (stdin != null) input.write(stdin.toByteArray(StandardCharsets.UTF_8))
        }
        val stdout = process.inputStream.use { it.readBytes().toString(StandardCharsets.UTF_8) }
        if (!process.waitFor(10, TimeUnit.SECONDS)) {
            process.destroyForcibly()
            return null
        }
        return CommandLineSecretStore.CommandResult(process.exitValue(), stdout, stderr.join())
    }
}
