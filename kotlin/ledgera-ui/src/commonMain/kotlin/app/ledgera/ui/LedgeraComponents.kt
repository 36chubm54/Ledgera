package app.ledgera.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing

/**
 * Standard layout of a section page: page padding, a toolbar row with the page's main actions
 * and a loading indicator (always reserved, so content starts at the same height on every
 * page), one status line, then the content.
 *
 * Pass [scrollState] for pages that scroll as a whole; leave it null for pages whose content
 * fills the height with its own lazy lists (use `Modifier.weight(1f)` inside [content]).
 */
@Composable
fun PageScaffold(
    modifier: Modifier = Modifier,
    loading: Boolean = false,
    error: String? = null,
    notice: String? = null,
    scrollState: ScrollState? = null,
    toolbar: (@Composable RowScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val base = modifier.fillMaxSize()
    Column(
        modifier = (if (scrollState != null) base.verticalScroll(scrollState) else base)
            .padding(LedgeraSpacing.page),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.section),
    ) {
        PageToolbar(loading = loading, content = toolbar ?: {})
        StatusLine(error = error, notice = notice)
        content()
    }
}

private val ToolbarHeight = 40.dp

/** Row of page-level actions; the loading indicator always sits at the trailing edge. */
@Composable
fun PageToolbar(
    modifier: Modifier = Modifier,
    loading: Boolean = false,
    content: @Composable RowScope.() -> Unit,
) {
    Row(
        modifier = modifier.fillMaxWidth().heightIn(min = ToolbarHeight),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
    ) {
        Row(
            modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
            content = content,
        )
        Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
            if (loading) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
        }
    }
}

/** One line for the page's engine error or success notice. */
@Composable
fun StatusLine(error: String?, notice: String? = null, modifier: Modifier = Modifier) {
    when {
        error != null -> Surface(
            modifier = modifier.fillMaxWidth(),
            color = MaterialTheme.colorScheme.errorContainer,
            contentColor = MaterialTheme.colorScheme.onErrorContainer,
            shape = MaterialTheme.shapes.medium,
        ) {
            LErrorText(
                error,
                Modifier.padding(horizontal = LedgeraSpacing.lg, vertical = LedgeraSpacing.md),
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
        notice != null -> LText(notice, modifier, color = Ledgera.colors.success)
    }
}

/** Section-level card: the shared surface with a hairline border. Use for page blocks, not list rows. */
@Composable
fun LedgeraCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Card(modifier, border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant), content = content)
}

/** Card with a section title, optional trailing actions and the standard inner padding. */
@Composable
fun SectionCard(
    title: String?,
    modifier: Modifier = Modifier,
    actions: (@Composable RowScope.() -> Unit)? = null,
    contentSpacing: Dp = LedgeraSpacing.field,
    content: @Composable ColumnScope.() -> Unit,
) {
    LedgeraCard(modifier.fillMaxWidth()) {
        Column(
            Modifier.padding(LedgeraSpacing.card),
            verticalArrangement = Arrangement.spacedBy(contentSpacing),
        ) {
            if (title != null || actions != null) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
                ) {
                    if (title != null) {
                        LText(title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                    } else {
                        Spacer(Modifier.weight(1f))
                    }
                    actions?.invoke(this)
                }
            }
            content()
        }
    }
}

/** Placeholder for an empty list or chart, with an optional call to action. */
@Composable
fun EmptyState(
    text: String,
    modifier: Modifier = Modifier,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    Column(
        modifier.fillMaxWidth().padding(vertical = LedgeraSpacing.xl),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
    ) {
        LText(
            text,
            color = Ledgera.colors.muted,
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
        )
        if (actionLabel != null && onAction != null) {
            OutlinedButton(onClick = onAction) { LText(actionLabel) }
        }
    }
}

/**
 * Label above a large value, for summary cards. [total] marks the one closing figure of a card: it is
 * set larger and gets the ledger double rule.
 */
@Composable
fun MetricTile(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    valueColor: Color = Color.Unspecified,
    total: Boolean = false,
) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs)) {
        LText(label, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
        androidx.compose.material3.Text(
            value,
            modifier = if (total) Modifier.ledgerDoubleRule() else Modifier,
            color = valueColor,
            style = if (total) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.titleLarge,
        )
    }
}

/**
 * One line of a ledger summary: the label on the left, the amount aligned to the right edge so
 * figures of consecutive rows line up. [total] closes the column with the ledger double rule.
 */
