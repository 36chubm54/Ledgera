@file:OptIn(ExperimentalLayoutApi::class)

package app.ledgera.profiles

import androidx.compose.ui.draw.clip
import app.ledgera.ui.LedgerTextField
import app.ledgera.ui.DestructiveTextButton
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
import androidx.compose.foundation.layout.padding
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
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import app.ledgera.settings.BackupExportFields
import app.ledgera.settings.BackupExportForm
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.DestructiveButton
import app.ledgera.ui.FormDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.MoreActionsButton
import app.ledgera.ui.PageAction
import app.ledgera.ui.SaveTarget
import app.ledgera.ui.SectionCard
import app.ledgera.ui.StatusLine
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.formMaxHeight
import app.ledgera.ui.formProperties
import app.ledgera.validation.DateValidation
import app.ledgera.validation.localMoment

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

/** The first letter of the name on the colour of the profile. */
@Composable
private fun LetterMark(profile: LedgerProfile) = Box(
    Modifier.size(32.dp).background(ProfileColour.of(profile.colour).color, CircleShape),
    contentAlignment = Alignment.Center,
) {
    Text(
        profileLetter(profile.shownName()),
        color = Color.White,
        style = MaterialTheme.typography.titleSmall,
        maxLines = 1,
    )
}

/** A letter outside the basic plane, or an emoji, is two characters. */
internal fun profileLetter(name: String): String {
    val start = name.trim()
    val pair = start.length > 1 && start[0].isHighSurrogate() && start[1].isLowSurrogate()
    return start.take(if (pair) 2 else 1).uppercase()
}

/**
 * Once there are several profiles: which one is open, and the way to the others. Its name under that of the
 * app, or its [letter] in the bar over the screens of a phone.
 */
