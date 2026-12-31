package app.ledgera.settings

import androidx.compose.foundation.layout.Column
import app.ledgera.ui.SaveTarget
import app.ledgera.ui.inFormScene
import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** The key is shown once: a button that keeps it either does so or says that it could not. */
class RecoveryKeyContentTest {
    private val key = "AAAA-BBBB"

    private class Files(val copies: Boolean = true, val saved: Result<String>?) : SettingsFileActions {
        var copied: String? = null
        var written: String? = null
        override fun openBackupPath(onChosen: (path: String) -> Unit) = Unit
        override fun saveBackupPath(protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit) = Unit
        override fun saveRecoveryKey(text: String, onResult: (Result<String>) -> Unit) {
            written = text
            saved?.let(onResult)
        }
        override fun copySecret(text: String) = copies.also { if (it) copied = text }
    }

    private fun press(files: Files, button: String): List<Pair<String?, String?>> {
        val told = mutableListOf<Pair<String?, String?>>()
        inFormScene({
            Column {
                RecoveryKeyContent(key, "warning", listOf(key), files) { path, error -> told += path to error }
            }
        }) {
            click(button)
            if (files.copied != null) assertTrue(shows("Copied"))
        }
        return told
    }

    @Test
    fun theKeyIsCopied() {
        val files = Files(saved = null)
        assertEquals(emptyList(), press(files, "Copy"))
        assertEquals(key, files.copied)
    }

    @Test
    fun aFailedCopyIsTold() {
        assertEquals(listOf<Pair<String?, String?>>(null to "The recovery key could not be copied"), press(Files(copies = false, saved = null), "Copy"))
    }

    @Test
    fun theFileHoldsTheKeyAndItsNameIsTold() {
        val files = Files(saved = Result.success("key.txt"))
        assertEquals(listOf<Pair<String?, String?>>("key.txt" to null), press(files, "Save to file"))
        assertTrue(key in files.written.orEmpty().lines())
    }

    @Test
    fun aFailedFileIsToldAndACancelledOneIsNot() {
        assertEquals(
            listOf<Pair<String?, String?>>(null to "The recovery key could not be saved to the file"),
            press(Files(saved = Result.failure(IOException())), "Save to file"),
        )
        assertEquals(emptyList(), press(Files(saved = null), "Save to file"))
    }
}
