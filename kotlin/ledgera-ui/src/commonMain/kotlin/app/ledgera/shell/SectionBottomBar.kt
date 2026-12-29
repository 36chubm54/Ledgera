package app.ledgera.shell

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.unit.Density
import androidx.compose.ui.platform.LocalDensity
import app.ledgera.resources.ic_sections
import app.ledgera.resources.ic_sections_selected
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageActionItems
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.theme.LedgeraSpacing
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.heading
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.IconButton
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.resources.Res
import app.ledgera.resources.ic_more
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.painterResource

/** What Material gives a navigation bar. */
internal val SectionBottomBarHeight = 80.dp

/** Where the shell keeps its list of sections. */
enum class SectionBar {
    /** Beside the screen: the desktop and wide Android windows. */
    Side,

    /** Under the screen, on a phone. */
    Bottom,

    /** Nowhere, while the on-screen keyboard is open on a phone. */
    Hidden,
}

/** The sections a phone keeps one tap away; the rest are under "More". */
internal val BOTTOM_BAR_SECTIONS = listOf(
    DesktopSection.Operations,
    DesktopSection.Dashboard,
    DesktopSection.Mandatory,
    DesktopSection.Analytics,
)

/** Settings are not among them: a phone keeps them in [SectionTopBar]. */
internal val MORE_SECTIONS = DesktopSection.entries - BOTTOM_BAR_SECTIONS.toSet() - DesktopSection.Settings

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SectionBottomBar(
    selected: DesktopSection,
    waitingPayments: Int,
    onOpen: (DesktopSection) -> Unit,
) {
    var moreOpen by remember { mutableStateOf(false) }
    Column {
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        NavigationBar(
            // The same surface as the strip under the system buttons below the bar.
            containerColor = MaterialTheme.colorScheme.surface,
            tonalElevation = 0.dp,
            windowInsets = WindowInsets(0, 0, 0, 0),
        ) {
            BOTTOM_BAR_SECTIONS.forEach { section ->
                NavigationBarItem(
                    selected = section == selected,
                    onClick = { onOpen(section) },
                    icon = {
                        val waiting = if (section == DesktopSection.Mandatory) waitingPayments else 0
                        BadgedBox(badge = { if (waiting > 0) Badge { Text(badgeText(waiting)) } }) {
                            NavigationIcon(section.iconResources(), selected = section == selected)
                        }
                    },
                    // The full word does not fit a fifth of a phone in Russian.
                    label = { BarLabel(if (section == DesktopSection.Mandatory) "Payments" else section.label) },
                )
            }
            NavigationBarItem(
                selected = selected in MORE_SECTIONS,
                onClick = { moreOpen = true },
                icon = {
                    NavigationIcon(
                        NavigationIconResources(Res.drawable.ic_sections, Res.drawable.ic_sections_selected),
                        selected = selected in MORE_SECTIONS,
                    )
                },
                label = { BarLabel("More") },
            )
        }
    }
    if (moreOpen) {
        MoreSectionsSheet(selected, onOpen = onOpen, onClosed = { moreOpen = false })
    }
}

@Composable
private fun BarLabel(text: String) {
    // A fifth of a phone does not hold the words at the largest font sizes of the system.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.1f))) {
        LText(
            text,
            style = MaterialTheme.typography.labelSmall,
            textAlign = TextAlign.Center,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MoreSectionsSheet(
    selected: DesktopSection,
    onOpen: (DesktopSection) -> Unit,
    onClosed: () -> Unit,
) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    // Material's own handle carries an English hint, whatever the language of the app.
    ModalBottomSheet(onDismissRequest = onClosed, sheetState = sheet, dragHandle = null) {
        Box(
            Modifier
                .padding(vertical = 16.dp)
                .align(Alignment.CenterHorizontally)
                .size(width = 32.dp, height = 4.dp)
                .background(MaterialTheme.colorScheme.outlineVariant, CircleShape),
        )
        Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            MORE_SECTIONS.forEach { section ->
                val current = section == selected
                ListItem(
                    headlineContent = { LText(section.label) },
                    leadingContent = { NavigationIcon(section.iconResources(), selected = current) },
                    colors = ListItemDefaults.colors(
                        containerColor = if (current) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent,
                    ),
                    modifier = Modifier
                        .clip(MaterialTheme.shapes.large)
                        .selectable(selected = current, role = Role.Tab) {
                            onOpen(section)
                            scope.launch { sheet.hide() }.invokeOnCompletion { onClosed() }
                        },
                )
            }
        }
    }
}

/** The name of the open section and what else can be done, with the settings at the end, over the screen of a phone. */
@Composable
internal fun SectionTopBar(selected: DesktopSection, menu: List<PageAction>, onOpen: (DesktopSection) -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(SectionTopBarHeight).background(MaterialTheme.colorScheme.surface).padding(start = LedgeraSpacing.page, end = LedgeraSpacing.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LText(
            selected.label,
            Modifier.weight(1f).semantics { heading() },
            style = MaterialTheme.typography.titleLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (selected != DesktopSection.Settings) TopBarMenu(menu, onSettings = { onOpen(DesktopSection.Settings) })
    }
}

@Composable
private fun TopBarMenu(actions: List<PageAction>, onSettings: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) {
            Icon(
                painterResource(Res.drawable.ic_more),
                contentDescription = LocalAppLocalization.current.text("More"),
                Modifier.size(24.dp),
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            PageActionItems(actions, onClose = { open = false })
            if (actions.isNotEmpty()) HorizontalDivider()
            PageActionItems(listOf(PageAction(DesktopSection.Settings.label, onClick = onSettings)), onClose = { open = false })
        }
    }
}

private val SectionTopBarHeight = 56.dp
