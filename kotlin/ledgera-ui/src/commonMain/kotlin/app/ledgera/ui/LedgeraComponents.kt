package app.ledgera.ui

import androidx.compose.runtime.withFrameNanos
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.delay
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Switch
import kotlin.math.roundToInt
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.FlowRowScope
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LinearProgressIndicator
import app.ledgera.theme.LocalPhoneLayout
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.material3.Surface
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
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
 *
 * A phone has no toolbar: [create] is behind the "+" button there, [menu] in the bar over the
 * screen, and [phoneToolbar] is for what has to stay on the page itself. The lists of a page with
 * [create] end with [createButtonPadding]. A list that is the page itself, with no card around it, goes
 * down to the edge of the screen with [listToEdge] and keeps the page padding after its last row.
 */
@Composable
fun PageScaffold(
    modifier: Modifier = Modifier,
    loading: Boolean = false,
    error: String? = null,
    notice: String? = null,
    scrollState: ScrollState? = null,
    listToEdge: Boolean = false,
    create: List<PageAction> = emptyList(),
    menu: List<PageAction> = emptyList(),
    phoneToolbar: (@Composable RowScope.() -> Unit)? = null,
    toolbar: (@Composable RowScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val phone = LocalPhoneLayout.current
    val createButton = phone && create.isNotEmpty()
    val createRoom = if (createButton) CreateButtonSize + LedgeraSpacing.sm else 0.dp
    if (phone) PublishPhonePage(menu)
    val createScroll = remember { CreateButtonScroll() }
    Box(modifier.fillMaxSize().then(if (createButton) Modifier.nestedScroll(createScroll) else Modifier)) {
        val base = Modifier.fillMaxSize()
        Column(
            modifier = (if (scrollState != null) base.verticalScroll(scrollState) else base)
                // The bar over the screen of a phone already keeps the distance.
                .padding(
                    start = LedgeraSpacing.page,
                    top = if (phone) LedgeraSpacing.phoneBar else LedgeraSpacing.page,
                    end = LedgeraSpacing.page,
                    bottom = when {
                        listToEdge -> 0.dp
                        scrollState != null -> LedgeraSpacing.page + createRoom
                        else -> LedgeraSpacing.page
                    },
                ),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.section),
        ) {
            if (!phone) {
                PageToolbar(loading = loading, content = toolbar ?: {})
            } else if (phoneToolbar != null) {
                PageToolbar(content = phoneToolbar)
            }
            StatusLine(error = error, notice = notice)
            CompositionLocalProvider(LocalCreateButtonRoom provides createRoom, LocalCreateButtonScroll provides createScroll) { content() }
        }
        // In the gap under the bar, so nothing moves when it comes and goes.
        // What is read at once needs no line: it only flashed when a debt was opened.
        var slow by remember { mutableStateOf(false) }
        LaunchedEffect(loading) {
            slow = false
            if (loading) {
                delay(SLOW_LOADING_MILLIS)
                slow = true
            }
        }
        if (phone && loading && slow) {
            LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.page).height(2.dp))
        }
        if (createButton) {
            ScrollingCreateButton(create, createScroll, Modifier.align(Alignment.BottomEnd))
        }
    }
}

private const val SLOW_LOADING_MILLIS = 250L

private val ToolbarHeight = 40.dp

/** Row of page-level actions; the loading indicator always sits at the trailing edge. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PageToolbar(
    modifier: Modifier = Modifier,
    loading: Boolean = false,
    content: @Composable RowScope.() -> Unit,
) {
    if (LocalPhoneLayout.current) {
        // The buttons get the whole width; the page shows the progress over them.
        FlowRow(
            modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
            itemVerticalAlignment = Alignment.CenterVertically,
            content = content,
        )
        return
    }
    Row(
        modifier = modifier.fillMaxWidth().heightIn(min = ToolbarHeight),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
    ) {
        // Wraps onto a second line in a narrow window instead of hiding buttons past the edge.
        FlowRow(
            modifier = Modifier.weight(1f),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            itemVerticalAlignment = Alignment.CenterVertically,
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

/**
 * Card with a section title, optional trailing actions and the standard inner padding. On a narrow
 * card the actions move under the title and wrap (see [AdaptiveRow]).
 */
