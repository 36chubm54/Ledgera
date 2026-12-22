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

/** The icon in the system tray. Every call belongs on the AWT event thread. */
class DesktopTray(private val actions: TrayActions) {
    private val open = item(actions::open)
    private val addExpense = item(actions::addExpense)
    private val addIncome = item(actions::addIncome)
    private val sync = item(actions::sync)
    private val exit = item(actions::exit)
    private var icon: TrayIcon? = null

    /** Puts the icon into the tray; false when the desktop refuses it. */
    fun install(): Boolean {
        if (icon != null) return true
        return runCatching {
            val menu = PopupMenu().apply {
                add(open)
                addSeparator()
                add(addExpense)
                add(addIncome)
                addSeparator()
                add(sync)
                addSeparator()
                add(exit)
            }
            val created = TrayIcon(iconImage(), APP_NAME, menu).apply {
                isImageAutoSize = true
                // Double click, Enter on the icon, and a click on a notification.
                addActionListener { actions.open() }
                addMouseListener(object : MouseAdapter() {
                    override fun mouseClicked(event: MouseEvent) {
                        if (event.button == MouseEvent.BUTTON1) actions.open()
                    }
                })
            }
            SystemTray.getSystemTray().add(created)
            icon = created
        }.isSuccess
    }

    fun update(texts: TrayTexts, syncEnabled: Boolean) {
        icon?.toolTip = trayTooltip(texts.tooltip)
        open.setText(texts.open)
        addExpense.setText(texts.addExpense)
        addIncome.setText(texts.addIncome)
        sync.setText(texts.sync)
        exit.setText(texts.exit)
        if (sync.isEnabled != syncEnabled) sync.isEnabled = syncEnabled
    }

    fun notify(title: String, text: String) {
        icon?.displayMessage(title, text, TrayIcon.MessageType.NONE)
    }

    fun remove() {
        icon?.let { SystemTray.getSystemTray().remove(it) }
        icon = null
    }

    private fun item(action: () -> Unit) = MenuItem().apply { addActionListener { action() } }

    /** Setting the same label again would make Windows redraw an open menu. */
    private fun MenuItem.setText(text: String) {
        if (label != text) label = text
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
