package app.ledgera.ui

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import app.ledgera.localization.LErrorText
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** An unknown failure keeps its technical text behind "Details", in a form and in a toast. */
class ErrorDetailsTest {
    private val failure = "sqlite: disk I/O error"

    @Test
    @Suppress("DEPRECATION")
    fun anUnknownFailureCanBeReadAndCopied() {
        var copied: String? = null
        val clipboard = object : ClipboardManager {
            override fun getText() = copied?.let(::AnnotatedString)
            override fun setText(annotatedString: AnnotatedString) { copied = annotatedString.text }
        }
        inFormScene({
            CompositionLocalProvider(LocalClipboardManager provides clipboard) {
                ErrorDetailsHost { LErrorText(failure) }
            }
        }) {
            assertTrue(shows("Unable to complete the request"))
            assertFalse(shows(failure))
            click("Details")
            assertTrue(shows(failure))
            click("Copy")
            assertEquals(failure, copied)
            assertTrue(shows("Copied"))
            click("Close")
            assertFalse(shows(failure))
        }
    }

    @Test
    fun theDetailsOutliveTheToast() {
        var message by mutableStateOf<String?>(failure)
        inFormScene({
            ToastHost(message, isError = true, Modifier.fillMaxSize(), onDismiss = { message = null }) {}
        }) {
            click("Details")
            assertEquals(null, message)
            assertFalse(shows("Unable to complete the request"))
            assertTrue(shows(failure))
        }
    }

    @Test
    fun theDetailsOutliveTheErrorOfAPage() {
        var error by mutableStateOf<String?>(failure)
        inFormScene({ StatusLine(error) }) {
            click("Details")
            error = null
            settle()
            assertFalse(shows("Unable to complete the request"))
            assertTrue(shows(failure))
        }
    }

    @Test
    fun aNoticeHasNoDetails() = inFormScene({ ToastHost("Saved", isError = false, onDismiss = {}) {} }) {
        assertTrue(shows("Saved"))
        assertFalse(shows("Details"))
    }
}
