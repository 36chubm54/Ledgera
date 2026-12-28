package app.ledgera.runtime

import java.io.File
import java.io.InputStream
import java.nio.charset.StandardCharsets
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Secure storage on Linux (libsecret through `secret-tool`) and macOS (Keychain through
 * `security`). The secret never goes on a command line: `secret-tool store` reads it from
 * stdin, and macOS gets the `add-generic-password` command on stdin of `security -i`.
 */
internal class CommandLineSecretStore(
    private val platform: Platform,
    private val runner: CommandRunner = ProcessCommandRunner(KEYRING_TIMEOUT_MILLIS),
    private val userName: String = System.getProperty("user.name").orEmpty(),
    private val searchPath: String = System.getenv("PATH").orEmpty(),
) {
    enum class Platform { LINUX, MAC }

    fun interface CommandRunner {
        /** Runs [command] with [stdin], returning the exit code and output, or null if it cannot start or takes too long. */
        fun run(command: List<String>, stdin: String?): CommandResult?
    }

    data class CommandResult(val exitCode: Int, val stdout: String, val stderr: String = "")

    /** The command is there; see [answers]. */
    val isAvailable: Boolean
        get() = when (platform) {
            Platform.LINUX -> isOnPath("secret-tool")
            Platform.MAC -> isOnPath("security")
        }

    /**
     * Whether a keyring stands behind the command: `secret-tool` is often installed without one.
     * Asks for something that is never stored, so a locked keyring does not ask for its password.
     */
    fun answers(): Boolean = isAvailable && runCatching { read("ledgera.probe") }.isSuccess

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
        searchPath.split(File.pathSeparator)
            .any { directory -> directory.isNotBlank() && File(directory, tool).canExecute() }

    companion object {
        /** A locked keyring asks for its password first: long enough to type it, not for ever. */
        private const val KEYRING_TIMEOUT_MILLIS = 60_000L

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

/** Runs a command and stops waiting for it after [timeoutMillis]. */
internal class ProcessCommandRunner(
    private val timeoutMillis: Long = 10_000,
) : CommandLineSecretStore.CommandRunner {
    override fun run(command: List<String>, stdin: String?): CommandLineSecretStore.CommandResult? {
        val process = runCatching { ProcessBuilder(command).start() }.getOrNull() ?: return null
        // Both are read beside the wait: a full pipe would stop the command, and reading here
        // would last as long as the command does, whatever the timeout.
        val stdout = readInBackground(process.inputStream)
        val stderr = readInBackground(process.errorStream)
        process.outputStream.use { input ->
            if (stdin != null) input.write(stdin.toByteArray(StandardCharsets.UTF_8))
        }
        if (!process.waitFor(timeoutMillis, TimeUnit.MILLISECONDS)) {
            process.destroyForcibly()
            return null
        }
        // A child the command left behind may keep the pipes open after it.
        return runCatching {
            CommandLineSecretStore.CommandResult(
                process.exitValue(),
                stdout.get(OUTPUT_WAIT_MILLIS, TimeUnit.MILLISECONDS),
                stderr.get(OUTPUT_WAIT_MILLIS, TimeUnit.MILLISECONDS),
            )
        }.getOrNull()
    }

    // Its own thread: one stuck on a hung command must not take a place in a shared pool.
    private fun readInBackground(stream: InputStream): CompletableFuture<String> {
        val text = CompletableFuture<String>()
        thread(isDaemon = true, name = "ledgera-command-output") {
            runCatching { stream.use { it.readBytes().toString(StandardCharsets.UTF_8) } }
                .onSuccess(text::complete)
                .onFailure(text::completeExceptionally)
        }
        return text
    }

    private companion object {
        const val OUTPUT_WAIT_MILLIS = 2_000L
    }
}
