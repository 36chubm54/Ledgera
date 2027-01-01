package app.ledgera.bridge

import app.ledgera.runtime.DefaultDatabasePath
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption
import java.nio.file.attribute.PosixFileAttributeView
import java.nio.file.attribute.PosixFilePermissions
import java.security.MessageDigest

object NativeLibraryLoader {
    private var loaded = false

    @Synchronized
    fun ensureAvailable() {
        if (loaded) {
            return
        }
        val resourceName = when {
            System.getProperty("os.name").lowercase().contains("win") -> "ledgera_engine.dll"
            System.getProperty("os.name").lowercase().contains("mac") -> "libledgera_engine.dylib"
            else -> "libledgera_engine.so"
        }
        val resourcePath = "/native/$resourceName"
        val bytes = NativeLibraryLoader::class.java.getResourceAsStream(resourcePath)
            ?.use { it.readBytes() }
            ?: error("Native Rust library not found in resources: $resourcePath")
        val targetDir = extractOnce(
            root = DefaultDatabasePath.nativeFolder(),
            fileName = resourceName,
            bytes = bytes,
        )
        System.setProperty(
            "jna.library.path",
            listOf(targetDir.toAbsolutePath().toString(), System.getProperty("jna.library.path", ""))
                .filter { it.isNotBlank() }
                .joinToString(System.getProperty("path.separator")),
        )
        warmUpEngine()
        loaded = true
    }

    /**
     * Extracts the library into `root/<content hash>/` once and reuses it on later starts,
     * instead of leaving a new temp copy behind on every launch. Copies of older builds are
     * removed best effort (a copy still loaded by a running instance stays until next time).
     * A file already there is used only when it is this very library, byte for byte.
     */
    internal fun extractOnce(root: Path, fileName: String, bytes: ByteArray): Path {
        val hash = MessageDigest.getInstance("SHA-256").digest(bytes)
            .take(8)
            .joinToString("") { "%02x".format(it) }
        val targetDir = root.resolve(hash)
        val target = targetDir.resolve(fileName)
        Files.createDirectories(targetDir)
        if (Files.getFileStore(root).supportsFileAttributeView(PosixFileAttributeView::class.java)) {
            runCatching { Files.setPosixFilePermissions(root, PosixFilePermissions.fromString("rwx------")) }
        }
        if (!holds(target, bytes)) {
            val partial = Files.createTempFile(targetDir, fileName, ".part")
            Files.write(partial, bytes)
            runCatching {
                Files.move(partial, target, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
            }.onFailure {
                // Another instance may hold the file open (Windows); its copy is identical.
                Files.deleteIfExists(partial)
                if (!holds(target, bytes)) throw it
            }
        }
        runCatching {
            Files.list(root).use { entries ->
                entries.filter { it != targetDir && Files.isDirectory(it) }.forEach { stale ->
                    runCatching { stale.toFile().deleteRecursively() }
                }
            }
        }
        return targetDir
    }

    private fun holds(file: Path, bytes: ByteArray): Boolean =
        Files.isRegularFile(file) && Files.size(file) == bytes.size.toLong() &&
            Files.readAllBytes(file).contentEquals(bytes)
}
