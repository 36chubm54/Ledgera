package app.ledgera.shell

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.use
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LocalPhoneLayout
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class PlaceTransitionTest {
    @Test
    fun theNextPlaceComesFromTheRightAndThePreviousFromTheLeft() {
        assertTrue(startOf(from = 1, to = 2) > 100f)
        assertTrue(startOf(from = 2, to = 1) < -100f)
    }

    @Test
    fun lessMotionMovesNothing() = assertEquals(0f, startOf(from = 1, to = 2, reduced = true))

    @Test
    fun aSwipeStopsAtTheEndsOfTheRow() {
        val row = listOf("a", "b", "c")
        assertEquals("c", neighbour(row, "b", next = true))
        assertEquals("a", neighbour(row, "b", next = false))
        assertNull(neighbour(row, "c", next = true))
        assertNull(neighbour(row, "a", next = false))
        assertNull(neighbour(row, "x", next = true))
    }

    @Test
    fun theOrderHasEverySectionOnceAndTheSettingsLast() {
        assertEquals(DesktopSection.entries.toSet(), PHONE_SECTION_ORDER.toSet())
        assertEquals(DesktopSection.entries.size, PHONE_SECTION_ORDER.size)
        assertEquals(DesktopSection.Settings, PHONE_SECTION_ORDER.last())
    }

    /** Where [to] stands early in the transition; it must be in its place at the end. */
    private fun startOf(from: Int, to: Int, reduced: Boolean = false): Float {
        var place by mutableStateOf(from)
        val at = mutableMapOf<Int, Float>()
        ImageComposeScene(400, 700) {
            CompositionLocalProvider(LocalPhoneLayout provides true, LocalReducedMotion provides reduced) {
                PlaceTransition(place, forward = { a, b -> b > a }) { shown ->
                    Box(Modifier.fillMaxSize().onGloballyPositioned { at[shown] = it.positionInRoot().x })
                }
            }
        }.use { scene ->
            scene.render(0)
            place = to
            var millis = 0L
            repeat(3) { millis += 8; scene.render(millis * 1_000_000) }
            val start = at.getValue(to)
            repeat(20) { millis += 16; scene.render(millis * 1_000_000) }
            assertEquals(0f, at.getValue(to))
            assertTrue(LedgeraMotion.PLACE_MILLIS in 100..200)
            return start
        }
    }
}
