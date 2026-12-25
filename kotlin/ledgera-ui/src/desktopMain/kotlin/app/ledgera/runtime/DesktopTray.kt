package app.ledgera.runtime

import java.awt.Image
import java.awt.MenuItem
import java.awt.PopupMenu
import java.awt.SystemTray
import java.awt.TrayIcon
import java.awt.event.MouseAdapter
import java.awt.event.MouseEvent
import java.awt.image.BaseMultiResolutionImage

/** Texts of the icon and its menu, already translated. */
data class TrayTexts(
    val tooltip: String,
    val open: String,
    val addExpense: String,
    val addIncome: String,
    val sync: String,
    val exit: String,
)

interface TrayActions {
    fun open()
    fun addExpense()
    fun addIncome()
    fun sync()
    fun exit()
}

/** One line of the icon's menu. */
class TrayMenuEntry(
    val label: String,
    val enabled: Boolean = true,
    /** A separator stands above it. */
    val startsGroup: Boolean = false,
    val action: () -> Unit,
)

internal fun trayMenuEntries(texts: TrayTexts, syncEnabled: Boolean, actions: TrayActions): List<TrayMenuEntry> = listOf(
    TrayMenuEntry(texts.open, action = actions::open),
    TrayMenuEntry(texts.addExpense, startsGroup = true, action = actions::addExpense),
    TrayMenuEntry(texts.addIncome, action = actions::addIncome),
    TrayMenuEntry(texts.sync, enabled = syncEnabled, startsGroup = true, action = actions::sync),
    TrayMenuEntry(texts.exit, startsGroup = true, action = actions::exit),
)

/** A menu in the light or dark theme of the desktop. Called and answered on the AWT event thread. */
internal interface TrayMenu {
    /** Opens the menu at the mouse pointer; the chosen entry's action runs after it closes. */
    fun show(entries: List<TrayMenuEntry>)
    fun close()

    companion object {
        /** Null on macOS, where the AWT menu is the native one. */
        fun forCurrentOs(): TrayMenu? {
            val os = System.getProperty("os.name").orEmpty().lowercase()
            return when {
                os.contains("mac") -> null
                os.contains("win") -> WindowsTrayMenu()
                else -> LinuxTrayMenu()
            }
        }
    }
}

/** The icon in the system tray. Every call belongs on the AWT event thread. */
class DesktopTray(private val actions: TrayActions) {
    private var icon: TrayIcon? = null
    private var linuxIcon: LinuxTrayIcon? = null
    private var entries: List<TrayMenuEntry> = emptyList()

    private var themedMenu: TrayMenu? = null
    private val awtItems = mutableListOf<MenuItem>()

    /** Puts the icon into the tray; false when the desktop refuses it. */
    fun install(): Boolean {
        if (icon != null) return true
        return runCatching {
            val created = TrayIcon(iconImage(), APP_NAME).apply {
                isImageAutoSize = true
                // Double click, Enter on the icon, and a click on a notification.
                addActionListener { actions.open() }
                addMouseListener(object : MouseAdapter() {
                    override fun mouseClicked(event: MouseEvent) {
                        if (event.button == MouseEvent.BUTTON1) actions.open()
                    }

                    override fun mouseReleased(event: MouseEvent) {
                        if (event.button == MouseEvent.BUTTON3) themedMenu?.show(entries)
                    }
                })
            }
            if (LinuxTrayIcon.isCurrentOs()) {
                linuxIcon = LinuxTrayIcon(created, DesktopWindowIcons.load()).apply { add() }
            } else {
                SystemTray.getSystemTray().add(created)
            }
            icon = created
            themedMenu = TrayMenu.forCurrentOs()
        }.isSuccess
    }

    fun update(texts: TrayTexts, syncEnabled: Boolean) {
        val tray = icon ?: return
        tray.toolTip = trayTooltip(texts.tooltip)
        entries = trayMenuEntries(texts, syncEnabled, actions)
        if (themedMenu == null) updateAwtMenu(tray)
    }

    private fun updateAwtMenu(tray: TrayIcon) {
        if (tray.popupMenu == null) {
            awtItems.clear()
            tray.popupMenu = PopupMenu().apply {
                entries.forEachIndexed { index, entry ->
                    if (entry.startsGroup) addSeparator()
                    val item = MenuItem().apply { addActionListener { entries[index].action() } }
                    awtItems += item
                    add(item)
                }
            }
        }
        entries.zip(awtItems).forEach { (entry, item) ->
            if (item.label != entry.label) item.label = entry.label
            if (item.isEnabled != entry.enabled) item.isEnabled = entry.enabled
        }
    }

    fun notify(title: String, text: String) {
        icon?.displayMessage(title, text, TrayIcon.MessageType.NONE)
    }

    fun remove() {
        linuxIcon?.remove() ?: icon?.let { SystemTray.getSystemTray().remove(it) }
        linuxIcon = null
        icon = null
        themedMenu?.close()
        themedMenu = null
    }

    /** All drawn sizes, so 125 % and 150 % screens get their own instead of a scaled 16 px icon. */
    private fun iconImage(): Image = BaseMultiResolutionImage(*DesktopWindowIcons.load().toTypedArray())

    companion object {
        const val APP_NAME = "Ledgera"

        fun isSupported(): Boolean = runCatching { SystemTray.isSupported() }.getOrDefault(false)
    }
}

/** Windows keeps 127 characters of a tooltip; a cut text ends with an ellipsis. */
internal fun trayTooltip(text: String, limit: Int = 127): String =
    if (text.length <= limit) text else text.take(limit - 1).trimEnd() + "…"
