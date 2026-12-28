package app.ledgera.runtime

import app.ledgera.lock.LedgerKeyStore
import java.io.File
import java.security.MessageDigest
import java.util.prefs.Preferences

/** Ledger and person keys in the OS secure storage; which ledger is at which path in user preferences. */
object DesktopLedgerKeyStore : LedgerKeyStore {
    private val preferences: Preferences by lazy { DesktopProfile.preferences(DesktopLedgerKeyStore::class.java) }

    override fun ledgerKey(id: String): String? = DesktopCredentialStore.readLedgerKey(id)

    override fun saveLedgerKey(id: String, key: String) = DesktopCredentialStore.saveLedgerKey(id, key)

    override fun personKey(id: String): String? = DesktopCredentialStore.readPersonKey(id)

    override fun savePersonKey(id: String, key: String) = DesktopCredentialStore.savePersonKey(id, key)

    override fun rememberedLedger(ledger: String): String? =
        runCatching { preferences.get(preferenceName(ledger), null) }.getOrNull()?.takeIf { it.isNotBlank() }

    override fun rememberLedger(ledger: String, id: String?) {
        if (rememberedLedger(ledger) != id) put(preferenceName(ledger), id)
    }

    override fun deleteLedgerKey(id: String) = DesktopCredentialStore.deleteLedgerKey(id)

    override fun deletePersonKey(id: String) = DesktopCredentialStore.deletePersonKey(id)

    override fun isAvailable(): Boolean = DesktopCredentialStore.isAvailable()

    override fun reminder(ledger: String): Long? =
        runCatching { preferences.get(preferenceName(ledger, "reminder_at_"), null) }.getOrNull()?.toLongOrNull()

    override fun setReminder(ledger: String, at: Long?) = put(preferenceName(ledger, "reminder_at_"), at?.toString())

    override fun cloudAhead(ledger: String): String? =
        runCatching { preferences.get(preferenceName(ledger, "cloud_ahead_"), null) }.getOrNull()

    override fun setCloudAhead(ledger: String, id: String?) = put(preferenceName(ledger, "cloud_ahead_"), id)

    override fun cloudBehind(): Boolean =
        runCatching { preferences.get("cloud_key_behind", null) }.getOrNull() != null

    override fun setCloudBehind(behind: Boolean) = put("cloud_key_behind", "1".takeIf { behind })

    override fun plainCopies(ledger: String): Boolean =
        runCatching { preferences.get(preferenceName(ledger, "plain_copies_"), null) }.getOrNull() != null

    override fun setPlainCopies(ledger: String, left: Boolean) =
        put(preferenceName(ledger, "plain_copies_"), "1".takeIf { left })

    private fun put(name: String, value: String?) {
        runCatching {
            if (value == null) preferences.remove(name) else preferences.put(name, value)
            preferences.flush()
        }
    }

    /** A digest: preference names are short, and a path says more than it needs to. */
    internal fun preferenceName(ledger: String, prefix: String = "ledger_at_"): String =
        prefix + MessageDigest.getInstance("SHA-256")
            .digest(File(ledger).absoluteFile.normalize().path.toByteArray())
            .take(16)
            .joinToString("") { "%02x".format(it) }
}
