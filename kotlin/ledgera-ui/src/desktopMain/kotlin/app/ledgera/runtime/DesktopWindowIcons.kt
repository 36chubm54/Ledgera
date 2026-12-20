package app.ledgera.runtime

import java.awt.Image
import javax.imageio.ImageIO

/**
 * The app icon at every size it was drawn at. Windows picks the closest size for the title bar
 * (16 px, 20 px at 125 %), the taskbar (32 px, 40 px at 125 %) and Alt+Tab, so the small sizes
 * stay hand-tuned instead of being scaled down from 256 px, where the gold dot disappears.
 */
object DesktopWindowIcons {
    val Sizes = listOf(16, 20, 32, 40, 48, 64, 128, 256)

    fun load(): List<Image> = Sizes.mapNotNull { size ->
        DesktopWindowIcons::class.java.getResourceAsStream("/icons/ledgera-$size.png")
            ?.use(ImageIO::read)
    }
}
