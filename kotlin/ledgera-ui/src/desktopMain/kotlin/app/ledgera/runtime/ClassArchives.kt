package app.ledgera.runtime

import java.io.File
import java.io.RandomAccessFile
import java.nio.channels.FileLock
import java.nio.file.Files

/**
 * The JVM keeps the app's parsed classes in an archive next to the jars and starts faster from it
 * (class-data sharing, set up in `build.gradle.kts`). The archive has to be recorded on this
 * machine, and a JVM that records runs three times slower, so once the first screen is up
 * [refresh] starts the app a second time only for that: with no window and no ledger it loads
 * the classes listed in [RESOURCE], and the JVM writes the archive as it exits.
 *
 * Every build names its own archive, so an update leaves the previous one behind, about 40 MB;
 * [refresh] deletes those. Nothing here may fail the app.
 */
object ClassArchives {
    /** Set by the launcher config of an installed Windows build to this build's archive. */
    const val PROPERTY = "ledgera.classArchive"
    const val RESOURCE = "archive-classes.txt"

    private const val RECORDING_ENV = "LEDGERA_RECORD_CLASSES"
    private const val LOCK_FILE = "ledgera-class-archive.lock"
    private val archiveName = Regex("""ledgera-[0-9a-f]+\.jsa""")

    /** True in the background process that only records the archive. */
    fun isRecording(): Boolean = System.getenv(RECORDING_ENV) != null

    // Held by the recording process until it ends, which is after the JVM has written the archive.
    private var recordingLock: FileLock? = null

    /** Loads, but does not initialize, every listed class for the JVM to record. */
    fun loadClasses() {
        recordingLock = runCatching { lockRecording() }.getOrNull()
        val loader = ClassArchives::class.java.classLoader
        val names = loader.getResourceAsStream(RESOURCE)
            ?.use { StartupClassPreloader.classNames(it.readBytes().decodeToString()) }
            .orEmpty()
        for (name in names) {
            try {
                Class.forName(name, false, loader)
            } catch (_: Throwable) {
                // A renamed or removed class only means the list is stale.
            }
        }
    }

    /** Deletes the archives of earlier builds and records this build's one when it is missing. */
    fun refresh() {
        runCatching {
            val archive = File(System.getProperty(PROPERTY) ?: return)
            deleteStale(archive)
            // The app may be restarted while the first start's recording is still running.
            val free = lockRecording()?.also { it.channel().close() } != null
            if (free && needsRecording(archive)) record(archive)
        }
    }

    /** Deletes the archives of earlier builds next to [current]; returns the deleted files. */
    fun deleteStale(current: File): List<File> =
        current.absoluteFile.parentFile.listFiles().orEmpty()
            .filter { it.isFile && archiveName.matches(it.name) && it.name != current.name }
            .filter(::delete)

    /**
     * True when [archive] is missing, or was cut short, and can be written. The JVM writes the
     * header last, so an interrupted recording leaves a file that starts with zeros.
     */
    fun needsRecording(archive: File): Boolean {
        if (!Files.isWritable(archive.absoluteFile.parentFile.toPath())) return false
        if (!archive.exists()) return true
        val header = archive.inputStream().use { it.readNBytes(Int.SIZE_BYTES) }
        return header.all { it == 0.toByte() } && delete(archive)
    }

    /** Null while another process is recording. */
    private fun lockRecording(): FileLock? {
        val channel = RandomAccessFile(File(System.getProperty("java.io.tmpdir"), LOCK_FILE), "rw").channel
        return channel.tryLock() ?: null.also { channel.close() }
    }

    // The JVM writes archives read-only, and Windows does not delete such files.
    private fun delete(file: File): Boolean = file.setWritable(true) && file.delete()

    /**
     * The JVM of this installation without the app's launcher: the launcher config asks for the
     * splash image, which would stay on screen until the recording ends.
     */
    fun recordingCommand(archive: String): List<String> = listOf(
        File(System.getProperty("java.home"), "bin/javaw.exe").path,
        "-XX:+AutoCreateSharedArchive",
        "-XX:SharedArchiveFile=$archive",
        // The JVM accepts the archive only for the class path it was recorded with.
        "-cp", System.getProperty("java.class.path"),
        "app.ledgera.MainKt",
    )

    private fun record(archive: File) {
        ProcessBuilder(recordingCommand(archive.path))
            .redirectOutput(ProcessBuilder.Redirect.DISCARD)
            .redirectError(ProcessBuilder.Redirect.DISCARD)
            .apply { environment()[RECORDING_ENV] = "1" }
            .start()
    }
}
