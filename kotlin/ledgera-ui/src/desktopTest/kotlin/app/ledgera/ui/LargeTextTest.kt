package app.ledgera.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.settings.ExchangeRateCredentialDialog
import app.ledgera.settings.JoinSyncGroupDialog
import app.ledgera.theme.isPhoneWindow
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class LargeTextTest {
    @Test
    fun aFigureThatDoesNotFitIsDrawnSmallerOnOneLine() = inFormScene({
        Box(Modifier.width(60.dp)) { Text(FIGURE, Modifier.shrinkToFit(), softWrap = false) }
    }) {
        val shown = boundsOf(FIGURE)
        assertTrue(shown.width <= 60.5f, "$shown")
        assertTrue(shown.height < 16f, "$shown")
    }

    @Test
    fun aFigureThatFitsKeepsItsSize() = inFormScene({
        Box(Modifier.width(400.dp)) { Text(FIGURE, Modifier.shrinkToFit(), softWrap = false) }
    }) {
        assertTrue(boundsOf(FIGURE).height >= 16f)
    }

    @Test
    fun theWordsOfASwitchAndOfATickSwitchThem() = inFormScene({
        var on by remember { mutableStateOf(false) }
        var ticked by remember { mutableStateOf(false) }
        SwitchLine(on, { on = it }) { Text("Sync") }
        CheckRow("Repeat", ticked) { ticked = it }
        Text("on=$on ticked=$ticked")
    }) {
        click("Sync")
        assertTrue(shows("on=true ticked=false"))
        click("Repeat")
        assertTrue(shows("on=true ticked=true"))
    }

    @Test
    fun aPhoneOnItsSideIsStillAPhone() {
        assertTrue(isPhoneWindow(412, 892))
        assertTrue(isPhoneWindow(915, 412))
        assertFalse(isPhoneWindow(1280, 800))
        assertFalse(isPhoneWindow(800, 1280))
    }

    /** As above an open keyboard with the largest text of the system: the form scrolls, its fields stay whole. */
    @Test
    fun fieldsKeepTheirHeightWhenLittleRoomIsLeft() {
        val forms = listOf<@Composable () -> Unit>(
            { JoinSyncGroupDialog(null, busy = false, loading = null, cancelling = false, onCancelLoad = {}, error = null, onJoin = { _, _ -> }, onDismiss = {}) },
            { ExchangeRateCredentialDialog("missing", loading = false, error = null, onSave = {}, onCancel = {}) },
        )
        for (form in forms) inFormScene(form, height = 280) {
            assertTrue(fieldHeights().all { it >= 56 }, "${fieldHeights()}")
        }
    }

    private companion object {
        const val FIGURE = "12 345 678 901,00"
    }
}
