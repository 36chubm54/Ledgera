package app.ledgera.runtime

import app.ledgera.shell.TraySettingsStore
import java.util.prefs.Preferences

/** Keeps the close button's meaning per OS user. */
class DesktopTraySettingsStore(
    private val preferences: Preferences = Preferences.userNodeForPackage(DesktopTraySettingsStore::class.java),
) : TraySettingsStore {
    override fun hideOnClose(): Boolean = read(HIDE_ON_CLOSE_KEY)

    override fun setHideOnClose(enabled: Boolean) = write(HIDE_ON_CLOSE_KEY, enabled)

    override fun closeAsked(): Boolean = read(CLOSE_ASKED_KEY)

    override fun setCloseAsked() = write(CLOSE_ASKED_KEY, true)

    private fun read(key: String): Boolean = runCatching { preferences.getBoolean(key, false) }.getOrDefault(false)

    private fun write(key: String, value: Boolean) {
        runCatching {
            preferences.putBoolean(key, value)
            preferences.flush()
        }
    }

    private companion object {
        const val HIDE_ON_CLOSE_KEY = "tray_hide_on_close"
        const val CLOSE_ASKED_KEY = "tray_close_asked"
    }
}
