package app.ledgera.runtime

import app.ledgera.settings.SyncSettingsStore
import java.net.InetAddress
import java.util.UUID
import java.util.prefs.Preferences

/**
 * Desktop sync settings: the group key in the OS secure storage (Windows Credential
 * Manager, libsecret, Keychain), the on/off choice in user preferences.
 */
object DesktopSyncSettingsStore : SyncSettingsStore {
    private const val ENABLED_KEY = "sync_enabled"
    private const val AUTO_KEY = "sync_auto"
    private const val KEY_DISCARDED_KEY = "sync_key_discarded"
    private const val INSTALL_KEY = "sync_install_id"
    private val preferences: Preferences by lazy {
        app.ledgera.runtime.DesktopProfile.preferences(DesktopSyncSettingsStore::class.java)
    }

    override fun loadGroupKey(): String? = DesktopCredentialStore.readSyncGroupKey()

    override fun saveGroupKey(key: String) = DesktopCredentialStore.saveSyncGroupKey(key)

    override fun clearGroupKey() = DesktopCredentialStore.deleteSyncGroupKey()

    override fun isGroupKeyDiscarded(): Boolean =
        runCatching { preferences.getBoolean(KEY_DISCARDED_KEY, false) }.getOrDefault(false)

    override fun setGroupKeyDiscarded(discarded: Boolean) {
        runCatching {
            preferences.putBoolean(KEY_DISCARDED_KEY, discarded)
            preferences.flush()
        }
    }

    override fun isEnabled(): Boolean = runCatching { preferences.getBoolean(ENABLED_KEY, false) }.getOrDefault(false)

    override fun isAutoSync(): Boolean = runCatching { preferences.getBoolean(AUTO_KEY, true) }.getOrDefault(true)

    override fun setAutoSync(enabled: Boolean) {
        runCatching {
            preferences.putBoolean(AUTO_KEY, enabled)
            preferences.flush()
        }
    }

    override fun installId(): String? = runCatching {
        preferences.get(INSTALL_KEY, null)?.takeIf { it.isNotBlank() }
            ?: UUID.randomUUID().toString().also { created ->
                preferences.put(INSTALL_KEY, created)
                preferences.flush()
            }
    }.getOrNull()

    override fun setEnabled(enabled: Boolean) {
        runCatching {
            preferences.putBoolean(ENABLED_KEY, enabled)
            preferences.flush()
        }
    }

    /**
     * The name other devices see: the computer's host name. The DNS lookup is the last resort
     * and runs only when the environment names no host: the app asks for this on the UI thread
     * at startup, and `getLocalHost` can take seconds on a slow or missing DNS.
     */
    fun deviceName(): String =
        sequenceOf(
            { System.getenv("COMPUTERNAME") },
            { System.getenv("HOSTNAME") },
            { runCatching { InetAddress.getLocalHost().hostName }.getOrNull() },
        ).map { it() }.firstOrNull { !it.isNullOrBlank() && it != "localhost" }?.trim()
            ?: "Ledgera"
}
