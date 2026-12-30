package app.ledgera.shell

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.unit.Density
import androidx.compose.ui.platform.LocalDensity
import app.ledgera.resources.ic_sections
import app.ledgera.resources.ic_sections_selected
import app.ledgera.ui.PageAction
import app.ledgera.ui.PageActionItems
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.theme.LedgeraSpacing
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.heading
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.IconButton
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.foundation.BorderStroke
import androidx.compose.material3.Badge
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.AnnotatedString
import kotlin.math.ceil
import app.ledgera.localization.LText
import app.ledgera.resources.Res
import app.ledgera.resources.ic_arrow_back
import app.ledgera.resources.ic_more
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

/** The sections a phone keeps one tap away; the rest are tabs of "More". */
internal val BOTTOM_BAR_SECTIONS = listOf(
    DesktopSection.Operations,
    DesktopSection.Dashboard,
    DesktopSection.Mandatory,
    DesktopSection.Analytics,
)

/** Settings are not among them: a phone keeps them in [SectionTopBar]. */
internal val MORE_SECTIONS = DesktopSection.entries - BOTTOM_BAR_SECTIONS.toSet() - DesktopSection.Settings

/** What a phone calls the section, in its bars: the full word does not fit a fifth of it in Russian. */
internal val DesktopSection.barLabel: String
    get() = if (this == DesktopSection.Mandatory) "Payments" else label

/** From left to right as the bottom bar and the tabs of "More" show them; the settings lie behind them all. */
internal val PHONE_SECTION_ORDER = BOTTOM_BAR_SECTIONS + MORE_SECTIONS + DesktopSection.Settings

@Composable
internal fun SectionBottomBar(
    selected: DesktopSection,
    waitingPayments: Int,
    /** The tab "More" opens. */
    moreSection: DesktopSection,
    onOpen: (DesktopSection) -> Unit,
) {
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
                    label = { BarLabel(section.barLabel) },
                )
            }
            NavigationBarItem(
                selected = selected in MORE_SECTIONS,
                onClick = { if (selected !in MORE_SECTIONS) onOpen(moreSection) },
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
}

@Composable
private fun BarLabel(text: String) {
    // A fifth of a phone does not hold the words at the largest font sizes of the system.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.1f))) {
        SectionName(text, MaterialTheme.typography.labelSmall, maxLines = 1)
    }
}

/** The name of a section, drawn smaller rather than cut inside a word. */
@Composable
internal fun SectionName(
    text: String,
    style: TextStyle,
    maxLines: Int,
    modifier: Modifier = Modifier,
    align: TextAlign = TextAlign.Center,
) {
    BasicText(
        LocalAppLocalization.current.text(text),
        modifier,
        style = style.copy(color = LocalContentColor.current, textAlign = align),
        maxLines = maxLines,
        autoSize = remember(style) { WholeWords(style.fontSize) },
    )
}

/** Shrinks a label until no word of it is cut, for the long names of the sections in Kazakh. */
private data class WholeWords(private val largest: TextUnit) : TextAutoSize {
    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        var size = largest
        while (size.value > SMALLEST_LABEL) {
            val end = performLayout(constraints, text, size).getLineEnd(0, visibleEnd = true)
            if (end >= text.length || text[end].isWhitespace() || (end > 0 && text[end - 1].isWhitespace())) break
            size = (size.value - 0.5f).sp
        }
        return size
    }
}

private const val SMALLEST_LABEL = 8f

/** The panel over the screen of a phone: what is open and what can be done about it. */
@Composable
internal fun PhoneTopBar(title: String, onBack: (() -> Unit)? = null, actions: @Composable () -> Unit = {}) {
    Surface(
        Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.page, vertical = LedgeraSpacing.phoneBar),
        // The look of the cards under it, and their edges.
        shape = MaterialTheme.shapes.medium,
        color = CardDefaults.cardColors().containerColor,
        contentColor = MaterialTheme.colorScheme.onSurface,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
    ) {
        Row(
            Modifier.heightIn(min = PhoneTopBarHeight).padding(start = if (onBack == null) LedgeraSpacing.card else 0.dp, end = 0.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            onBack?.let {
                IconButton(onClick = it) {
                    Icon(
                        painterResource(Res.drawable.ic_arrow_back),
                        contentDescription = LocalAppLocalization.current.text("Back"),
                        Modifier.size(24.dp),
                    )
                }
            }
            SectionName(
                title,
                MaterialTheme.typography.titleLarge,
                maxLines = 2,
                Modifier.weight(1f).semantics { heading() },
                TextAlign.Start,
            )
            actions()
        }
    }
}

