package app.ledgera.settings

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.ui.text.style.TextOverflow
import app.ledgera.localization.LText
import app.ledgera.resources.Res
import app.ledgera.resources.ic_about
import app.ledgera.resources.ic_appearance
import app.ledgera.resources.ic_currencies
import app.ledgera.resources.ic_data
import app.ledgera.resources.ic_general
import app.ledgera.resources.ic_sync
import app.ledgera.resources.ic_wallet
import app.ledgera.shell.PlaceTransition
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LocalPhoneLayout
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource
import app.ledgera.theme.LedgeraSpacing

/** Pages of the Settings tab, in list order. A new card goes on the page of its subject. */
enum class SettingsPage(val label: String, internal val icon: DrawableResource) {
    General("General", Res.drawable.ic_general),
    Appearance("Appearance", Res.drawable.ic_appearance),
    Wallets("Wallets", Res.drawable.ic_wallet),
    Currencies("Currencies", Res.drawable.ic_currencies),
    Sync("Synchronization", Res.drawable.ic_sync),
    Data("Data", Res.drawable.ic_data),
    About("About", Res.drawable.ic_about),
}

/** One scroll position per page, so a page opens where it was left. */
@Stable
class SettingsPageScroll internal constructor(private val states: Map<SettingsPage, ScrollState>) {
    operator fun get(page: SettingsPage): ScrollState = states.getValue(page)
}

@Composable
fun rememberSettingsPageScroll(): SettingsPageScroll =
    SettingsPageScroll(SettingsPage.entries.associateWith { page -> key(page) { rememberScrollState() } })

private val PageListWidth = 200.dp
private val PageListItemHeight = 40.dp

/** Below this width the page list moves above the content as a row of chips. */
internal val SettingsWideWidth = 840.dp

/**
 * Page list on the left and the selected page on the right; in a narrow window the list becomes
 * chips above the page. [badges] marks pages that hold something waiting for the user.
 *
 * On a phone the list is a screen of its own ([listOpen]) that says under each page what is set there
 * ([summaries], already translated), and the page takes its place.
 */
@Composable
internal fun SettingsPagesLayout(
    page: SettingsPage,
    onPageChange: (SettingsPage) -> Unit,
    scroll: SettingsPageScroll,
    badges: Map<SettingsPage, String>,
    modifier: Modifier = Modifier,
    listOpen: Boolean = false,
    summaries: Map<SettingsPage, String> = emptyMap(),
    content: @Composable ColumnScope.(SettingsPage) -> Unit,
) {
    if (LocalPhoneLayout.current) {
        val listScroll = rememberScrollState()
        PlaceTransition(page.takeUnless { listOpen }, forward = { _, to -> to != null }, modifier.fillMaxSize()) { shown ->
            if (shown == null) SettingsPageList(badges, summaries, listScroll, onPageChange) else PageContent(shown, scroll, Modifier, content)
        }
        return
    }
    val further = { from: SettingsPage, to: SettingsPage -> to > from }
    BoxWithConstraints(modifier.fillMaxSize()) {
        if (maxWidth >= SettingsWideWidth) {
            Row(Modifier.fillMaxSize()) {
                Column(
                    Modifier
                        .fillMaxHeight()
                        .verticalScroll(rememberScrollState())
                        .padding(start = LedgeraSpacing.page, top = LedgeraSpacing.page, bottom = LedgeraSpacing.page)
                        .width(PageListWidth)
                        .selectableGroup(),
                    verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
                ) {
                    SettingsPage.entries.forEach { item ->
                        PageListItem(item, selected = item == page, badge = badges[item], onClick = { onPageChange(item) })
                    }
                }
                PlaceTransition(page, further, Modifier.weight(1f).fillMaxHeight()) { PageContent(it, scroll, Modifier, content) }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                CompactChipFlow(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = LedgeraSpacing.page, vertical = LedgeraSpacing.md)
                        .selectableGroup(),
                ) {
                    SettingsPage.entries.forEach { item ->
                        FilterChip(
                            selected = item == page,
                            onClick = { onPageChange(item) },
                            label = { LText(item.label) },
                            trailingIcon = badges[item]?.let { badge -> { Badge { Text(badge) } } },
                        )
                    }
                }
                // Parts the chips from cards that have scrolled under them.
                HorizontalDivider(
                    color = if (scroll[page].canScrollBackward) MaterialTheme.colorScheme.outlineVariant else Color.Transparent,
                )
                PlaceTransition(page, further, Modifier.weight(1f).fillMaxWidth()) { PageContent(it, scroll, Modifier, content) }
            }
        }
    }
}

/**
 * Chips at their drawn size, wrapping onto more lines. Without this each chip reserves a 48dp touch
 * target, which leaves wide gaps between lines and shifts narrow chips away from the text edge.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun CompactChipFlow(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
        FlowRow(
            modifier,
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        ) { content() }
    }
}

@Composable
private fun PageListItem(page: SettingsPage, selected: Boolean, badge: String?, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = PageListItemHeight)
            .clip(MaterialTheme.shapes.medium)
            .background(if (selected) scheme.secondaryContainer else Color.Transparent)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .padding(horizontal = LedgeraSpacing.md, vertical = LedgeraSpacing.sm),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        LText(
            page.label,
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.labelLarge,
            color = if (selected) scheme.onSecondaryContainer else scheme.onSurfaceVariant,
        )
        badge?.let { Badge { Text(it) } }
    }
}

@Composable
private fun PageContent(
    page: SettingsPage,
    scroll: SettingsPageScroll,
    modifier: Modifier,
    content: @Composable ColumnScope.(SettingsPage) -> Unit,
) {
    // Keyed by page: a menu or a half-typed field of one page must not carry over to the next.
    key(page) {
        Column(
            modifier
                .fillMaxSize()
                .verticalScroll(scroll[page])
                .padding(horizontal = LedgeraSpacing.page)
                // The bar over the screen of a phone already keeps the distance.
                .padding(top = if (LocalPhoneLayout.current) LedgeraSpacing.phoneBar else LedgeraSpacing.page, bottom = LedgeraSpacing.page),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.section),
        ) {
            content(page)
        }
    }
}

/** The first screen of the settings of a phone. */
@Composable
private fun SettingsPageList(
    badges: Map<SettingsPage, String>,
    summaries: Map<SettingsPage, String>,
    scroll: ScrollState,
    onOpen: (SettingsPage) -> Unit,
) {
    Column(Modifier.fillMaxSize().verticalScroll(scroll).padding(horizontal = LedgeraSpacing.page, vertical = LedgeraSpacing.phoneBar)) {
        SettingsPage.entries.forEach { page ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.medium)
                    .clickable(role = Role.Button) { onOpen(page) }
                    .heightIn(min = 64.dp)
                    .padding(horizontal = LedgeraSpacing.card, vertical = LedgeraSpacing.sm),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg),
            ) {
                Icon(painterResource(page.icon), contentDescription = null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.primary)
                Column(Modifier.weight(1f)) {
                    LText(page.label, style = MaterialTheme.typography.bodyLarge)
                    summaries[page]?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
                badges[page]?.let { Badge { Text(it) } }
            }
        }
    }
}

/** What the Synchronization page shows in the list: an error first, else how many replaced edits wait. */
internal fun syncPageBadge(state: SyncUiState): String? = when {
    !state.enabled -> null
    state.error != null || state.keyLost || state.status?.lastError != null -> "!"
    state.conflictTotal > 99 -> "99+"
    state.conflictTotal > 0 -> state.conflictTotal.toString()
    else -> null
}
