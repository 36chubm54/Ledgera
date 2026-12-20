package app.ledgera.runtime

import java.awt.image.BufferedImage
import kotlin.test.Test
import kotlin.test.assertEquals

class DesktopWindowIconsTest {
    @Test
    fun loadsEveryDrawnSizeAtItsOwnResolution() {
        val icons = DesktopWindowIcons.load()

        assertEquals(DesktopWindowIcons.Sizes, icons.map { (it as BufferedImage).width })
        assertEquals(DesktopWindowIcons.Sizes, icons.map { (it as BufferedImage).height })
    }
}