/** The name of the open section, its actions and the settings at the end of them. */
@Composable
internal fun SectionTopBar(
    selected: DesktopSection,
    menu: List<PageAction>,
    /** Which profile is open, when there are several. */
    profile: @Composable () -> Unit = {},
    onSettings: () -> Unit,
) = PhoneTopBar(if (selected in MORE_SECTIONS) "More" else selected.barLabel) {
    profile()
    TopBarMenu(menu, onSettings)
}

/**
 * The sections under "More", in a row that scrolls sideways. The mark stands at [position], a place
 * among [MORE_SECTIONS], so it moves together with the screens under the finger.
 */
@Composable
internal fun MoreSectionTabs(selected: DesktopSection, position: () -> Float, onOpen: (DesktopSection) -> Unit) {
    val scroll = rememberScrollState()
    val places = remember { mutableStateMapOf<DesktopSection, IntRange>() }
    val colors = MaterialTheme.colorScheme
    val markShape = MaterialTheme.shapes.medium
    // The tab a swipe opened may be past the edge.
    LaunchedEffect(selected) {
        withFrameNanos { }
        val place = places[selected] ?: return@LaunchedEffect
        scroll.animateScrollTo((place.first + place.last - scroll.viewportSize) / 2)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .horizontalScroll(scroll)
            .padding(horizontal = LedgeraSpacing.page)
            .drawBehind {
                val mark = mark(position(), places) ?: return@drawBehind
                val height = TabMarkHeight.toPx()
                translate(mark.start, (size.height - height) / 2) {
                    drawOutline(markShape.createOutline(Size(mark.endInclusive - mark.start, height), layoutDirection, this), colors.primary)
                }
            }
            .selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xs),
    ) {
        MORE_SECTIONS.forEach { section ->
            Box(
                Modifier
                    .onPlaced { places[section] = it.positionInParent().x.toInt().let { x -> x..x + it.size.width } }
                    .selectable(selected = section == selected, role = Role.Tab, interactionSource = null, indication = null) { onOpen(section) }
                    .heightIn(min = 48.dp),
                contentAlignment = Alignment.Center,
            ) {
                val label = @Composable { modifier: Modifier, color: Color ->
                    LText(
                        section.label,
                        modifier.padding(horizontal = LedgeraSpacing.md),
                        color = color,
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                    )
                }
                label(Modifier, colors.onSurfaceVariant)
                // The part of the word that lies under the mark, in the color that reads on it.
                label(
                    Modifier.clearAndSetSemantics { }.drawWithContent {
                        val mark = mark(position(), places) ?: return@drawWithContent
                        val start = (places[section] ?: return@drawWithContent).first
                        if (mark.endInclusive <= start || mark.start >= start + size.width) return@drawWithContent
                        clipRect(left = mark.start - start, right = mark.endInclusive - start) { this@drawWithContent.drawContent() }
                    },
                    colors.onPrimary,
                )
            }
        }
    }
}

/** The edges of the mark at [position], between the [places] of the tabs on both sides of it. */
private fun mark(position: Float, places: Map<DesktopSection, IntRange>): ClosedFloatingPointRange<Float>? {
    val at = position.coerceIn(0f, MORE_SECTIONS.lastIndex.toFloat())
    val left = places[MORE_SECTIONS[at.toInt()]] ?: return null
    val right = places[MORE_SECTIONS[ceil(at).toInt()]] ?: return null
    val part = at - at.toInt()
    return left.first + (right.first - left.first) * part..left.last + (right.last - left.last) * part
}

@Composable
private fun TopBarMenu(actions: List<PageAction>, onSettings: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) {
            Icon(
                painterResource(Res.drawable.ic_more),
                contentDescription = LocalAppLocalization.current.text("Actions"),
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

private val PhoneTopBarHeight = 52.dp
private val TabMarkHeight = 36.dp
