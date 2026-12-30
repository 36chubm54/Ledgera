package app.ledgera.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertTrue

/** The title of a card with buttons stays at its top, beside one line of them or above several. */
class SectionCardTest {
    private val labels = listOf("Pay", "Write off", "Close", "Edit", "Delete debt")

    @Test
    fun buttonsThatWrapGoUnderTheTitle() = (300..560 step 20).forEach { width ->
        card(width.dp) {
            val tops = labels.map { boundsOf(it).top }
            val oneLine = tops.distinct().size == 1
            assertTrue(oneLine || boundsOf("History").bottom <= tops.min(), "at $width")
        }
    }

    @Test
    fun buttonsThatFitStayBesideTheTitle() = card(900.dp) {
        val title = boundsOf("History")
        labels.forEach { assertTrue(boundsOf(it).top < title.bottom && boundsOf(it).left > title.right, it) }
    }

    private fun card(width: Dp, check: FormScene.() -> Unit) = inFormScene({
        Box(Modifier.width(width)) {
            SectionCard("History", actions = { labels.forEach { Button(onClick = {}) { Text(it) } } }) {}
        }
    }, check = check)
}
