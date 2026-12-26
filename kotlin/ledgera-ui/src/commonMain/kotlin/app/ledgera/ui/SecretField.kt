package app.ledgera.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.resources.Res
import app.ledgera.resources.ic_visibility
import app.ledgera.resources.ic_visibility_off
import app.ledgera.shortcuts.shortcutTextInput
import org.jetbrains.compose.resources.painterResource

/** The number of letters and digits in a recovery key. */
internal const val RECOVERY_KEY_LENGTH = 24
private const val RECOVERY_KEY_GROUP = 4

/** A password, or a secret that may be one: hidden until the person asks to see it. */
@Composable
internal fun PasswordField(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    readOnly: Boolean = false,
    onChange: (String) -> Unit,
) = SecretField(label, value, onChange, busy = readOnly, shown = VisualTransformation.None, modifier = modifier)

/** A recovery key, kept without separators and shown in the groups it was written down in. */
@Composable
internal fun RecoveryKeyField(
    value: String,
    busy: Boolean,
    modifier: Modifier = Modifier,
    onDone: (() -> Unit)? = null,
    onChange: (String) -> Unit,
) = SecretField("Recovery key", value, { onChange(recoveryKeyInput(it)) }, busy, RecoveryKeyGroups, modifier, onDone)

/** What a recovery key field keeps of the typed or pasted text. */
internal fun recoveryKeyInput(text: String): String =
    text.uppercase().filter { it.isLetterOrDigit() }.take(RECOVERY_KEY_LENGTH)

/**
 * [busy] is set while the secret is being tried. That, and another window coming to the front,
 * hides the text again: it is on screen only while someone reads it.
 */
@Composable
private fun SecretField(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    busy: Boolean,
    shown: VisualTransformation,
    modifier: Modifier,
    onDone: (() -> Unit)? = null,
) {
    val mayShow = LocalWindowInfo.current.isWindowFocused && !busy
    var asked by remember { mutableStateOf(false) }
    LaunchedEffect(mayShow) { if (!mayShow) asked = false }
    val visible = asked && mayShow
    val field = remember { FocusRequester() }
    // A click takes the focus to the button; typing should go on in the field. With the keyboard
    // the focus stays, or the next Space would land in the secret.
    var clicked by remember { mutableStateOf(false) }
    OutlinedTextField(
        value,
        onChange,
        label = { LText(label) },
        singleLine = true,
        // Not disabled: that would take the focus away before the next try.
        readOnly = busy,
        visualTransformation = if (visible) shown else PasswordVisualTransformation(),
        keyboardOptions = if (onDone == null) KeyboardOptions.Default else KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = if (onDone == null) KeyboardActions.Default else KeyboardActions(onDone = { onDone() }),
        trailingIcon = {
            IconButton(
                onClick = {
                    asked = !visible
                    if (clicked) field.requestFocus()
                    clicked = false
                },
                enabled = !busy,
                modifier = Modifier.pointerInput(Unit) {
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                        clicked = true
                        if (waitForUpOrCancellation(PointerEventPass.Initial) == null) clicked = false
                    }
                },
            ) {
                Icon(
                    painterResource(if (visible) Res.drawable.ic_visibility_off else Res.drawable.ic_visibility),
                    contentDescription = LocalAppLocalization.current.text(if (visible) "Hide what is typed" else "Show what is typed"),
                    modifier = Modifier.size(20.dp),
                )
            }
        },
        modifier = modifier.focusRequester(field).fillMaxWidth().shortcutTextInput(),
    )
}

/** XXXX-XXXX-…: the dashes are only drawn. */
internal object RecoveryKeyGroups : VisualTransformation {
    override fun filter(text: AnnotatedString) = TransformedText(
        AnnotatedString(text.text.chunked(RECOVERY_KEY_GROUP).joinToString("-")),
        object : OffsetMapping {
            override fun originalToTransformed(offset: Int) = offset + (offset - 1).coerceAtLeast(0) / RECOVERY_KEY_GROUP
            override fun transformedToOriginal(offset: Int) = offset - offset / (RECOVERY_KEY_GROUP + 1)
        },
    )
}
