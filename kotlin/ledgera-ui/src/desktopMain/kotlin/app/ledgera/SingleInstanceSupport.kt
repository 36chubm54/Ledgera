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
import java.nio.file.StandardCopyOption
import java.nio.file.StandardOpenOption
import java.security.SecureRandom
import kotlin.concurrent.thread

private const val LOCK_FILE_NAME = "ledgera-desktop.lock"
/** Next to the lock: the port and the secret word of the instance that holds it. */
private const val ACTIVATION_FILE_NAME = "ledgera-desktop.activation"
private const val ACTIVATION_TOKEN_BYTES = 16
/** The instance that has just taken the lock may not listen yet. */
private const val ACTIVATION_ATTEMPTS = 10
private const val ACTIVATION_RETRY_MS = 100L
private const val ACTIVATION_READ_TIMEOUT_MS = 1_000
/** Any process may take the foreground once. */
private const val ASFW_ANY = -1

internal object SingleInstanceSupport {
    /**
     * Returns a handle when this process may run, or null when another instance owns the
     * lock (the caller then asks it to come to the front).
     *
     * The guard is best effort: a lock file that cannot be opened (for example a shared
     * temp file left by another OS user) or an activation file that cannot be written never
     * stops the app from starting; it only loses the single-instance check or the activation.
     */
    fun acquire(
        lockPath: Path = defaultLockPath(),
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

        val server = ActivationServer(activationFile(lockPath), onActivate)
        val activation = if (runCatching { server.start() }.isSuccess) server else null
        return SingleInstanceHandle(lock, channel, activation)
    }

    /**
     * Asks the instance that holds [lockPath] for its window. Its port is read from a file of the
     * same OS user, so nobody else's Ledgera comes to the front. True when the request was sent.
     */
    fun requestActivation(lockPath: Path = defaultLockPath()): Boolean {
        allowForegroundWindow()
        repeat(ACTIVATION_ATTEMPTS) { attempt ->
            if (attempt > 0) Thread.sleep(ACTIVATION_RETRY_MS)
            val sent = runCatching {
                val (port, token) = Files.readString(activationFile(lockPath)).trim().split(' ')
                Socket().use { socket ->
                    socket.connect(InetSocketAddress(InetAddress.getLoopbackAddress(), port.toInt()), 250)
                    socket.getOutputStream().write(token.toByteArray(Charsets.UTF_8))
                    socket.getOutputStream().flush()
                }
            }.isSuccess
            if (sent) return true
        }
        return false
    }

    internal fun activationFile(lockPath: Path): Path = lockPath.resolveSibling(ACTIVATION_FILE_NAME)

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

/**
 * Waits for a second launch. The system picks the port, so users of one computer and test
 * profiles never meet on it; [file] tells the second launch the port and the word to send.
 */
internal class ActivationServer(
    private val file: Path,
    private val onActivate: () -> Unit,
) : Closeable {
    private val token = ByteArray(ACTIVATION_TOKEN_BYTES).also(SecureRandom()::nextBytes)
        .joinToString("") { "%02x".format(it) }
    private var serverSocket: ServerSocket? = null
    private var serverThread: Thread? = null

    fun start() {
        // One left by a run that crashed names a port that may be somebody else's now.
        Files.deleteIfExists(file)
        val socket = ServerSocket(0, 0, InetAddress.getLoopbackAddress())
        try {
            val written = file.resolveSibling("${file.fileName}.new")
            Files.writeString(written, "${socket.localPort} $token")
            Files.move(written, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        } catch (error: Exception) {
            socket.close()
            throw error
        }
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
                    it.getInputStream().readNBytes(token.length).toString(Charsets.UTF_8)
                }.getOrDefault("")
                if (payload == token) {
                    onActivate()
                }
            }
        }
    }

    override fun close() {
        // Before the lock is released: the next instance writes its own.
        if (serverSocket != null) runCatching { Files.deleteIfExists(file) }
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
