package app.ledgera.runtime

import app.ledgera.settings.CloudSettingsStore
import java.util.prefs.Preferences

/**
 * Desktop cloud settings: the device token in the OS secure storage, the server address and
 * the signed-in email in user preferences. The default server comes from the build
 * (`-Dledgera.relay.server`, set by the Gradle property `ledgera.relayServer`).
 */
object DesktopCloudSettingsStore : CloudSettingsStore {
    private const val SERVER_KEY = "cloud_server"
    private const val EMAIL_KEY = "cloud_email"
    private val preferences: Preferences by lazy {
        app.ledgera.runtime.DesktopProfile.preferences(DesktopCloudSettingsStore::class.java)
    }

    override fun defaultServer(): String =
        System.getProperty("ledgera.relay.server")?.trim().orEmpty()

    override fun server(): String? = read(SERVER_KEY)

    override fun email(): String? = read(EMAIL_KEY)

    override fun saveAccount(server: String, email: String) {
        runCatching {
            preferences.put(SERVER_KEY, server)
            preferences.put(EMAIL_KEY, email)
            preferences.flush()
        }
    }

    override fun loadDeviceToken(): String? = DesktopCredentialStore.readCloudDeviceToken()

    override fun saveDeviceToken(token: String) = DesktopCredentialStore.saveCloudDeviceToken(token)

    override fun clearDeviceToken() = DesktopCredentialStore.deleteCloudDeviceToken()

    private fun read(key: String): String? =
        runCatching { preferences.get(key, null) }.getOrNull()?.takeIf { it.isNotBlank() }
}
