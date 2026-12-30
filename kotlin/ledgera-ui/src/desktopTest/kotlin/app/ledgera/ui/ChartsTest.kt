package app.ledgera.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class ChartsTest {
    @Test
    fun aPointerFindsTheNearestMonth() {
        val at = { x: Float -> capitalPointAt(x, width = 400f, inset = 50f, count = 4) }
        assertEquals(0, at(0f))
        assertEquals(0, at(99f))
        assertEquals(1, at(101f))
        assertEquals(3, at(400f))
        assertEquals(0, capitalPointAt(200f, width = 400f, inset = 50f, count = 1))
    }
}
