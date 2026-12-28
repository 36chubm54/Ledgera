package app.ledgera.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalPhoneLayout

/** A field that takes an amount, a rate or a percent opens the digits of an on-screen keyboard. */
internal val AmountKeyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal)

/** [this] for a dialog over the whole screen, which keeps clear of the system bars by itself. */
internal expect fun DialogProperties.fullScreen(): DialogProperties

/** Makes the icons of the system bars readable over the full-screen dialog it is called in. */
@Composable
internal expect fun ContrastingSystemBars()

/**
 * A form: a dialog on the desktop, the whole screen on a phone, where the fields scroll between the
 * title and the buttons and the buttons stay above the keyboard. Questions and short messages stay
 * an [AlertDialog] everywhere.
 *
 * [text] scrolls by itself.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun FormDialog(
    onDismissRequest: () -> Unit,
    properties: DialogProperties,
    title: @Composable () -> Unit,
    text: @Composable () -> Unit,
    confirmButton: @Composable () -> Unit,
    dismissButton: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (!LocalPhoneLayout.current) {
        AlertDialog(
            onDismissRequest = onDismissRequest,
            modifier = modifier,
            properties = properties,
            title = title,
            text = text,
            confirmButton = confirmButton,
            dismissButton = dismissButton,
        )
        return
    }
    Dialog(onDismissRequest, properties.fullScreen()) {
        ContrastingSystemBars()
        Surface(modifier.fillMaxSize()) {
            Column(Modifier.safeDrawingPadding()) {
                Box(Modifier.padding(horizontal = LedgeraSpacing.page, vertical = LedgeraSpacing.md)) {
                    ProvideTextStyle(MaterialTheme.typography.titleLarge, title)
                }
                // The minimum width goes on to the form, so its fields reach both edges.
                Box(
                    Modifier.weight(1f).fillMaxWidth().padding(horizontal = LedgeraSpacing.page),
                    propagateMinConstraints = true,
                ) {
                    ProvideTextStyle(MaterialTheme.typography.bodyMedium, text)
                }
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                FlowRow(
                    Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.page, vertical = LedgeraSpacing.sm),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Row { dismissButton() }
                    Row { confirmButton() }
                }
            }
        }
    }
}

/** The tallest a form grows in its dialog; on a phone it has the screen. */
@Composable
internal fun Modifier.formMaxHeight(max: Dp): Modifier = if (LocalPhoneLayout.current) this else heightIn(max = max)

/** What to call a file to import: on Android its path is that of a private copy. */
internal expect fun chosenFileLabel(path: String): String
