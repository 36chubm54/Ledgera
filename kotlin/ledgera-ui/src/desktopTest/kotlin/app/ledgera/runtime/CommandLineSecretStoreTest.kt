package app.ledgera.runtime

import app.ledgera.runtime.CommandLineSecretStore.CommandResult
import app.ledgera.runtime.CommandLineSecretStore.Platform
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class CommandLineSecretStoreTest {
    private class RecordingRunner(private val result: CommandResult?) : CommandLineSecretStore.CommandRunner {
        val calls = mutableListOf<Pair<List<String>, String?>>()
        override fun run(command: List<String>, stdin: String?): CommandResult? {
            calls += command to stdin
            return result
        }
    }

    @Test
    fun linuxSecretTravelsOnStdinNotTheCommandLine() {
        val runner = RecordingRunner(CommandResult(0, ""))
        CommandLineSecretStore(Platform.LINUX, runner, "max").save("svc", "s3cret")

        val (command, stdin) = runner.calls.single()
        assertEquals("s3cret", stdin)
        assertFalse(command.any { "s3cret" in it })
        assertEquals(listOf("secret-tool", "store"), command.take(2))
    }

    @Test
    fun macSecretTravelsOnStdinOfInteractiveSecurity() {
        val runner = RecordingRunner(CommandResult(0, ""))
        CommandLineSecretStore(Platform.MAC, runner, "max").save("svc", "s3cret")

        val (command, stdin) = runner.calls.single()
        assertEquals(listOf("security", "-i"), command)
        assertEquals("add-generic-password -U -s \"svc\" -a \"max\" -w \"s3cret\"\n", stdin)
        assertFailsWith<IllegalArgumentException> {
            CommandLineSecretStore(Platform.MAC, runner, "max").save("svc", "a\"b")
        }
    }

    @Test
    fun readMapsNotFoundAndTrimsTheNewline() {
        assertEquals(
            "key",
            CommandLineSecretStore(Platform.LINUX, RecordingRunner(CommandResult(0, "key\n"))).read("svc"),
        )
        assertNull(CommandLineSecretStore(Platform.LINUX, RecordingRunner(CommandResult(1, ""))).read("svc"))
        assertNull(CommandLineSecretStore(Platform.MAC, RecordingRunner(CommandResult(44, ""))).read("svc"))
        assertFailsWith<IllegalStateException> {
            CommandLineSecretStore(Platform.MAC, RecordingRunner(CommandResult(51, ""))).read("svc")
        }
        assertFailsWith<IllegalStateException> {
            CommandLineSecretStore(Platform.LINUX, RecordingRunner(null)).read("svc")
        }
    }

    @Test
    fun aKeyringThatFailsIsNotAMissingSecret() {
        // What secret-tool answers without a session bus: the same exit code as "nothing stored".
        val failure = CommandResult(1, "", "secret-tool: Cannot autolaunch D-Bus without X11 \$DISPLAY\n")
        val store = CommandLineSecretStore(Platform.LINUX, RecordingRunner(failure))
        assertFailsWith<IllegalStateException> { store.read("svc") }
        assertFailsWith<IllegalStateException> { store.delete("svc") }

        val warning = CommandResult(1, "", "(process:1): Gtk-WARNING: theme not found\n")
        assertNull(CommandLineSecretStore(Platform.LINUX, RecordingRunner(warning)).read("svc"))
    }

    @Test
    fun theCommandAloneIsNotAStore() {
        val folder = java.nio.file.Files.createTempDirectory("ledgera-secret-tool").toFile()
        fun answers(result: CommandResult?) =
            CommandLineSecretStore(Platform.LINUX, RecordingRunner(result), searchPath = folder.path).answers()
        val nothingStored = CommandResult(1, "")
        try {
            assertEquals(false, answers(nothingStored), "no command")
            folder.resolve("secret-tool").apply { writeText("") }.setExecutable(true)
            assertEquals(true, answers(nothingStored))
            assertEquals(false, answers(CommandResult(1, "", "secret-tool: Cannot autolaunch D-Bus without X11\n")))
            assertEquals(false, answers(null), "it hangs")
        } finally {
            folder.deleteRecursively()
        }
    }

    @Test
    fun deleteTreatsMissingSecretAsDone() {
        val linux = RecordingRunner(CommandResult(1, ""))
        CommandLineSecretStore(Platform.LINUX, linux, "max").delete("svc")
        assertEquals(listOf("secret-tool", "clear", "application", "ledgera", "service", "svc"), linux.calls.single().first)

        val mac = RecordingRunner(CommandResult(44, ""))
        CommandLineSecretStore(Platform.MAC, mac, "max").delete("svc")
        assertEquals(listOf("security", "delete-generic-password", "-s", "svc", "-a", "max"), mac.calls.single().first)

        assertFailsWith<IllegalStateException> {
            CommandLineSecretStore(Platform.LINUX, RecordingRunner(CommandResult(2, "")), "max").delete("svc")
        }
    }

    @Test
    fun aCommandThatHangsIsStoppedAfterTheTimeout() {
        if (!File("/bin/sh").canExecute()) return // Windows has its own secure storage
        val started = System.nanoTime()
        assertNull(ProcessCommandRunner(timeoutMillis = 300).run(listOf("/bin/sh", "-c", "exec sleep 20"), stdin = null))
        // The command is gone, but a child of it still holds the pipes.
        assertNull(ProcessCommandRunner(timeoutMillis = 5_000).run(listOf("/bin/sh", "-c", "sleep 20 & exit 0"), stdin = null))
        assertTrue((System.nanoTime() - started) / 1_000_000_000 < 10)
    }

    @Test
    fun aCommandGetsItsInputAndItsWholeOutputIsRead() {
        if (!File("/bin/sh").canExecute()) return
        val script = "cat; head -c 300000 /dev/zero | tr '\\0' e >&2; exit 3"
        val result = ProcessCommandRunner().run(listOf("/bin/sh", "-c", script), stdin = "secret")
        assertEquals(CommandResult(3, "secret", "e".repeat(300_000)), result)
    }
}
