package app.ledgera.ui

import kotlinx.coroutines.delay
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.resources.Res
import app.ledgera.resources.ic_add
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LedgeraSpacing
import org.jetbrains.compose.resources.painterResource

/** Something a page can do, as a line of a menu. */
class PageAction(val label: String, val enabled: Boolean = true, val onClick: () -> Unit)

/** What the open page of a phone hands to the shell: its menu stands in the bar over the screen. */
class PhonePage {
    private var owner: Any? = null

    var menu: List<PageAction> by mutableStateOf(emptyList())
        private set

    internal fun show(page: Any, menu: List<PageAction>) {
        owner = page
        this.menu = menu
    }

    /** The next page may have come before this one goes. */
    internal fun hide(page: Any) {
        if (owner !== page) return
        owner = null
        menu = emptyList()
    }
}

/** Null where pages keep their actions to themselves: on the desktop. */
val LocalPhonePage = staticCompositionLocalOf<PhonePage?> { null }

@Composable
internal fun PublishPhonePage(menu: List<PageAction>) {
    val shell = LocalPhonePage.current ?: return
    val page = remember { Any() }
    SideEffect { shell.show(page, menu) }
    DisposableEffect(shell) { onDispose { shell.hide(page) } }
}

internal val CreateButtonSize = 56.dp

/** The height at the end of a list that keeps its last row clear of the "+" button; zero without one. */
internal val LocalCreateButtonRoom = compositionLocalOf<Dp> { 0.dp }

/** For the lists of a page that has the "+" button; [toEdge] for the one with `listToEdge` of [PageScaffold]. */
@Composable
fun createButtonPadding(toEdge: Boolean = false): PaddingValues {
    val button = LocalCreateButtonScroll.current
    // Without the list there is nothing left to scroll the button back with.
    DisposableEffect(button) { onDispose { button?.shown = true } }
    return PaddingValues(bottom = LocalCreateButtonRoom.current + if (toEdge) LedgeraSpacing.page else 0.dp)
}

/**
 * Takes the "+" button off the rows while the finger moves down the page, and brings it back on the
 * way up and at the end, where [LocalCreateButtonRoom] keeps the last row clear of it.
 */
internal class CreateButtonScroll : NestedScrollConnection {
    var shown by mutableStateOf(true)

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (available.y != 0f || consumed.y > 0f) shown = true else if (consumed.y < 0f) shown = false
        return Offset.Zero
    }
}

internal val LocalCreateButtonScroll = compositionLocalOf<CreateButtonScroll?> { null }

/** Scrolls what has just opened into view, clear of the "+" button. */
@Composable
internal fun Modifier.shownAboveCreateButton(): Modifier {
    val requester = remember { BringIntoViewRequester() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    val room = with(LocalDensity.current) { (LocalCreateButtonRoom.current + LedgeraSpacing.page).toPx() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        suspend fun show() = requester.bringIntoView(Rect(0f, 0f, size.width.toFloat(), size.height + room))
        show()
        // While it opens, the page may still be too short to be scrolled as far as needed.
        delay(LedgeraMotion.PLACE_MILLIS.toLong())
        show()
    }
    return bringIntoViewRequester(requester).onSizeChanged { size = it }
}

/**
 * [CreateButton] as [scroll] shows it, with the edge of the page around it. The edge is inside of what
 * fades: a fading layer is cut at its bounds, and the shadow would end in a rectangle.
 */
@Composable
internal fun ScrollingCreateButton(actions: List<PageAction>, scroll: CreateButtonScroll, modifier: Modifier = Modifier) {
    AnimatedVisibility(
        scroll.shown,
        modifier,
        enter = fadeIn(LedgeraMotion.feedback()) + scaleIn(LedgeraMotion.feedback(), initialScale = 0.6f),
        exit = fadeOut(LedgeraMotion.feedback()) + scaleOut(LedgeraMotion.feedback(), targetScale = 0.6f),
    ) { CreateButton(actions, Modifier.padding(LedgeraSpacing.page)) }
}

/** The "+" of a phone: does the only action at once, or opens the choice and turns into a cross. */
@Composable
internal fun CreateButton(actions: List<PageAction>, modifier: Modifier = Modifier) {
    var open by remember { mutableStateOf(false) }
    val only = actions.singleOrNull()
    val turn by animateFloatAsState(
        if (open) 45f else 0f,
        LedgeraMotion.enter(),
    )
    Box(modifier) {
        FloatingActionButton(
            onClick = { if (only != null) only.onClick() else open = !open },
            // The main button of the page, as in the toolbar of the desktop.
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = MaterialTheme.colorScheme.onPrimary,
        ) {
            Icon(
                painterResource(Res.drawable.ic_add),
                contentDescription = LocalAppLocalization.current.text(only?.label ?: if (open) "Close" else "Add"),
                Modifier.size(24.dp).rotate(turn),
            )
        }
        if (only == null) CreateChoice(actions, open, onClose = { open = false })
    }
}

@Composable
private fun CreateChoice(actions: List<PageAction>, open: Boolean, onClose: () -> Unit) {
    val shown = remember { MutableTransitionState(false) }
    shown.targetState = open
    if (!shown.currentState && !shown.targetState) return
    val gap = with(LocalDensity.current) { LedgeraSpacing.sm.roundToPx() }
    Popup(
        popupPositionProvider = remember(gap) { AboveEnd(gap) },
        onDismissRequest = onClose,
        properties = PopupProperties(focusable = true),
    ) {
        AnimatedVisibility(
            shown,
            enter = fadeIn(tween(LedgeraMotion.FEEDBACK_MILLIS)) +
                slideInVertically(tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) { it / 4 },
            exit = fadeOut(tween(LedgeraMotion.FEEDBACK_MILLIS)) +
                slideOutVertically(tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) { it / 4 },
        ) {
            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                actions.forEach { action ->
                    Surface(
                        onClick = {
                            onClose()
                            action.onClick()
                        },
                        enabled = action.enabled,
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.primaryContainer,
                        contentColor = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = if (action.enabled) 1f else 0.38f),
                        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                    ) {
                        LText(
                            action.label,
                            Modifier.padding(horizontal = 24.dp, vertical = 16.dp),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                }
            }
        }
    }
}

/** Over the button, with the ends in one line. */
private class AboveEnd(private val gap: Int) : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ) = IntOffset(
        x = if (layoutDirection == LayoutDirection.Ltr) anchorBounds.right - popupContentSize.width else anchorBounds.left,
        y = (anchorBounds.top - gap - popupContentSize.height).coerceAtLeast(0),
    )
}
