package app.ledgera.analytics

import androidx.compose.foundation.layout.Column
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.use
import kotlin.test.Test
import kotlin.test.assertEquals

@OptIn(ExperimentalComposeUiApi::class)
class InfographicCardTest {
    @Test
    fun aCardWithNothingToDrawIsAsWideAsThePage() {
        var width = 0
        ImageComposeScene(400, 700) {
            Column {
                InfographicCard("Expenses by category", Modifier.onSizeChanged { width = it.width }) {
                    CategoryChart(emptyList()) {}
                }
            }
        }.use { it.render() }
        assertEquals(400, width)
    }
}