@Composable
fun ProfileMenu(viewModel: ProfilesViewModel, unsavedInput: () -> Boolean, letter: Boolean = false, onManage: () -> Unit) {
    val host by viewModel.host.state.collectAsState()
    var expanded by remember { mutableStateOf(false) }
    val localization = LocalAppLocalization.current
    val hint = localization.text("Open another profile")
    Box {
        if (letter) {
            val name = host.current.shownName()
            IconButton(onClick = { expanded = true }, Modifier.semantics { contentDescription = "$name. $hint" }) {
                LetterMark(host.current)
            }
        } else Row(
            Modifier
                .clip(MaterialTheme.shapes.small)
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
            // One of the archive is here only while it is open.
            host.profiles.filter { !it.isArchived || it.id == host.current.id }.forEach { profile ->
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
fun ProfilesSection(viewModel: ProfilesViewModel, unsavedInput: () -> Boolean) {
    val host by viewModel.host.state.collectAsState()
    val state by viewModel.state.collectAsState()
    val phone = LocalPhoneLayout.current
    SectionCard("Profiles", actions = { OutlinedButton(onClick = viewModel::showNew) { LText("New profile") } }) {
        LText(
            "A profile is a separate ledger with its own base currency, wallets and sync group. Use one for a new country or a shared budget. The theme and the language are the same in all of them.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
        // An error of a dialog shows in it.
        StatusLine(state.error.takeIf { state.dialog == null }, state.notice)
        if (!host.several) return@SectionCard
        host.active.forEach { profile ->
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
                    TextButton(onClick = { viewModel.open(profile, unsavedInput()) }) { LText("Switch") }
                }
                // A phone has room for one button next to the name.
                if (!phone) TextButton(onClick = { viewModel.showEdit(profile) }) { LText("Edit") }
                if (phone || host.canLeave(profile)) {
                    MoreActionsButton(
                        listOfNotNull(
                            PageAction("Edit") { viewModel.showEdit(profile) }.takeIf { phone },
                            PageAction("Move to the archive") { viewModel.showArchive(profile) }.takeIf { host.canLeave(profile) },
                            PageAction("Delete") { viewModel.showDelete(profile) }.takeIf { host.canDelete(profile) },
                        ),
                        enabled = !state.busy,
                    )
                }
            }
        }
        if (host.archived.isEmpty()) return@SectionCard
        HorizontalDivider()
        LText("Archive", style = MaterialTheme.typography.titleSmall)
        host.archived.forEach { ArchivedRow(it, host, state, viewModel, unsavedInput) }
    }
}

@Composable
private fun ArchivedRow(
    profile: LedgerProfile,
    host: LedgerHostState,
    state: ProfilesUiState,
    viewModel: ProfilesViewModel,
    unsavedInput: () -> Boolean,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ColourDot(profile.colour, 12.dp)
        Column(Modifier.weight(1f)) {
            Text(profile.shownName(), maxLines = 1, overflow = TextOverflow.Ellipsis)
            LText(profile.archivedSince(), style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
        if (profile.id == host.current.id) {
            LText("Open now", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        } else {
            TextButton(onClick = { viewModel.open(profile, unsavedInput()) }) { LText("View") }
        }
        if (LocalPhoneLayout.current) {
            MoreActionsButton(
                listOfNotNull(
                    PageAction("Return") { viewModel.restore(profile) },
                    PageAction("Delete") { viewModel.showDelete(profile) }.takeIf { host.canDelete(profile) },
                ),
                enabled = !state.busy,
            )
            return@Row
        }
        TextButton(onClick = { viewModel.restore(profile) }, enabled = !state.busy) { LText("Return") }
        if (host.canDelete(profile)) {
            DestructiveTextButton({ viewModel.showDelete(profile) }, "Delete", enabled = !state.busy)
        }
    }
}

private fun LedgerProfile.archivedSince(): String =
    "In the archive since ${DateValidation.formatDmy(localMoment(archivedAt ?: 0).date)}"

/** Above the screens of a profile from the archive. */
@Composable
fun ArchiveStrip(viewModel: ProfilesViewModel) {
    val host by viewModel.host.state.collectAsState()
    val state by viewModel.state.collectAsState()
    if (!host.current.isArchived) return
    if (LocalPhoneLayout.current) {
        Column(
            Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceVariant)
                .padding(horizontal = LedgeraSpacing.lg, vertical = LedgeraSpacing.xs),
        ) {
            LText(host.current.archivedSince(), style = MaterialTheme.typography.bodyMedium)
            Row(verticalAlignment = Alignment.CenterVertically) {
                LText("View only", Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
                TextButton(onClick = { viewModel.restore(host.current) }, enabled = !state.busy) { LText("Return from the archive") }
            }
        }
        return
    }
    Row(
        Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceVariant)
            .padding(horizontal = LedgeraSpacing.xl, vertical = LedgeraSpacing.xs),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LText("View only", style = MaterialTheme.typography.titleSmall)
        LText(host.current.archivedSince(), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        TextButton(onClick = { viewModel.restore(host.current) }, enabled = !state.busy) { LText("Return from the archive") }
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

/** [suggestedCurrency]: the region's, offered first. [pickBackup] asks for a file, [pickCopy] for the place of a new one. */
@Composable
fun ProfileDialogs(
    viewModel: ProfilesViewModel,
    suggestedCurrency: String?,
    pickBackup: (onChosen: (path: String) -> Unit) -> Unit,
    pickCopy: (protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit) -> Unit,
) {
    val state by viewModel.state.collectAsState()
    val shortcutController = LocalShortcutController.current
    val open = state.dialog != null
    DisposableEffect(open) {
        if (open) shortcutController.openModal()
        onDispose { if (open) shortcutController.closeModal() }
    }
    when (val dialog = state.dialog) {
        null -> Unit
        ProfileDialog.New -> NewProfileDialog(state, viewModel, suggestedCurrency, pickBackup)
        is ProfileDialog.Edit -> EditProfileDialog(dialog.profile, state, viewModel)
        is ProfileDialog.Archive -> ArchiveProfileDialog(dialog.profile, state, viewModel)
        is ProfileDialog.Delete -> dialog.encrypted?.let { encrypted ->
            DeleteProfileDialog(dialog.profile, encrypted, state, viewModel, pickCopy)
        }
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
private fun ArchiveProfileDialog(profile: LedgerProfile, state: ProfilesUiState, viewModel: ProfilesViewModel) = AlertDialog(
    onDismissRequest = viewModel::closeDialog,
    title = { LText("Move the profile to the archive?") },
    text = {
        Column(
            Modifier.dialogWidth(LedgeraDialogWidth.confirm)
                .confirmationKeyboardNavigation(viewModel::closeDialog, viewModel::archive),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            Text(profile.shownName(), style = MaterialTheme.typography.titleMedium)
            LText("It leaves the list of profiles, does not sync and opens for viewing and export only. You can return it at any time, here in Settings.")
            FormErrors(state.error)
        }
    },
    confirmButton = { Button(onClick = viewModel::archive, enabled = !state.busy) { LText("Move to the archive") } },
    dismissButton = { TextButton(onClick = viewModel::closeDialog, enabled = !state.busy) { LText("Cancel") } },
)

@Composable
private fun DeleteProfileDialog(
    profile: LedgerProfile,
    encrypted: Boolean,
    state: ProfilesUiState,
    viewModel: ProfilesViewModel,
    pickCopy: (Boolean, (SaveTarget) -> Unit) -> Unit,
) {
    val copy = remember(profile.id) { BackupExportForm(encrypted) }
    FormDialog(
        onDismissRequest = viewModel::closeDialog,
        properties = formProperties(copy.protect, copy.password, copy.repeated),
        title = { LText("Delete the profile?") },
        text = {
            Column(
                // Enter does not delete: only a click does.
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(viewModel::closeDialog) {},
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                Text(profile.shownName(), style = MaterialTheme.typography.titleMedium)
                LText("The ledger, its keys and its settings are deleted from this device. Other devices keep theirs. First Ledgera saves a copy where you choose, and without it nothing is deleted.")
                BackupExportFields(copy)
                FormErrors(state.error)
            }
        },
        confirmButton = {
            DestructiveButton(
                onClick = { viewModel.delete(copy.passwordToUse, pickCopy) },
                label = if (state.busy) "Deleting the profile…" else "Save a copy and delete",
                enabled = !state.busy && copy.problem == null,
            )
        },
        dismissButton = { TextButton(onClick = viewModel::closeDialog, enabled = !state.busy) { LText("Cancel") } },
    )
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
internal fun ProfileForm(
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
    /** What [more] holds, see [formProperties]. */
    input: List<Any?> = emptyList(),
    more: @Composable () -> Unit = {},
) {
    val initialFocus = rememberInitialFocusRequester()
    FormDialog(
        onDismissRequest = onCancel,
        properties = formProperties(name, colour, input),
        title = { LText(title) },
        text = {
            Column(
                Modifier.dialogWidth().formMaxHeight(560.dp).formKeyboardNavigation(onCancel, onSubmit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                Column(
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
                ) {
                    LedgerTextField(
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
                }
                // Not in the scrolled part: there it could be out of sight.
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
                    .clip(CircleShape)
                    .selectable(selected = chosen, role = Role.RadioButton) { onSelect(colour.id) }
                    .semantics { contentDescription = localization.text(colour.label) },
            )
        }
    }
}
