@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.profiles

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.settings.InitialSetupInput
import app.ledgera.settings.InitialSetupValidation
import app.ledgera.settings.LedgerSetupFields
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.DestructiveButton
import app.ledgera.ui.FormErrors
import app.ledgera.ui.SectionCard
import app.ledgera.ui.dialogWidth

/** The colours a profile can have; the list keeps the [id]. They read on light and dark surfaces. */
enum class ProfileColour(val id: String, val label: String, val color: Color) {
    Blue("blue", "Blue", Color(0xFF3B82F6)),
    Teal("teal", "Teal", Color(0xFF14A89A)),
    Green("green", "Green", Color(0xFF4C9F45)),
    Amber("amber", "Amber", Color(0xFFD69413)),
    Red("red", "Red", Color(0xFFDC5148)),
    Pink("pink", "Pink", Color(0xFFD0569B)),
    Violet("violet", "Violet", Color(0xFF8B63E0)),
    Slate("slate", "Slate", Color(0xFF7487A0)),
    ;

    companion object {
        /** A profile without a colour, or with one of a later version, looks like the first. */
        fun of(id: String): ProfileColour = entries.find { it.id == id } ?: entries.first()
    }
}

/** The name the person gave, or the app's own name for the first profile. */
@Composable
fun LedgerProfile.shownName(): String = name.ifEmpty { LocalAppLocalization.current.text(DEFAULT_PROFILE_NAME) }

/** For places outside the composition. */
const val DEFAULT_PROFILE_NAME = "Main profile"

@Composable
private fun ColourDot(colour: String, size: Dp = 10.dp) =
    Box(Modifier.size(size).background(ProfileColour.of(colour).color, CircleShape))

