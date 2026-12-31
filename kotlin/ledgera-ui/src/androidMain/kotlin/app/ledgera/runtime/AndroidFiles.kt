package app.ledgera.runtime

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PersistableBundle
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import app.ledgera.mandatory.MandatoryFileActions
import app.ledgera.operations.OperationsFileActions
import app.ledgera.reports.ReportsFileActions
import app.ledgera.settings.SettingsFileActions
import app.ledgera.ui.SaveTarget
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The file windows of the system. It hands out documents, not paths, and the engine works with
 * paths: a chosen file is read from a private copy, a saved one is written privately and copied out.
 *
 * Lives as long as the process: the system may make a new activity while its window is open.
 */
class AndroidFiles(context: Context, private val scope: CoroutineScope) {
    private val resolver = context.contentResolver
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private val folder = context.cacheDir.resolve("files")
    private var launch: ((Intent) -> Unit)? = null
    private var answer: ((Uri) -> Unit)? = null

    init {
        // Copies of a ledger: none outlives the process that made it.
        folder.deleteRecursively()
    }

    /** Connects the windows to the activity on screen. */
    @Composable
    fun Connect() {
        val launcher = rememberLauncherForActivityResult(StartActivityForResult()) { result ->
            val waiting = answer
            answer = null
            result.data?.data?.let { waiting?.invoke(it) }
        }
        DisposableEffect(launcher) {
            val connected: (Intent) -> Unit = launcher::launch
            launch = connected
            onDispose { if (launch === connected) launch = null }
        }
    }

    val operations = object : OperationsFileActions {
        override fun openImportPath(onChosen: (path: String) -> Unit) = open(onChosen)
        override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = save("operations.xlsx", TABLES, onChosen)
    }

    val mandatory = object : MandatoryFileActions {
        override fun openImportPath(onChosen: (path: String) -> Unit) = open(onChosen)
        override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = save("mandatory.xlsx", TABLES, onChosen)
    }