@OptIn(ExperimentalLayoutApi::class)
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
            if (actions != null) {
                AdaptiveRow(
                    Modifier.fillMaxWidth(),
                    leading = {
                        if (title != null) LText(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
                    },
                    trailing = {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
                            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                            content = actions,
                        )
                    },
                )
            } else if (title != null) {
                LText(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
            }
            content()
        }
    }
}

private val AdaptiveRowMinLeadingWidth = 160.dp

/**
 * [leading] and [trailing] on one line while both fit: [leading] takes the remaining width and
 * [trailing] keeps its natural width at the end. When [trailing] would squeeze [leading] below
 * [minLeadingWidth] (or below its own natural width, if that is smaller), [trailing] moves to its own
 * line under [leading], aligned to the start, instead of letting the text collapse letter by letter.
 *
 * Put a [FlowRow] into [trailing] when it holds several buttons, so they also wrap on a very narrow
 * line. Buttons that would wrap beside the text go under it as well: a title in the middle of a
 * column of buttons reads as misplaced.
 */
@Composable
fun AdaptiveRow(
    modifier: Modifier = Modifier,
    minLeadingWidth: Dp = AdaptiveRowMinLeadingWidth,
    spacing: Dp = LedgeraSpacing.action,
    lineSpacing: Dp = LedgeraSpacing.sm,
    leading: @Composable () -> Unit,
    trailing: @Composable () -> Unit,
) {
    Layout(
        modifier = modifier,
        content = {
            Box { leading() }
            Box { trailing() }
        },
    ) { measurables, constraints ->
        val (leadingMeasurable, trailingMeasurable) = measurables
        val spacingPx = spacing.roundToPx()
        val lineSpacingPx = lineSpacing.roundToPx()
        val trailingNatural = trailingMeasurable.maxIntrinsicWidth(Constraints.Infinity)
        val trailingPlaceable = trailingMeasurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
        val leadingNatural = leadingMeasurable.maxIntrinsicWidth(Constraints.Infinity)
        val fullWidth = if (constraints.hasBoundedWidth) {
            constraints.maxWidth
        } else {
            leadingNatural + spacingPx + trailingPlaceable.width
        }
        val leadingNeed = minOf(leadingNatural, minLeadingWidth.roundToPx())
        val trailingInline = trailingPlaceable.width == 0 ||
            leadingNeed + spacingPx + maxOf(trailingPlaceable.width, trailingNatural) <= fullWidth
        if (trailingInline) {
            val leadingWidth = (fullWidth - trailingPlaceable.width - spacingPx).coerceAtLeast(0)
            val leadingPlaceable = leadingMeasurable.measure(Constraints(maxWidth = leadingWidth))
            val height = maxOf(leadingPlaceable.height, trailingPlaceable.height)
                .coerceIn(constraints.minHeight, constraints.maxHeight)
            layout(fullWidth, height) {
                leadingPlaceable.placeRelative(0, (height - leadingPlaceable.height) / 2)
                trailingPlaceable.placeRelative(
                    fullWidth - trailingPlaceable.width,
                    (height - trailingPlaceable.height) / 2,
                )
            }
        } else {
            val leadingPlaceable = leadingMeasurable.measure(Constraints(maxWidth = fullWidth))
            val gap = if (leadingPlaceable.height > 0) lineSpacingPx else 0
            val height = (leadingPlaceable.height + gap + trailingPlaceable.height)
                .coerceIn(constraints.minHeight, constraints.maxHeight)
            layout(fullWidth, height) {
                leadingPlaceable.placeRelative(0, 0)
                trailingPlaceable.placeRelative(0, leadingPlaceable.height + gap)
            }
        }
    }
}

/**
 * One line of figures that never breaks: where it does not fit, as with the large text of a phone, it is
 * drawn smaller. A number split between two lines reads as two numbers.
 */
