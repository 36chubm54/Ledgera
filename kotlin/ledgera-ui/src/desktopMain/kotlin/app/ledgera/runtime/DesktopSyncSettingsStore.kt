package app.ledgera.runtime

import app.ledgera.settings.SyncSettingsStore
import java.net.InetAddress
import java.util.UUID
import java.util.prefs.Preferences

/**
 * Sync settings of one [profile]: the group key in the OS secure storage (Windows Credential
 * Manager, libsecret, Keychain), the on/off choices in user preferences. The id of the
 * installation is the only one that all profiles share.
 */
class DesktopSyncSettingsStore internal constructor(
    private val profile: LedgerProfileId,
) : SyncSettingsStore {
    private val shared: Preferences by lazy { DesktopProfile.preferences(DesktopSyncSettingsStore::class.java) }
    private val preferences: Preferences by lazy { profile.preferences(shared) }

    override fun loadGroupKey(): String? = DesktopCredentialStore.readSyncGroupKey(profile)

    override fun saveGroupKey(key: String) = DesktopCredentialStore.saveSyncGroupKey(profile, key)

    override fun clearGroupKey() = DesktopCredentialStore.deleteSyncGroupKey(profile)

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
        shared.get(INSTALL_KEY, null)?.takeIf { it.isNotBlank() }
            ?: UUID.randomUUID().toString().also { created ->
                shared.put(INSTALL_KEY, created)
                shared.flush()
            }
    }.getOrNull()

    override fun setEnabled(enabled: Boolean) {
        runCatching {
            preferences.putBoolean(ENABLED_KEY, enabled)
            preferences.flush()
        }
    }

    companion object {
        private const val ENABLED_KEY = "sync_enabled"
        private const val AUTO_KEY = "sync_auto"
        private const val KEY_DISCARDED_KEY = "sync_key_discarded"
        private const val INSTALL_KEY = "sync_install_id"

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
}
