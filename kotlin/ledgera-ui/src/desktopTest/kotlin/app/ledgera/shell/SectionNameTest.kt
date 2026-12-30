package app.ledgera.shell

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertTrue

class SectionNameTest {
    private val style = TextStyle(fontSize = 24.sp, lineHeight = 28.sp)

    @Test
    fun aLongWordIsDrawnSmallerInsteadOfBreaking() = inFormScene({
        Box(Modifier.width(100.dp)) { SectionName("Distribution", style, maxLines = 2) }
    }) {
        assertTrue(boundsOf("Distribution").height < 40f, "${boundsOf("Distribution")}")
    }

    @Test
    fun twoWordsTakeTwoLines() = inFormScene({
        Box(Modifier.width(100.dp)) { SectionName("Control panel", style, maxLines = 2) }
    }) {
        assertTrue(boundsOf("Control panel").height >= 56f, "${boundsOf("Control panel")}")
    }
}
