package app.ledgera.runtime

import java.awt.BorderLayout
import java.awt.Color
import java.awt.Dimension
import java.awt.EventQueue
import java.awt.Font
import java.awt.MouseInfo
import java.awt.Point
import java.awt.event.WindowAdapter
import java.awt.event.WindowEvent
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import javax.swing.BorderFactory
import javax.swing.JDialog
import javax.swing.JMenuItem
import javax.swing.JPanel
import javax.swing.JPopupMenu
import javax.swing.event.PopupMenuEvent
import javax.swing.event.PopupMenuListener
import javax.swing.plaf.basic.BasicMenuItemUI

/** Colours of the menu, close to what GNOME and KDE use. */
internal enum class TrayMenuColors(
    val background: Color,
    val text: Color,
    val disabled: Color,
    val hover: Color,
    val line: Color,
) {
    LIGHT(Color(0xFAFAFA), Color(0x1E1E1E), Color(0x8A8A8A), Color(0xE4E4E4), Color(0xD0D0D0)),
    DARK(Color(0x2D2D2D), Color(0xF2F2F2), Color(0x8A8A8A), Color(0x454545), Color(0x4A4A4A)),
}

/**
 * The tray menu on Linux. AWT paints its own menu there in one grey style; this one takes light
 * or dark colours from the desktop, asked again every time the menu opens.
 */
internal class LinuxTrayMenu(private val isDark: () -> Boolean = { LinuxTheme().isDark() }) : TrayMenu {
    // Asking the desktop starts a process: keep it off the event thread.
    private val executor: ExecutorService = Executors.newSingleThreadExecutor { task ->
        Thread(task, "ledgera-tray-menu").apply { isDaemon = true }
    }
    private var host: JDialog? = null

    override fun show(entries: List<TrayMenuEntry>) {
        val at = MouseInfo.getPointerInfo()?.location ?: return
        executor.execute {
            val dark = runCatching(isDark).getOrDefault(false)
            EventQueue.invokeLater { open(entries, if (dark) TrayMenuColors.DARK else TrayMenuColors.LIGHT, at) }
        }
    }

    private fun open(entries: List<TrayMenuEntry>, colors: TrayMenuColors, at: Point) {
        host?.dispose()
        // A popup needs a window with the focus: losing it is what closes the menu.
        val window = JDialog().apply {
            isUndecorated = true
            type = java.awt.Window.Type.POPUP
            isAlwaysOnTop = true
            setSize(1, 1)
            location = at
        }
        host = window
        val menu = trayPopup(entries, colors)
        menu.addPopupMenuListener(object : PopupMenuListener {
            override fun popupMenuWillBecomeVisible(event: PopupMenuEvent) = Unit
            override fun popupMenuWillBecomeInvisible(event: PopupMenuEvent) = closeHost()
            override fun popupMenuCanceled(event: PopupMenuEvent) = closeHost()
            private fun closeHost() = EventQueue.invokeLater {
                window.dispose()
                if (host === window) host = null
            }
        })
        window.addWindowFocusListener(object : WindowAdapter() {
            override fun windowLostFocus(event: WindowEvent) {
                menu.isVisible = false
            }
        })
        window.isVisible = true
        // Swing moves the menu up or left itself when it does not fit under the pointer.
        menu.show(window.contentPane, 0, 0)
        window.toFront()
        window.requestFocus()
    }

    override fun close() {
        executor.shutdown()
        host?.dispose()
        host = null
    }
}

internal fun trayPopup(entries: List<TrayMenuEntry>, colors: TrayMenuColors): JPopupMenu = JPopupMenu().apply {
    // The menu is larger than its 1 px window, so it must be a window of its own.
    isLightWeightPopupEnabled = false
    background = colors.background
    border = BorderFactory.createCompoundBorder(
        BorderFactory.createLineBorder(colors.line),
        BorderFactory.createEmptyBorder(4, 0, 4, 0),
    )
    entries.forEach { entry ->
        if (entry.startsGroup) add(separator(colors))
        add(
            JMenuItem(entry.label).apply {
                setUI(TrayMenuItemUI(colors))
                font = Font(Font.SANS_SERIF, Font.PLAIN, 13)
                isOpaque = true
                background = colors.background
                foreground = colors.text
                border = BorderFactory.createEmptyBorder(6, 8, 6, 24)
                isEnabled = entry.enabled
                addActionListener { entry.action() }
            },
        )
    }
}

private fun separator(colors: TrayMenuColors) = JPanel(BorderLayout()).apply {
    background = colors.background
    border = BorderFactory.createEmptyBorder(4, 0, 4, 0)
    add(
        JPanel().apply {
            background = colors.line
            preferredSize = Dimension(1, 1)
        },
    )
}

/** The look and feel sets its own colours when it is installed: these replace them. */
private class TrayMenuItemUI(private val colors: TrayMenuColors) : BasicMenuItemUI() {
    override fun installDefaults() {
        super.installDefaults()
        selectionBackground = colors.hover
        selectionForeground = colors.text
        disabledForeground = colors.disabled
    }
}
