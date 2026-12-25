package app.ledgera.runtime

import java.awt.AWTEvent
import java.awt.AWTException
import java.awt.EventQueue
import java.awt.Frame
import java.awt.Image
import java.awt.Rectangle
import java.awt.RenderingHints
import java.awt.Shape
import java.awt.SystemTray
import java.awt.Toolkit
import java.awt.TrayIcon
import java.awt.Window
import java.awt.event.AWTEventListener
import java.awt.event.ComponentEvent
import java.awt.geom.Area
import java.awt.image.BufferedImage
import java.beans.PropertyChangeListener

/**
 * Fits the icon to the place a Linux panel gives it.
 *
 * AWT always draws a 24 px icon on an opaque window, while GNOME makes that window 16 px: only the icon's corner
 * stays visible, on a light square. So the icon is drawn at the window's own size, and the window is cut along the
 * icon's outline, which leaves the panel's colour in the corners.
 *
 * AWT opens a new, uncut window by itself whenever the panel starts its tray again (GNOME does so after the lock
 * screen), so the windows are watched for as long as the icon is there. Depending on which window the panel closes
 * first, AWT drops the icon instead; then it is added again.
 */
internal class LinuxTrayIcon(private val icon: TrayIcon, private val sizes: List<Image>) {
    private val windows = AWTEventListener { event ->
        val frame = event.source as? Frame
        if (frame != null && frame.isTrayWindow() &&
            (event.id == ComponentEvent.COMPONENT_SHOWN || event.id == ComponentEvent.COMPONENT_RESIZED)
        ) {
            fit(frame)
        }
    }

    // Kept: while the panel has no tray, getSystemTray() throws.
    private val tray = SystemTray.getSystemTray()

    private val trayStarted = PropertyChangeListener { event ->
        // Later, because AWT restores the icons it kept right after this event.
        if (event.newValue != null) EventQueue.invokeLater(::restore)
    }
    private var added = false

    fun add() {
        icon.isImageAutoSize = false
        tray.addPropertyChangeListener(TRAY_PROPERTY, trayStarted)
        Toolkit.getDefaultToolkit().addAWTEventListener(windows, AWTEvent.COMPONENT_EVENT_MASK)
        try {
            tray.add(icon)
        } catch (error: AWTException) {
            stopWatching()
            throw error
        }
        added = true
        Window.getWindows().filterIsInstance<Frame>().filter { it.isTrayWindow() && it.isDisplayable }.forEach(::fit)
    }

    fun remove() {
        added = false
        stopWatching()
        tray.remove(icon)
    }

    private fun restore() {
        if (added && icon !in tray.trayIcons) runCatching { tray.add(icon) }
    }

    private fun stopWatching() {
        tray.removePropertyChangeListener(TRAY_PROPERTY, trayStarted)
        Toolkit.getDefaultToolkit().removeAWTEventListener(windows)
    }

    private fun fit(frame: Frame) {
        if (frame.width <= 0 || frame.height <= 0) return
        val image = trayImage(sizes, frame.width, frame.height)
        icon.image = image
        // Without the cut the icon only keeps its square corners.
        runCatching { frame.shape = opaqueShape(image) }
    }

    /** The frame AWT embeds into the panel; it has no public type. */
    private fun Frame.isTrayWindow() = javaClass.name.endsWith("XTrayIconEmbeddedFrame")

    companion object {
        private const val TRAY_PROPERTY = "systemTray"

        fun isCurrentOs(): Boolean {
            val os = System.getProperty("os.name").orEmpty().lowercase()
            return !os.contains("mac") && !os.contains("win")
        }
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
