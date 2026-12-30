package app.ledgera.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.WalletOption
import app.ledgera.resources.Res
import app.ledgera.resources.ic_expand
import app.ledgera.shortcuts.ShortcutInputKind
import app.ledgera.shortcuts.shortcutInput
import app.ledgera.shortcuts.shortcutOverlay
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalPhoneLayout
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.painterResource

/** From this many wallets on, the list has a search field. */
internal const val SEARCHABLE_WALLETS = 6

/** The wallets whose name or currency has [query] in it; [nameOf] is the name as it is shown. */
internal fun walletsMatching(wallets: List<WalletOption>, query: String, nameOf: (WalletOption) -> String): List<WalletOption> {
    val wanted = query.trim()
    if (wanted.isEmpty()) return wallets
    return wallets.filter { nameOf(it).contains(wanted, ignoreCase = true) || it.currency.contains(wanted, ignoreCase = true) }
}

/**
 * A field with the chosen wallet that opens the list of [wallets]: from the bottom of a phone, under
 * the field elsewhere. A filter passes [onAll]: "All wallets" is then a choice, and null in
 * [selectedId] means it.
 */
@Composable
internal fun WalletSelector(
    wallets: List<WalletOption>,
    selectedId: Long?,
    onSelected: (WalletOption) -> Unit,
    modifier: Modifier = Modifier,
    label: String = "Wallet",
    onAll: (() -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    var width by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val localization = LocalAppLocalization.current
    val selected = wallets.firstOrNull { it.id == selectedId }
    val value = when {
        selected != null -> walletLine(selected)
        selectedId == null && onAll != null -> localization.text("All wallets")
        else -> localization.text("Choose a wallet")
    }
    val enabled = wallets.isNotEmpty()
    Box(modifier.fillMaxWidth().shortcutOverlay(open).onSizeChanged { width = with(density) { it.width.toDp() } }) {
        OutlinedTextField(
            value = value,
            onValueChange = {},
            readOnly = true,
            enabled = enabled,
            singleLine = true,
            label = { LText(label) },
            leadingIcon = selected?.let { { WalletBadge(it, 24.dp) } },
            trailingIcon = { Icon(painterResource(Res.drawable.ic_expand), contentDescription = null, Modifier.size(24.dp)) },
            // Only looks like a field: the button over it takes the finger, the focus and the reader.
            modifier = Modifier.fillMaxWidth().focusProperties { canFocus = false }.clearAndSetSemantics {},
        )
        val description = "${localization.text(label)}: $value"
        Box(
            Modifier
                .matchParentSize()
                .padding(top = FieldLabelRoom)
                .clip(MaterialTheme.shapes.extraSmall)
                .shortcutInput(ShortcutInputKind.LINK)
                .clickable(enabled = enabled, role = Role.DropdownList) { open = true }
                .semantics { contentDescription = description },
        )
        val choose: (WalletOption?) -> Unit = { wallet -> if (wallet == null) onAll?.invoke() else onSelected(wallet) }
        val list = WalletChoice(wallets, selectedId, withAll = onAll != null, choose)
        if (LocalPhoneLayout.current) {
            if (open) WalletSheet(label, list, onClosed = { open = false })
        } else {
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                WalletList(list, searchAtOnce = true, onChosen = {
                    open = false
                    choose(it)
                }, Modifier.width(maxOf(width, MenuMinWidth)), maxHeight = MenuMaxHeight)
            }
        }
    }
}

/** How far the outline of a field stands under its top, where the label is. */
private val FieldLabelRoom = 8.dp
private val MenuMinWidth = 280.dp
private val MenuMaxHeight = 320.dp

private class WalletChoice(
    val wallets: List<WalletOption>,
    val selectedId: Long?,
    val withAll: Boolean,
    val choose: (WalletOption?) -> Unit,
)

@Composable
private fun walletLine(wallet: WalletOption): String = "${wallet.name.systemDisplayName()} · ${wallet.currency}"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun WalletSheet(title: String, choice: WalletChoice, onClosed: () -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val close = { scope.launch { sheet.hide() }.invokeOnCompletion { onClosed() } }
    // Material's own handle carries an English hint, whatever the language of the app.
    ModalBottomSheet(onDismissRequest = onClosed, sheetState = sheet, dragHandle = null) {
        SheetHandle(Modifier.align(Alignment.CenterHorizontally))
        Row(
            Modifier.fillMaxWidth().padding(start = LedgeraSpacing.page, end = LedgeraSpacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LText(title, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = { close() }) { LText("Cancel") }
        }
        WalletList(choice, searchAtOnce = false, onChosen = {
            choice.choose(it)
            close()
        }, Modifier.imePadding().padding(bottom = LedgeraSpacing.md))
    }
}

@Composable
internal fun SheetHandle(modifier: Modifier = Modifier) {
    Box(
        modifier
            .padding(vertical = LedgeraSpacing.lg)
            .size(width = 32.dp, height = 4.dp)
            .background(MaterialTheme.colorScheme.outlineVariant, CircleShape),
    )
}

/** [searchAtOnce] puts the cursor into the search; on a phone that would open the keyboard over the list. */
@Composable
private fun WalletList(
    choice: WalletChoice,
    searchAtOnce: Boolean,
    onChosen: (WalletOption?) -> Unit,
    modifier: Modifier = Modifier,
    maxHeight: Dp = Dp.Unspecified,
) {
    var query by remember { mutableStateOf("") }
    val localization = LocalAppLocalization.current
    val shown = walletsMatching(choice.wallets, query) { localization.systemName(it.name) }
    Column(modifier) {
        if (choice.wallets.size >= SEARCHABLE_WALLETS) {
            val focus = remember { FocusRequester() }
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                label = { LText("Search") },
                singleLine = true,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = LedgeraSpacing.md)
                    .focusRequester(focus)
                    .shortcutTextInput()
                    .onPreviewKeyEvent { event ->
                        val enter = event.key == Key.Enter || event.key == Key.NumPadEnter
                        if (!enter || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                        if (query.isNotBlank()) shown.firstOrNull()?.let(onChosen)
                        true
                    },
            )
            // The list composes in its own window: ask for the focus once the field is there.
            if (searchAtOnce) LaunchedEffect(Unit) { focus.requestFocus() }
        }
        Column(
            Modifier
                .heightIn(max = maxHeight)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = LedgeraSpacing.sm, vertical = LedgeraSpacing.sm)
                .selectableGroup(),
        ) {
            if (choice.withAll && query.isBlank()) {
                WalletLine(selected = choice.selectedId == null, onClick = { onChosen(null) }) {
                    LText("All wallets", Modifier.weight(1f))
                }
            }
            if (shown.isEmpty()) LText("Nothing found", Modifier.padding(LedgeraSpacing.md))
            shown.forEach { wallet ->
                WalletLine(selected = wallet.id == choice.selectedId, onClick = { onChosen(wallet) }) {
                    WalletBadge(wallet, 28.dp)
                    Text(wallet.name.systemDisplayName(), Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(wallet.currency, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
    }
}

@Composable
private fun WalletLine(selected: Boolean, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .background(if (selected) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .heightIn(min = 48.dp)
            .padding(horizontal = LedgeraSpacing.md, vertical = LedgeraSpacing.xs),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        content = content,
    )
}
