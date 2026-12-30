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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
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

    @Test
    fun theNextPlaceFollowsTheFingerAndOpensOnlyFarEnough() = onUiThread {
        val row = listOf("a", "b", "c")
        var place by mutableStateOf("b")
        val at = mutableMapOf<String, Float>()
        lateinit var state: PlaceTransitionState<String>
        val scene = ImageComposeScene(400, 700) {
            CompositionLocalProvider(LocalPhoneLayout provides true) {
                state = rememberPlaceTransitionState(place)
                PlaceTransition(
                    place,
                    // As on the way back, which the finger must not care about.
                    forward = { _, _ -> false },
                    Modifier.fillMaxSize().swipeBetween(row, place, state) { place = it },
                    state = state,
                ) { shown -> Box(Modifier.fillMaxSize().onGloballyPositioned { at[shown] = it.positionInRoot().x }) }
            }
        }
        var millis = 0L
        fun frames(count: Int) = repeat(count) { millis += 16; scene.render(millis * 1_000_000).close() }
        fun finger(type: PointerEventType, x: Float) {
            scene.sendPointerEvent(type, Offset(x, 300f), type = PointerType.Touch, timeMillis = millis)
            frames(3)
        }
        fun drag(from: Float, to: Float) {
            finger(PointerEventType.Press, from)
            repeat(10) { finger(PointerEventType.Move, from + (to - from) * (it + 1) / 10) }
            // It stands still, so only the distance counts.
            repeat(5) { finger(PointerEventType.Move, to) }
        }
        scene.use {
            frames(3)
            drag(300f, 200f)
            assertEquals(400f, at.getValue("c") - at.getValue("b"), 1f)
            assertTrue(at.getValue("b") in -100f..-40f, "under the finger: ${at["b"]}")
            assertTrue(state.position(row) in 1.1f..1.25f)
            finger(PointerEventType.Release, 200f)
            frames(30)
            assertEquals("b", place)
            assertEquals(0f, at["b"])
            assertEquals(1f, state.position(row))

            drag(380f, 100f)
            finger(PointerEventType.Release, 100f)
            frames(30)
            assertEquals("c", place)
            assertEquals(0f, at["c"])

            // Nothing lies past the end.
            drag(380f, 50f)
            assertEquals(0f, at["c"])
            finger(PointerEventType.Release, 50f)

            drag(50f, 350f)
            assertTrue(at.getValue("b") < 0f)
            finger(PointerEventType.Release, 350f)
            frames(30)
            assertEquals("b", place)
        }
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