internal fun Modifier.shrinkToFit(): Modifier = layout { measurable, constraints ->
    val line = measurable.measure(Constraints())
    if (!constraints.hasBoundedWidth || line.width <= constraints.maxWidth) {
        layout(line.width.coerceAtLeast(constraints.minWidth), line.height) { line.placeRelative(0, 0) }
    } else {
        val scale = constraints.maxWidth.toFloat() / line.width
        layout(constraints.maxWidth, (line.height * scale).roundToInt()) {
            line.placeWithLayer(0, 0) {
                scaleX = scale
                scaleY = scale
                transformOrigin = TransformOrigin(0f, 0f)
            }
        }
    }
}

/** For a card that fills the height of its page: with nothing in it, it takes only what it needs. */
internal fun Modifier.shortWhen(empty: Boolean): Modifier = if (empty) wrapContentHeight(Alignment.Top) else this

/** Placeholder for an empty list or chart, with an optional call to add something. */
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
        if (actionLabel != null && onAction != null && !LocalViewOnly.current) {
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
            modifier = Modifier.shrinkToFit().then(if (total) Modifier.ledgerDoubleRule() else Modifier),
            maxLines = 1,
            softWrap = false,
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
    AdaptiveRow(
        modifier.fillMaxWidth(),
        // Room for the words grows with the text, so that large text puts the figure under them instead of breaking them.
        minLeadingWidth = LedgerRowLabelWidth * LocalDensity.current.fontScale,
        spacing = LedgeraSpacing.lg,
        lineSpacing = 0.dp,
        leading = {
            LText(label, color = if (total) MaterialTheme.colorScheme.onSurface else Ledgera.colors.muted)
        },
        trailing = {
            androidx.compose.material3.Text(
                value,
                modifier = Modifier.shrinkToFit().then(if (total) Modifier.ledgerDoubleRule() else Modifier),
                maxLines = 1,
                softWrap = false,
                textAlign = TextAlign.End,
                style = if (total) MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyMedium,
            )
        },
    )
}

private val LedgerRowLabelWidth = 112.dp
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

/** Text button for destructive actions beside quieter ones, in rows and forms. */
@Composable
fun DestructiveTextButton(
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    TextButton(
        onClick = onClick,
        modifier = modifier,
        enabled = enabled,
        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
    ) { LText(label) }
}

private val ToggleLineHeight = 48.dp

/** Rows of a list one can choose from: on a phone tall enough for a finger. */
@Composable
internal fun Modifier.touchRowHeight(): Modifier = if (LocalPhoneLayout.current) heightIn(min = ToggleLineHeight) else this

/** A setting with its switch at the far edge. The whole line switches it, and a screen reader says its words with it. */
@Composable
internal fun SwitchLine(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable ColumnScope.() -> Unit,
) {
    Row(
        modifier.fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .toggleable(checked, enabled = enabled, role = Role.Switch, onValueChange = onCheckedChange)
            .heightIn(min = ToggleLineHeight),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xxs), content = content)
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}

/** A box to tick with its words; both tick it. */
@Composable
internal fun CheckRow(label: String, checked: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .toggleable(checked, enabled = enabled, role = Role.Checkbox, onValueChange = onChange)
            .heightIn(min = ToggleLineHeight),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        Checkbox(checked = checked, onCheckedChange = null, enabled = enabled)
        LText(label)
    }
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
fun MoreActionsButton(
    items: List<PageAction>,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    label: String = "More...",
) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier) {
        TextButton(onClick = { expanded = true }, enabled = enabled && items.isNotEmpty()) { LText(label) }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            PageActionItems(items, onClose = { expanded = false })
        }
    }
}

/** The lines of a menu. */
@Composable
internal fun PageActionItems(items: List<PageAction>, onClose: () -> Unit) {
    items.forEach { item ->
        DropdownMenuItem(
            text = { LText(item.label) },
            enabled = item.enabled,
            onClick = {
                onClose()
                item.onClick()
            },
        )
    }
}