    val reports = object : ReportsFileActions {
        override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) =
            save("report.$extension", listOf(extension), onChosen)
    }

    val settings = object : SettingsFileActions {
        override fun openBackupPath(onChosen: (path: String) -> Unit) = open(onChosen)
        override fun saveBackupPath(protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit) {
            val extension = if (protectedCopy) "ledgera" else "json"
            save("ledgera-backup.$extension", listOf(extension), onChosen, proved = true)
        }
        override fun saveRecoveryKey(text: String, onResult: (Result<String>) -> Unit) =
            saveText("ledgera-recovery-key.txt", text, onResult)
        override fun copySecret(text: String) = runCatching {
            val clip = ClipData.newPlainText(null, text)
            // Android 13 shows what was copied; this one it hides.
            clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
            clipboard.setPrimaryClip(clip)
        }.onFailure(::log).isSuccess
    }

    // Every file is offered: apps that hand out documents often do not know the type of a table or a backup.
    private fun open(onChosen: (path: String) -> Unit) = ask(Intent(Intent.ACTION_OPEN_DOCUMENT).setType(ANY)) { uri ->
        scope.launch {
            val copy = runCatching {
                withContext(Dispatchers.IO) {
                    val file = privateFile(nameOf(uri) ?: "file")
                    val input = resolver.openInputStream(uri) ?: throw IOException("the document has no content")
                    input.use { from -> file.outputStream().use { from.copyTo(it) } }
                    file.path
                }
            }.onFailure(::log)
            // A copy that failed leaves no file: the engine then says that the file could not be read.
            onChosen(copy.getOrElse { folder.resolve(nameOf(uri) ?: "file").path })
        }
    }

    /**
     * [extensions]: the ones the engine can write; under any other name the file gets the first. [proved]: the
     * saved file is read back, for one that may soon be all that is left of a ledger.
     */
    private fun save(
        name: String,
        extensions: List<String>,
        onChosen: (SaveTarget) -> Unit,
        proved: Boolean = false,
    ) = ask(
        // Of an unknown type, or the system would add its own extension to the name.
        Intent(Intent.ACTION_CREATE_DOCUMENT).setType(UNKNOWN).putExtra(Intent.EXTRA_TITLE, name),
    ) { uri ->
        scope.launch {
            val shown = withContext(Dispatchers.IO) { nameOf(uri) } ?: name
            val extension = extensions.firstOrNull { shown.endsWith(".$it", ignoreCase = true) } ?: extensions.first()
            val file = withContext(Dispatchers.IO) { privateFile("export.$extension") }
            onChosen(
                SaveTarget(
                    path = file.path,
                    shownAs = shown,
                    deliver = {
                        withContext(Dispatchers.IO) {
                            val output = resolver.openOutputStream(uri, "wt") ?: throw IOException("the document cannot be written")
                            output.use { to -> file.inputStream().use { it.copyTo(to) } }
                            if (proved && !isSaved(file, uri)) throw IOException("the document is not what was written")
                            file.parentFile?.deleteRecursively()
                        }
                    },
                    discard = {
                        withContext(Dispatchers.IO) {
                            file.parentFile?.deleteRecursively()
                            // Created empty by the window of the system.
                            DocumentsContract.deleteDocument(resolver, uri)
                        }
                    },
                ),
            )
        }
    }

    /** Straight to the document and read back: a secret leaves no copy in the folder of the app. */
    private fun saveText(name: String, text: String, onResult: (Result<String>) -> Unit) = ask(
        Intent(Intent.ACTION_CREATE_DOCUMENT).setType("text/plain").putExtra(Intent.EXTRA_TITLE, name),
        onMissing = { onResult(Result.failure(it)) },
    ) { uri ->
        scope.launch {
            val bytes = text.toByteArray()
            onResult(
                withContext(Dispatchers.IO) {
                    runCatching {
                        val output = resolver.openOutputStream(uri, "wt") ?: throw IOException("the document cannot be written")
                        output.use { it.write(bytes) }
                        val saved = resolver.openInputStream(uri)?.use { it.readBytes() }
                        if (!bytes.contentEquals(saved)) throw IOException("the document is not what was written")
                        nameOf(uri) ?: name
                    }.onFailure {
                        log(it)
                        // Half a key in a file looks like a saved one.
                        runCatching { DocumentsContract.deleteDocument(resolver, uri) }
                    }
                },
            )
        }
    }

    private fun isSaved(file: File, uri: Uri): Boolean {
        val saved = resolver.openInputStream(uri)?.use(::digest) ?: return false
        return saved.contentEquals(file.inputStream().use(::digest))
    }

    private fun digest(input: InputStream): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            digest.update(buffer, 0, read)
        }
        return digest.digest()
    }

    private fun ask(intent: Intent, onMissing: (Throwable) -> Unit = {}, onAnswer: (Uri) -> Unit) {
        val open = launch ?: return onMissing(IllegalStateException())
        answer = onAnswer
        try {
            open(intent.addCategory(Intent.CATEGORY_OPENABLE))
        } catch (missing: ActivityNotFoundException) {
            answer = null
            log(missing)
            onMissing(missing)
        }
    }

    /** In a folder of its own, so that files of the same name do not meet. */
    private fun privateFile(name: String): File =
        folder.resolve(UUID.randomUUID().toString()).also { it.mkdirs() }.resolve(name)

    /** The name is written by another app: only its last part, never a way out of the folder. */
    private fun nameOf(uri: Uri): String? = runCatching {
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { row ->
            if (row.moveToFirst()) row.getString(0) else null
        }
    }.getOrNull()?.substringAfterLast('/')?.takeUnless { it.isBlank() || it == "." || it == ".." }

    // The type only: a message may carry the name of the file.
    private fun log(failure: Throwable) {
        Log.w("Ledgera", "file window failed: ${failure::class.java.simpleName}")
    }

    private companion object {
        const val ANY = "*/*"
        const val UNKNOWN = "application/octet-stream"
        val TABLES = listOf("xlsx", "csv")
    }
}
