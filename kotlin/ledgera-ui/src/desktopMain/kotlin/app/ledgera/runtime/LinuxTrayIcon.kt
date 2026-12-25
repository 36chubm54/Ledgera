package app.ledgera.runtime

import java.awt.Frame
import java.awt.Image
import java.awt.Rectangle
import java.awt.RenderingHints
import java.awt.Shape
import java.awt.SystemTray
import java.awt.TrayIcon
import java.awt.Window
import java.awt.event.ComponentAdapter
import java.awt.event.ComponentEvent
import java.awt.geom.Area
import java.awt.image.BufferedImage

/**
 * Fits the icon to the place a Linux panel gives it.
 *
 * AWT always draws a 24 px icon on an opaque window, while GNOME makes that window 16 px: only the icon's corner
 * stays visible, on a light square. So the icon is drawn at the window's own size, and the window is cut along the
 * icon's outline, which leaves the panel's colour in the corners.
 */
internal object LinuxTrayIcon {
    fun isCurrentOs(): Boolean {
        val os = System.getProperty("os.name").orEmpty().lowercase()
        return !os.contains("mac") && !os.contains("win")
    }

    /** Puts [icon] into the tray and keeps it fitted when the panel resizes it. */
    fun add(icon: TrayIcon, sizes: List<Image>) {
        icon.isImageAutoSize = false
        val before = Window.getWindows().toSet()
        SystemTray.getSystemTray().add(icon)
        // The only frame AWT opens for an icon is the one it embeds into the panel.
        val frame = Window.getWindows().filterIsInstance<Frame>().firstOrNull { it !in before }
        if (frame == null) {
            icon.isImageAutoSize = true
            return
        }
        frame.addComponentListener(object : ComponentAdapter() {
            override fun componentResized(event: ComponentEvent) = fit(icon, frame, sizes)
        })
        fit(icon, frame, sizes)
    }

    private fun fit(icon: TrayIcon, frame: Frame, sizes: List<Image>) {
        if (frame.width <= 0 || frame.height <= 0) return
        val image = trayImage(sizes, frame.width, frame.height)
        icon.image = image
        // Without the cut the icon only keeps its square corners.
        runCatching { frame.shape = opaqueShape(image) }
    }
}

/** The icon centred in [width] x [height]; every pixel is either solid or absent, as the window's outline is. */
internal fun trayImage(sizes: List<Image>, width: Int, height: Int): BufferedImage {
    val side = minOf(width, height)
    val source = sizes.filter { it.getWidth(null) >= side }.minByOrNull { it.getWidth(null) }
        ?: sizes.maxBy { it.getWidth(null) }
    val image = BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB)
    image.createGraphics().apply {
        setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BICUBIC)
        drawImage(source, (width - side) / 2, (height - side) / 2, side, side, null)
        dispose()
    }
    for (y in 0 until height) for (x in 0 until width) {
        val argb = image.getRGB(x, y)
        image.setRGB(x, y, if (argb ushr 24 >= 128) argb or (0xFF shl 24) else 0)
    }
    return image
}

/** The outline of the solid pixels of [image]. */
internal fun opaqueShape(image: BufferedImage): Shape = Area().apply {
    for (y in 0 until image.height) {
        var x = 0
        while (x < image.width) {
            val start = x
            while (x < image.width && image.getRGB(x, y) ushr 24 != 0) x++
            if (x > start) add(Area(Rectangle(start, y, x - start, 1))) else x++
        }
    }
}
