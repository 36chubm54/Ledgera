package app.ledgera.ui

import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import app.ledgera.resources.Res
import app.ledgera.resources.ic_calendar
import app.ledgera.shortcuts.DialogShortcutMarker
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.ShortcutKey
import app.ledgera.shortcuts.shortcutDateInput
import app.ledgera.validation.DateValidation
import app.ledgera.validation.LedgerDate
import app.ledgera.validation.currentLedgerDate
import org.jetbrains.compose.resources.painterResource

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LedgerDateField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier.fillMaxWidth(),
    required: Boolean = true,
    allowFuture: Boolean = false,
    enabled: Boolean = true,
    externalError: String? = null,
    showErrorOutline: Boolean = true,
    showErrorText: Boolean = true,
) {
    val localization = LocalAppLocalization.current
    var text by remember { mutableStateOf(displayDate(value)) }
    var pickerOpen by remember { mutableStateOf(false) }
    var pickerWasOpened by remember { mutableStateOf(false) }
    val fieldFocusRequester = remember { FocusRequester() }
    val shortcutController = LocalShortcutController.current
    val pickerHandlerOwner = remember { Any() }
    val today = currentLedgerDate()
    val digitsKeyboard = LocalTouchHints.current != null
    val dateMark = DateValidation.formatDmy(today).first { !it.isDigit() }
    val error = externalError ?: validateDisplayDate(text, required, allowFuture, today)

    LaunchedEffect(pickerOpen) {
        if (!pickerOpen && pickerWasOpened) {
            pickerWasOpened = false
            fieldFocusRequester.requestFocus()
        }
    }

    LaunchedEffect(value) {
        val nextText = displayDate(value)
        if (
            nextText != text &&
            (
                value.isBlank() ||
                    DateValidation.parseYmd(value.trim()) != null ||
                    DateValidation.parseDmyStrict(value.trim()) != null
                )
        ) {
            text = nextText
        }
    }

    OutlinedTextField(
        modifier = modifier.focusRequester(fieldFocusRequester).shortcutDateInput(),
        value = text,
        onValueChange = { raw ->
            // The digits of an on-screen keyboard come with a point and a comma, not with the mark of every region.
            val typed = if (digitsKeyboard) raw.map { if (it.isDigit()) it else dateMark }.joinToString("") else raw
            val nextText = DateValidation.sanitizeDmyInput(typed)
            text = nextText
            onValueChange(nextText)
        },
        label = { LText(label) },
        singleLine = true,
        keyboardOptions = if (digitsKeyboard) AmountKeyboard else KeyboardOptions.Default,
        // Two dates share a line of a phone: at the usual size the first digit goes out of sight.
        textStyle = if (LocalPhoneLayout.current) MaterialTheme.typography.bodyMedium else LocalTextStyle.current,
        enabled = enabled,
        isError = showErrorOutline && error != null,
        supportingText = if (showErrorText && error != null) {
            { LText(error) }
        } else null,
        trailingIcon = {
            IconButton(
                onClick = {
                    pickerWasOpened = true
                    pickerOpen = true
                },
                enabled = enabled,
            ) {
                Icon(
                    painter = painterResource(Res.drawable.ic_calendar),
                    contentDescription = localization.text("Select date"),
                )
            }
        },
    )

    if (pickerOpen) {
        DialogShortcutMarker()
        val selectedDate = DateValidation.parseGuiDate(text) ?: today
        val pickerState = rememberDatePickerState(
            initialSelectedDateMillis = DateValidation.toEpochMillisUtc(selectedDate),
            selectableDates = object : SelectableDates {
                override fun isSelectableDate(utcTimeMillis: Long): Boolean {
                    return allowFuture || DateValidation.fromEpochMillisUtc(utcTimeMillis) <= today
                }
            },
        )
        fun confirmPicked() {
            val picked = pickerState.selectedDateMillis
                ?.let(DateValidation::fromEpochMillisUtc)
                ?: selectedDate
            val display = DateValidation.formatDmy(picked)
            text = display
            onValueChange(display)
            pickerOpen = false
        }
        val latestConfirmPicked by rememberUpdatedState(::confirmPicked)
        DisposableEffect(shortcutController, pickerHandlerOwner) {
            shortcutController.pushModalKeyHandler(pickerHandlerOwner) { stroke ->
                when {
                    stroke.ctrl || stroke.alt -> false
                    stroke.key == ShortcutKey.ESCAPE -> {
                        pickerOpen = false
                        true
                    }
                    stroke.key == ShortcutKey.ENTER -> {
                        latestConfirmPicked()
                        true
                    }
                    else -> false
                }
            }
            onDispose { shortcutController.popModalKeyHandler(pickerHandlerOwner) }
        }
        DatePickerDialog(
            onDismissRequest = { pickerOpen = false },
            confirmButton = {
                TextButton(onClick = ::confirmPicked) {
                    LText("OK")
                }
            },
            dismissButton = {
                TextButton(onClick = { pickerOpen = false }) {
                    LText("Cancel")
                }
            },
        ) {
            Box(
                Modifier.onPreviewKeyEvent { event ->
                    if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    when (event.key) {
                        Key.Escape -> {
                            pickerOpen = false
                            true
                        }
                        Key.Enter, Key.NumPadEnter -> {
                            confirmPicked()
                            true
                        }
                        else -> {
                            val stepDays = when (event.key) {
                                Key.DirectionLeft -> -1L
                                Key.DirectionRight -> 1L
                                Key.DirectionUp -> -7L
                                Key.DirectionDown -> 7L
                                else -> return@onPreviewKeyEvent false
                            }
                            val currentMillis = pickerState.selectedDateMillis
                                ?: DateValidation.toEpochMillisUtc(selectedDate)
                            val nextMillis = currentMillis + stepDays * MILLIS_PER_DAY
                            val nextDate = DateValidation.fromEpochMillisUtc(nextMillis)
                            if (allowFuture || nextDate <= today) {
                                pickerState.selectedDateMillis = nextMillis
                            }
                            true
                        }
                    }
                },
            ) {
                DatePicker(state = pickerState)
            }
        }
    }
}

private const val MILLIS_PER_DAY = 86_400_000L

private fun displayDate(value: String): String {
    val normalized = value.trim()
    return DateValidation.formatYmdToDmy(normalized).ifBlank { normalized }
}

private fun validateDisplayDate(
    value: String,
    required: Boolean,
    allowFuture: Boolean,
    today: LedgerDate,
): String? {
    val normalized = value.trim()
    if (normalized.isEmpty()) {
        return if (required) "Date is required" else null
    }
    val parsed = DateValidation.parseDmyStrict(normalized)
        ?: return "Date must use the selected regional date format"
    return if (!allowFuture && parsed > today) "Date cannot be in the future" else null
}