@Composable
fun LedgerRow(label: String, value: String, modifier: Modifier = Modifier, total: Boolean = false) {
    Row(
        modifier.fillMaxWidth(),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg),
    ) {
        LText(
            label,
            Modifier.weight(1f),
            color = if (total) MaterialTheme.colorScheme.onSurface else Ledgera.colors.muted,
        )
        androidx.compose.material3.Text(
            value,
            modifier = if (total) Modifier.ledgerDoubleRule() else Modifier,
            textAlign = TextAlign.End,
            style = if (total) MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyMedium,
        )
    }
}

private val LedgerRuleGap = 3.dp
private val LedgerRuleSpace = 8.dp

/**
 * The bookkeeping double rule under a closed total: two hairlines in the outline color. It is
 * Ledgera's signature detail, so it belongs under final totals only, never under ordinary values.
 */
@Composable
fun Modifier.ledgerDoubleRule(): Modifier {
    val color = MaterialTheme.colorScheme.outline
    return this
        .drawBehind {
            val stroke = 1.dp.toPx()
            val lower = size.height - stroke / 2f
            val upper = lower - LedgerRuleGap.toPx() - stroke
            drawLine(color, Offset(0f, upper), Offset(size.width, upper), stroke)
            drawLine(color, Offset(0f, lower), Offset(size.width, lower), stroke)
        }
        .padding(bottom = LedgerRuleSpace)
}

/** Muted caption text (hints, secondary row details). */
@Composable
fun Caption(text: String, modifier: Modifier = Modifier) {
    LText(text, modifier, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
}

/** Outlined button for destructive actions inside action rows. */
@Composable
fun DestructiveOutlinedButton(
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    OutlinedButton(
        onClick = onClick,
        modifier = modifier,
        enabled = enabled,
        colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
    ) { LText(label) }
}

/** Filled button that confirms a destructive action in a dialog. */
@Composable
fun DestructiveButton(
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    Button(
        onClick = onClick,
        modifier = modifier,
        enabled = enabled,
        colors = ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.error,
            contentColor = MaterialTheme.colorScheme.onError,
        ),
    ) { LText(label) }
}

/** "More" button that opens a menu with rare actions. */
@Composable
fun MoreActionsButton(items: List<Pair<String, () -> Unit>>, modifier: Modifier = Modifier, enabled: Boolean = true) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier) {
        TextButton(onClick = { expanded = true }, enabled = enabled && items.isNotEmpty()) { LText("More...") }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            items.forEach { (label, action) ->
                DropdownMenuItem(
                    text = { LText(label) },
                    onClick = {
                        expanded = false
                        action()
                    },
                )
            }
        }
    }
}

/** Errors shown under a form: validation first, then the engine error. */
@Composable
fun FormErrors(vararg errors: String?) {
    errors.firstOrNull { !it.isNullOrBlank() }?.let {
        LErrorText(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
    }
}

/** Width modifier for dialog bodies. */
fun Modifier.dialogWidth(width: Dp = LedgeraDialogWidth.form): Modifier = this.width(width)

/** Width modifier for dialog bodies that may grow up to [LedgeraDialogWidth.wide]. */
fun Modifier.wideDialogWidth(): Modifier = this.widthIn(min = LedgeraDialogWidth.form, max = LedgeraDialogWidth.wide)

/**
 * Confirmation dialog for destructive actions: [Cancel][Delete], with a red confirm button and
 * a shared "Deleting..." state.
 */
@Composable
fun ConfirmDeleteDialog(
    title: String,
    message: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    confirmLabel: String = "Delete",
    submitting: Boolean = false,
    confirmEnabled: Boolean = true,
    error: String? = null,
    extraContent: (@Composable ColumnScope.() -> Unit)? = null,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onDismiss() },
        title = { LText(title) },
        text = {
            Column(
                Modifier.dialogWidth(LedgeraDialogWidth.confirm).confirmationKeyboardNavigation(onDismiss, onConfirm),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                LText(message)
                extraContent?.invoke(this)
                FormErrors(error)
            }
        },
        confirmButton = {
            DestructiveButton(
                onClick = onConfirm,
                label = if (submitting) "Deleting..." else confirmLabel,
                enabled = confirmEnabled && !submitting,
            )
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !submitting) { LText("Cancel") } },
    )
}

/** Parses `#RRGGBB` or `#AARRGGBB` (the `#` is optional); returns null for anything else. */
fun parseHexColor(value: String?): Color? {
    val hex = value?.trim()?.removePrefix("#") ?: return null
    if (hex.length != 6 && hex.length != 8) return null
    val raw = hex.toLongOrNull(16) ?: return null
    return if (hex.length == 6) Color((0xFF000000L or raw).toInt()) else Color(raw.toInt())
}