/** Errors shown under a form: validation first, then the engine error. */
@Composable
fun FormErrors(vararg errors: String?) {
    errors.firstOrNull { !it.isNullOrBlank() }?.let {
        LErrorText(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
    }
}

/**
 * Why the ledger refused to save the open form ([error]), until its [input] changes and [clear] is called. A
 * long form scrolls to it: the form is still open after Save, and the reason must not wait under the edge.
 */
@Composable
internal fun FormRefusal(error: String?, input: Any?, clear: () -> Unit) {
    var refused by remember { mutableStateOf(input) }
    LaunchedEffect(input) {
        if (input != refused) clear()
        refused = input
    }
    if (error == null) return
    val place = remember { BringIntoViewRequester() }
    LaunchedEffect(error) {
        // It has no place before the first frame.
        withFrameNanos { }
        place.bringIntoView()
    }
    Box(Modifier.bringIntoViewRequester(place)) { FormErrors(error) }
}

/** What keeps a form from being saved. A field that waits to be filled in is a hint, not a mistake. */
@Composable
fun FormProblem(problem: String?) {
    if (problem.isNullOrBlank()) return
    val color = if (isMissingInput(problem)) Ledgera.colors.muted else MaterialTheme.colorScheme.error
    LErrorText(problem, color = color, style = MaterialTheme.typography.bodySmall)
}

internal fun isMissingInput(problem: String): Boolean = problem.endsWith(" is required")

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
    /** What [extraContent] holds, see [formProperties]. */
    input: Any? = null,
    extraContent: (@Composable ColumnScope.() -> Unit)? = null,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onDismiss() },
        properties = formProperties(input),
        title = { LText(title) },
        text = {
            Column(
                // Long names wrap; in a low window the text then scrolls instead of being cut.
                Modifier.dialogWidth(LedgeraDialogWidth.confirm).confirmationKeyboardNavigation(onDismiss, onConfirm)
                    .verticalScroll(rememberScrollState()),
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

/**
 * Shown at the top of an edit dialog when another device changed the entry while the dialog
 * was open: saving would replace that change, or the dialog can take the newer version.
 */
@Composable
fun ChangedElsewhereNotice(onTakeChangedVersion: () -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        contentColor = MaterialTheme.colorScheme.onErrorContainer,
        shape = MaterialTheme.shapes.small,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(LedgeraSpacing.md),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        ) {
            LText(
                "This entry was changed on another device. Saving replaces that change.",
                style = MaterialTheme.typography.bodyMedium,
            )
            TextButton(onClick = onTakeChangedVersion) { LText("Show the new version") }
        }
    }
}

/** A name on the left, its actions on the right; where both do not fit, the actions go to the next line whole. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SplitRow(modifier: Modifier = Modifier, content: @Composable FlowRowScope.() -> Unit) {
    FlowRow(
        modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        itemVerticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/** Two short fields on a line, or one above the other where large text would not fit half a phone. */
@Composable
fun FieldPair(first: @Composable (Modifier) -> Unit, second: @Composable (Modifier) -> Unit) {
    if (LocalPhoneLayout.current && LocalDensity.current.fontScale > 1.1f) {
        Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            first(Modifier.fillMaxWidth())
            second(Modifier.fillMaxWidth())
        }
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            first(Modifier.weight(1f))
            second(Modifier.weight(1f))
        }
    }
}

private val PeriodAndWalletOneLineMinWidth = 640.dp

/** The dates and the wallet of a filter: in one line, or the wallet under the dates where three fields are too tight. */
@Composable
internal fun PeriodAndWallet(
    from: @Composable (Modifier) -> Unit,
    to: @Composable (Modifier) -> Unit,
    wallet: @Composable (Modifier) -> Unit,
) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    if (!LocalPhoneLayout.current && maxWidth >= PeriodAndWalletOneLineMinWidth) {
        Row(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            from(Modifier.weight(1f))
            to(Modifier.weight(1f))
            wallet(Modifier.weight(1f))
        }
    } else {
        Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            FieldPair(from, to)
            wallet(Modifier)
        }
    }
}
