package app.ledgera

import app.ledgera.runtime.DesktopProfile
import java.awt.Frame
import java.io.Closeable
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.channels.FileChannel
import java.nio.channels.FileLock
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardOpenOption
import kotlin.concurrent.thread

private const val LOCK_FILE_NAME = "ledgera-desktop.lock"
private const val ACTIVATION_PORT = 47321
/** Ports after [ACTIVATION_PORT] shared out among the test profiles. */
private const val PROFILE_PORTS = 1_000
private const val ACTIVATION_TOKEN = "LEDGERA_ACTIVATE"
private const val ACTIVATION_READ_TIMEOUT_MS = 1_000
/** Any process may take the foreground once. */
private const val ASFW_ANY = -1

internal object SingleInstanceSupport {
    /**
     * Returns a handle when this process may run, or null when another instance owns the
     * lock (the caller then asks it to come to the front).
     *
     * The guard is best effort: a lock file that cannot be opened (for example a shared
     * temp file left by another OS user) or an activation port that is taken never stops
     * the app from starting; it only loses the single-instance check or the activation.
     */
    fun acquire(
        lockPath: Path = defaultLockPath(),
        activationPort: Int = defaultActivationPort(),
        onActivate: () -> Unit,
    ): SingleInstanceHandle? {
        val channel = runCatching {
            Files.createDirectories(lockPath.parent)
            FileChannel.open(lockPath, StandardOpenOption.CREATE, StandardOpenOption.WRITE)
        }.getOrNull()
        val lock = channel?.let { opened ->
            val acquired = opened.tryLockOrNull()
            if (acquired == null) {
                opened.close()
                return null
            }
            acquired
        }

        val server = ActivationServer(activationPort, onActivate)
        val activation = if (runCatching { server.start() }.isSuccess) server else null
        return SingleInstanceHandle(lock, channel, activation)
    }

    fun requestActivation(port: Int = defaultActivationPort()) {
        allowForegroundWindow()
        runCatching {
            Socket().use { socket ->
                socket.connect(InetSocketAddress(InetAddress.getLoopbackAddress(), port), 250)
                socket.getOutputStream().write(ACTIVATION_TOKEN.toByteArray(Charsets.UTF_8))
                socket.getOutputStream().flush()
            }
        }
    }

    /** A test profile listens on a port of its own, so it never brings the real app to the front. */
    internal fun defaultActivationPort(profile: String? = DesktopProfile.name): Int =
        if (profile == null) ACTIVATION_PORT else ACTIVATION_PORT + 1 + profile.hashCode().mod(PROFILE_PORTS)

    /**
     * A per-user location, so two OS users never share (or block) one lock file. A test profile
     * has its own lock and runs next to the real app.
     */
    internal fun defaultLockPath(
        osName: String = System.getProperty("os.name").orEmpty(),
        env: (String) -> String? = System::getenv,
        userHome: String = System.getProperty("user.home").orEmpty(),
        tmpDir: String = System.getProperty("java.io.tmpdir").orEmpty(),
        userName: String = System.getProperty("user.name").orEmpty(),
        profile: String? = DesktopProfile.name,
    ): Path {
        val os = osName.lowercase()
        val directory = when {
            os.contains("win") -> env("LOCALAPPDATA")?.takeIf { it.isNotBlank() }?.let { Path.of(it, "Ledgera") }
            os.contains("mac") -> userHome.takeIf { it.isNotBlank() }
                ?.let { Path.of(it, "Library", "Application Support", "Ledgera") }
            else -> env("XDG_RUNTIME_DIR")?.takeIf { it.isNotBlank() }?.let { Path.of(it, "ledgera") }
                ?: userHome.takeIf { it.isNotBlank() }?.let { Path.of(it, ".cache", "ledgera") }
        } ?: Path.of(tmpDir, "ledgera-${userName.ifBlank { "user" }}")
        val folder = profile?.let { directory.resolve("test-profiles").resolve(it) } ?: directory
        return folder.resolve(LOCK_FILE_NAME)
    }
}

internal class SingleInstanceHandle(
    private val lock: FileLock?,
    private val channel: FileChannel?,
    private val activationServer: ActivationServer?,
) : Closeable {
    override fun close() {
        activationServer?.close()
        lock?.release()
        channel?.close()
    }
}

internal class ActivationServer(
    private val port: Int,
    private val onActivate: () -> Unit,
) : Closeable {
    private var serverSocket: ServerSocket? = null
    private var serverThread: Thread? = null

    fun start() {
        val socket = ServerSocket()
        socket.reuseAddress = true
        socket.bind(InetSocketAddress(InetAddress.getLoopbackAddress(), port))
        serverSocket = socket
        serverThread = thread(
            start = true,
            isDaemon = true,
            name = "ledgera-single-instance-activation",
        ) {
            listen(socket)
        }
    }

    private fun listen(socket: ServerSocket) {
        while (!socket.isClosed) {
            val client = runCatching { socket.accept() }.getOrNull() ?: break
            client.use {
                // A client that connects and sends nothing must not block activation for good.
                it.soTimeout = ACTIVATION_READ_TIMEOUT_MS
                val payload = runCatching {
                    it.getInputStream().readNBytes(ACTIVATION_TOKEN.length).toString(Charsets.UTF_8)
                }.getOrDefault("")
                if (payload == ACTIVATION_TOKEN) {
                    onActivate()
                }
            }
        }
    }

    override fun close() {
        serverSocket?.close()
        serverThread?.join(500)
    }
}

private fun FileChannel.tryLockOrNull(): FileLock? =
    runCatching { tryLock() }.getOrNull()

/**
 * Windows lets only the process the user just started bring a window to the front. This one
 * passes that right to the running instance; without it the window would only blink in the taskbar.
 */
private fun allowForegroundWindow() {
    if (!System.getProperty("os.name").orEmpty().lowercase().contains("win")) return
    runCatching {
        com.sun.jna.Function.getFunction("user32", "AllowSetForegroundWindow").invokeInt(arrayOf<Any>(ASFW_ANY))
    }
}

/** Shows the main window, restores it when minimized, and gives it the focus. */
internal fun bringToFront(window: Frame) {
    if (window.extendedState and Frame.ICONIFIED != 0) {
        window.extendedState = window.extendedState and Frame.ICONIFIED.inv()
    }
    window.isVisible = true
    window.toFront()
    window.requestFocus()
}