/** Under the app name once there are several profiles: which one is open, and the way to the others. */
@Composable
fun ProfileMenu(viewModel: ProfilesViewModel, unsavedInput: () -> Boolean, onManage: () -> Unit) {
    val host by viewModel.host.state.collectAsState()
    var expanded by remember { mutableStateOf(false) }
    val hint = LocalAppLocalization.current.text("Open another profile")
    Box {
        Row(
            Modifier
                .clickable(role = Role.DropdownList) { expanded = true }
                .semantics { contentDescription = hint },
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ColourDot(host.current.colour, 8.dp)
            Text(
                host.current.shownName(),
                modifier = Modifier.weight(1f, fill = false),
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text("▾", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            host.profiles.forEach { profile ->
                val current = profile.id == host.current.id
                DropdownMenuItem(
                    leadingIcon = { ColourDot(profile.colour) },
                    text = {
                        Text(profile.shownName(), Modifier.widthIn(max = 260.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                    trailingIcon = { if (current) Text("✓") },
                    onClick = {
                        expanded = false
                        viewModel.open(profile, unsavedInput())
                    },
                )
            }
            HorizontalDivider()
            DropdownMenuItem(
                text = { LText("New profile") },
                onClick = {
                    expanded = false
                    viewModel.showNew()
                },
            )
            DropdownMenuItem(
                text = { LText("Manage profiles") },
                onClick = {
                    expanded = false
                    onManage()
                },
            )
        }
    }
}

/** The card in Settings. With one profile it only offers to make another. */
@Composable
fun ProfilesSection(viewModel: ProfilesViewModel) {
    val host by viewModel.host.state.collectAsState()
    SectionCard("Profiles", actions = { OutlinedButton(onClick = viewModel::showNew) { LText("New profile") } }) {
        LText(
            "A profile is a separate ledger with its own base currency, wallets and sync group. Use one for a new country or a shared budget. The theme and the language are the same in all of them.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
        if (!host.several) return@SectionCard
        host.profiles.forEach { profile ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 40.dp),
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ColourDot(profile.colour, 12.dp)
                Text(profile.shownName(), Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (profile.id == host.current.id) {
                    LText("Open now", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
                } else {
                    TextButton(onClick = { viewModel.open(profile, unsavedInput = false) }) { LText("Switch") }
                }
                TextButton(onClick = { viewModel.showEdit(profile) }) { LText("Edit") }
            }
        }
    }
}

/** On the screens of a ledger that did not open: the way to the other profiles. */
@Composable
fun OtherProfiles(viewModel: ProfilesViewModel, modifier: Modifier = Modifier) {
    val host by viewModel.host.state.collectAsState()
    if (host.others.isEmpty()) return
    SectionCard("Open another profile", modifier) {
        host.others.forEach { profile ->
            OutlinedButton(onClick = { viewModel.open(profile, unsavedInput = false) }, Modifier.fillMaxWidth()) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ColourDot(profile.colour)
                    Text(profile.shownName(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

/** [suggestedCurrency]: the region's, offered first. */
@Composable
fun ProfileDialogs(viewModel: ProfilesViewModel, suggestedCurrency: String?) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val open = state.dialog != null
    DisposableEffect(open) {
        if (open) shortcutController.openModal()
        onDispose { if (open) shortcutController.closeModal() }
    }
    when (val dialog = state.dialog) {
        null -> Unit
        ProfileDialog.New -> NewProfileDialog(state, viewModel, suggestedCurrency)
        is ProfileDialog.Edit -> EditProfileDialog(dialog.profile, state, viewModel)
        is ProfileDialog.UnsavedInput -> AlertDialog(
            onDismissRequest = viewModel::closeDialog,
            title = { LText("Open another profile?") },
            text = {
                Column(
                    // Enter goes back to the form: only a click may throw the input away.
                    Modifier.dialogWidth(LedgeraDialogWidth.confirm)
                        .confirmationKeyboardNavigation(viewModel::closeDialog, viewModel::closeDialog),
                ) {
                    LText("What you entered in the open window is not saved and will be lost.")
                }
            },
            confirmButton = { DestructiveButton(onClick = viewModel::confirmOpen, label = "Open the profile") },
            dismissButton = { TextButton(onClick = viewModel::closeDialog) { LText("Back to the form") } },
        )
    }
}

@Composable
private fun NewProfileDialog(state: ProfilesUiState, viewModel: ProfilesViewModel, suggestedCurrency: String?) {
    val localization = LocalAppLocalization.current
    var name by remember { mutableStateOf("") }
    var colour by remember { mutableStateOf(viewModel.freeColour()) }
    var currency by remember { mutableStateOf(InitialSetupValidation.defaultCurrency(suggestedCurrency)) }
    var walletName by remember { mutableStateOf(localization.text("Main Wallet")) }
    var balance by remember { mutableStateOf("") }
    val quickCurrencies = remember(suggestedCurrency) { InitialSetupValidation.quickCurrencies(suggestedCurrency) }
    val create = {
        if (!state.busy) viewModel.create(name, colour, InitialSetupInput(currency, walletName, balance))
    }
    ProfileForm(
        title = "New profile",
        name = name,
        onNameChange = { name = it },
        colour = colour,
        onColourChange = { colour = it },
        state = state,
        action = if (state.busy) "Creating the profile…" else "Create and open",
        onSubmit = create,
        onCancel = viewModel::closeDialog,
    ) {
        HorizontalDivider()
        LedgerSetupFields(
            quickCurrencies = quickCurrencies,
            currency = currency,
            onCurrencyChange = { currency = it },
            walletName = walletName,
            onWalletNameChange = { walletName = it },
            balance = balance,
            onBalanceChange = { balance = it },
            showErrors = state.error != null,
        )
    }
}

@Composable
private fun EditProfileDialog(profile: LedgerProfile, state: ProfilesUiState, viewModel: ProfilesViewModel) {
    var name by remember(profile.id) { mutableStateOf(profile.name) }
    var colour by remember(profile.id) { mutableStateOf(ProfileColour.of(profile.colour).id) }
    ProfileForm(
        title = "Edit profile",
        name = name,
        onNameChange = { name = it },
        colour = colour,
        onColourChange = { colour = it },
        state = state,
        action = "Save",
        onSubmit = { if (!state.busy) viewModel.edit(name, colour) },
        onCancel = viewModel::closeDialog,
        namePlaceholder = if (profile.name.isEmpty()) profile.shownName() else null,
    )
}

@Composable
private fun ProfileForm(
    title: String,
    name: String,
    onNameChange: (String) -> Unit,
    colour: String,
    onColourChange: (String) -> Unit,
    state: ProfilesUiState,
    action: String,
    onSubmit: () -> Unit,
    onCancel: () -> Unit,
    namePlaceholder: String? = null,
    more: @Composable () -> Unit = {},
) {
    val initialFocus = rememberInitialFocusRequester()
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText(title) },
        text = {
            Column(
                Modifier.dialogWidth().heightIn(max = 560.dp)
                    .verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(onCancel, onSubmit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                OutlinedTextField(
                    name,
                    { onNameChange(it.take(LedgerProfile.NAME_LIMIT)) },
                    label = { LText("Profile name") },
                    placeholder = namePlaceholder?.let { { Text(it) } },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus),
                    isError = state.error != null && name.isBlank() && namePlaceholder == null,
                )
                ColourPicker(colour, onColourChange)
                more()
                FormErrors(state.error)
            }
        },
        confirmButton = { Button(onClick = onSubmit, enabled = !state.busy) { LText(action) } },
        dismissButton = { TextButton(onClick = onCancel, enabled = !state.busy) { LText("Cancel") } },
    )
}

@Composable
private fun ColourPicker(selected: String, onSelect: (String) -> Unit) {
    val localization = LocalAppLocalization.current
    LText("Color", style = MaterialTheme.typography.labelLarge)
    FlowRow(
        Modifier.fillMaxWidth().selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        ProfileColour.entries.forEach { colour ->
            val chosen = colour.id == selected
            Box(
                Modifier
                    .size(32.dp)
                    .background(colour.color, CircleShape)
                    .border(
                        width = if (chosen) 3.dp else 1.dp,
                        color = if (chosen) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outline,
                        shape = CircleShape,
                    )
                    .selectable(selected = chosen, role = Role.RadioButton) { onSelect(colour.id) }
                    .semantics { contentDescription = localization.text(colour.label) },
            )
        }
    }
}
