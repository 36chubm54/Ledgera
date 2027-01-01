package app.ledgera.runtime

import android.app.Activity
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Intent
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Bundle
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import app.ledgera.ui.SaveTarget
import java.io.File
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf

private const val AUTHORITY = "documents.test"

/** Hands out one document, as another app would. */
internal class OneDocument : ContentProvider() {
    lateinit var file: File
    var name: String? = "document"
    /** What is written is lost, as on a full disk of a cloud. */
    var loses = false
    var deleted = false

    override fun onCreate() = true
    override fun query(uri: Uri, columns: Array<out String>?, where: String?, args: Array<out String>?, order: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME)).apply { addRow(arrayOf(name)) }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val target = if (loses && 'w' in mode) file.resolveSibling("lost") else file
        return ParcelFileDescriptor.open(target, ParcelFileDescriptor.parseMode(mode))
    }

    override fun call(method: String, arg: String?, extras: Bundle?): Bundle {
        if (method == "android:deleteDocument") deleted = file.delete()
        return Bundle()
    }

    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, where: String?, args: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<out String>?) = 0
}

@RunWith(RobolectricTestRunner::class)
class AndroidFilesTest {
    private val context = RuntimeEnvironment.getApplication()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val own = context.cacheDir.resolve("files")
    private val uri = Uri.parse("content://$AUTHORITY/document/1")
    private val document = Robolectric.buildContentProvider(OneDocument::class.java).create(AUTHORITY).get()
    private lateinit var files: AndroidFiles
    private lateinit var activity: ComponentActivity

    @BeforeTest
    fun open() {
        document.file = context.filesDir.resolve("document").apply { writeText("") }
        own.resolve("old").mkdirs()
        own.resolve("old/ledger.json").writeText("a copy of the process before")
        files = AndroidFiles(context, scope)
        activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        activity.setContent { files.Connect() }
        shadowOf(Looper.getMainLooper()).idle()
    }

    @AfterTest
    fun close() = scope.cancel()

    /** The person chose the document in the window of the system. */
    private fun choose(): Intent {
        val asked = shadowOf(activity).nextStartedActivityForResult
        shadowOf(activity).receiveResult(asked.intent, Activity.RESULT_OK, Intent().setData(uri))
        return asked.intent
    }

    private fun <T : Any> await(read: () -> T?): T {
        val end = System.nanoTime() + 10_000_000_000
        while (System.nanoTime() < end) {
            shadowOf(Looper.getMainLooper()).idle()
            read()?.let { return it }
            Thread.sleep(5)
        }
        error("nothing came")
    }

    private fun <T : Any> answer(ask: ((T) -> Unit) -> Unit): Pair<T, Intent> {
        var got: T? = null
        ask { got = it }
        val intent = choose()
        return await { got } to intent
    }

    /** As the screens save: the engine writes the file, then it goes to the document. */
    private fun save(target: SaveTarget, text: String) = runBlocking(Dispatchers.IO) {
        target.write { File(it).writeText(text) }
    }

    private fun copies() = own.walk().filter { it.isFile }.toList()

    @Test
    fun copiesOfAnEarlierProcessAreRemoved() = assertEquals(emptyList(), copies())

    @Test
    fun aChosenFileIsReadFromAPrivateCopyUnderItsName() {
        document.file.writeText("date,amount")
        document.name = "January.csv"
        val (path, intent) = answer(files.operations::openImportPath)
        assertEquals(Intent.ACTION_OPEN_DOCUMENT, intent.action)
        assertEquals("January.csv", File(path).name)
        assertEquals("date,amount", File(path).readText())
        assertTrue(File(path).startsWith(own))
    }

    @Test
    fun aNameFromAnotherAppDoesNotLeadOutOfTheFolder() {
        for (name in listOf("../../ledger.db", "..", "/data/ledger.db", " ", null)) {
            document.name = name
            val (path, _) = answer(files.operations::openImportPath)
            assertEquals(own.canonicalFile, File(path).canonicalFile.parentFile?.parentFile, "$name")
        }
    }

    @Test
    fun aSavedTableGetsTheFormatOfItsName() {
        for ((name, extension) in listOf("my.CSV" to "csv", "my.xlsx" to "xlsx", "my" to "xlsx", "my.txt" to "xlsx")) {
            document.name = name
            val (target, _) = answer(files.operations::saveExportPath)
            assertEquals(extension, File(target.path).extension, name)
            assertEquals(name, target.shownAs)
        }
    }

    @Test
    fun aSavedBackupGoesToTheDocumentAndLeavesNoCopy() {
        document.name = "ledgera-backup.json"
        document.file.writeText("something longer that was there before")
        val (target, _) = answer<SaveTarget> { files.settings.saveBackupPath(false, it) }
        save(target, "{}")
        assertEquals("{}", document.file.readText())
        assertEquals(emptyList(), copies())
    }

    /** The backup may be all that is left of a ledger: it counts as saved once it is read back. */
    @Test
    fun aBackupThatIsNotInTheDocumentIsAFailure() {
        document.loses = true
        context.filesDir.resolve("lost").writeText("")
        val (target, _) = answer<SaveTarget> { files.settings.saveBackupPath(true, it) }
        assertFails { save(target, "sealed") }
        assertTrue(document.deleted)
    }

    @Test
    fun aSaveThatFailsLeavesNoEmptyDocument() {
        val (target, _) = answer<SaveTarget> { files.reports.saveReportPath("pdf", it) }
        assertFails {
            runBlocking(Dispatchers.IO) {
                target.write {
                    File(it).writeText("half")
                    error("the engine failed")
                }
            }
        }
        assertTrue(document.deleted)
        assertEquals(emptyList(), copies())
    }

    @Test
    fun aRecoveryKeyGoesStraightToTheDocument() {
        document.name = "key.txt"
        val (saved, _) = answer<Result<String>> { files.settings.saveRecoveryKey("not a real key", it) }
        assertEquals("key.txt", saved.getOrThrow())
        assertEquals("not a real key", document.file.readText())
        assertEquals(emptyList(), copies())
    }

    @Test
    fun aRecoveryKeyThatWasNotSavedIsReportedAndItsFileRemoved() {
        document.loses = true
        context.filesDir.resolve("lost").writeText("")
        val (saved, _) = answer<Result<String>> { files.settings.saveRecoveryKey("not a real key", it) }
        assertTrue(saved.isFailure)
        assertTrue(document.deleted)
    }

    @Test
    fun aCopiedSecretIsHiddenFromThePreview() {
        assertTrue(files.settings.copySecret("not a real key"))
        val clip = assertNotNull(context.getSystemService(ClipboardManager::class.java).primaryClip)
        assertEquals("not a real key", clip.getItemAt(0).text)
        assertTrue(clip.description.extras.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE))
        assertFalse(clip.description.label == "not a real key")
    }
}
