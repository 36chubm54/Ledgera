package app.ledgera.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Surface
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalFullScreenForms

/** A field that takes an amount, a rate or a percent opens the digits of an on-screen keyboard. */
internal val AmountKeyboard = KeyboardOptions(keyboardType = KeyboardType.Decimal)

/** [this] for a dialog over the whole screen, which keeps clear of the system bars by itself. */
internal expect fun DialogProperties.fullScreen(): DialogProperties

/** Makes the icons of the system bars readable over the full-screen dialog or the app it is called in. */
@Composable
internal expect fun ContrastingSystemBars()

/**
 * A form: a dialog on the desktop, the whole screen on a phone ([LocalFullScreenForms]), where the fields scroll between the
 * title and the buttons and the buttons stay above the keyboard. Questions and short messages stay
 * an [AlertDialog] everywhere.
 *
 * [text] scrolls by itself. [fullScreen] is for a form that has the whole screen of a tablet as well;
 * there it keeps to a column of [FULL_SCREEN_FORM_WIDTH] in the middle, with [side] next to it if the
 * screen is wide enough.
 */
@Composable
internal fun FormDialog(
    onDismissRequest: () -> Unit,
    properties: DialogProperties,
    title: @Composable () -> Unit,
    text: @Composable () -> Unit,
    confirmButton: @Composable () -> Unit,
    dismissButton: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    /** What else can be done with the thing in the form; a phone keeps these in a line of their own. */
    otherButtons: (@Composable () -> Unit)? = null,
    fullScreen: Boolean = LocalFullScreenForms.current,
    side: (@Composable () -> Unit)? = null,
) {
    if (!fullScreen) {
        AlertDialog(
            onDismissRequest = onDismissRequest,
            modifier = modifier,
            properties = properties,
            title = title,
            text = text,
            confirmButton = confirmButton,
            dismissButton = {
                otherButtons?.invoke()
                dismissButton()
            },
        )
        return
    }
    Dialog(onDismissRequest, properties.fullScreen()) {
        ContrastingSystemBars()
        Surface(modifier.fillMaxSize()) {
            BoxWithConstraints {
                val wide = side != null && maxWidth >= SIDE_BY_SIDE_MIN_WIDTH
                Row {
                    if (wide) {
                        Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                            Box(
                                Modifier.fillMaxHeight()
                                    .windowInsetsPadding(
                                        WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical),
                                    )
                                    .width(SIDE_WIDTH),
                            ) { side() }
                        }
                        VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    }
                    val insets = WindowInsets.safeDrawing
                    CompositionLocalProvider(LocalFormSideShown provides wide) {
                        FullScreenForm(
                            title, text, confirmButton, dismissButton, otherButtons,
                            Modifier.weight(1f).windowInsetsPadding(
                                if (wide) insets.only(WindowInsetsSides.End + WindowInsetsSides.Vertical) else insets,
                            ),
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FullScreenForm(
    title: @Composable () -> Unit,
    text: @Composable () -> Unit,
    confirmButton: @Composable () -> Unit,
    dismissButton: @Composable () -> Unit,
    otherButtons: (@Composable () -> Unit)?,
    modifier: Modifier,
) {
    val column = Modifier.widthIn(max = FULL_SCREEN_FORM_WIDTH).fillMaxWidth().padding(horizontal = LedgeraSpacing.page)
    BoxWithConstraints(modifier) {
        val tall = maxHeight >= TITLE_MIN_HEIGHT
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            // Over the keyboard of a phone on its side there is room for the field or for the title.
            if (tall) {
                Box(column.padding(vertical = LedgeraSpacing.md)) {
                    ProvideTextStyle(MaterialTheme.typography.titleLarge, title)
                }
            }
            // The minimum width goes on to the form, so its fields reach both edges.
            Box(Modifier.weight(1f).then(column), propagateMinConstraints = true) {
                ProvideTextStyle(MaterialTheme.typography.bodyMedium, text)
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            otherButtons?.let {
                FlowRow(
                    column.padding(top = LedgeraSpacing.sm),
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
                ) { it() }
            }
            FlowRow(
                column.padding(vertical = LedgeraSpacing.sm),
                horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Row { dismissButton() }
                Row { confirmButton() }
            }
        }
    }
}

/** True in a form that has its side next to it, so it need not repeat what the side says. */
internal val LocalFormSideShown = compositionLocalOf { false }

/** Lines of text and fields longer than this are hard to follow. */
private val FULL_SCREEN_FORM_WIDTH = 640.dp
private val TITLE_MIN_HEIGHT = 240.dp
private val SIDE_WIDTH = 280.dp
private val SIDE_BY_SIDE_MIN_WIDTH = 840.dp

/** The tallest a form grows in its dialog; on a phone it has the screen. */
@Composable
internal fun Modifier.formMaxHeight(max: Dp): Modifier = if (LocalFullScreenForms.current) this else heightIn(max = max)

/** What to call a file to import: on Android its path is that of a private copy. */
internal expect fun chosenFileLabel(path: String): String
