package app.ledgera.shell

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import app.ledgera.theme.LocalPhoneLayout
import kotlinx.coroutines.flow.first

/** Between [LedgerNavigation], which remembers how far a tab was scrolled, and the tab's list. */
class PlaceScroll {
    /** Set by the tab while it is on screen. */
    var read: (() -> ListPosition)? = null

    /** Where the list stood when its tab was left. A phone opens the tab there again. */
    internal var left: ListPosition? = null

    /** Where the list has to go; the tab clears it when it is there. */
    var wanted by mutableStateOf<ListPosition?>(null)

    /** Waits until the list stands where Back left it, so that nothing else scrolls it meanwhile. */
    suspend fun awaitRestored() {
        snapshotFlow { wanted }.first { it == null }
    }
}

/** The state of a tab's main list, which goes back to its place once there are rows ([ready]). */
@Composable
fun rememberPlaceListState(scroll: PlaceScroll, ready: Boolean, page: ScrollState? = null): LazyListState {
    val keeps = LocalPhoneLayout.current
    val list = remember {
        if (keeps && scroll.wanted == null) scroll.wanted = scroll.left
        val start = scroll.wanted
        LazyListState(start?.index ?: 0, start?.offset ?: 0)
    }
    DisposableEffect(scroll, page) {
        val read = { ListPosition(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset, page?.value ?: 0) }
        scroll.read = read
        onDispose {
            scroll.left = read()
            if (scroll.read === read) scroll.read = null
        }
    }
    LaunchedEffect(scroll.wanted, ready) {
        val wanted = scroll.wanted
        if (wanted == null || !ready) return@LaunchedEffect
        list.scrollToItem(wanted.index, wanted.offset)
        page?.scrollTo(wanted.page)
        scroll.wanted = null
    }
    return list
}
