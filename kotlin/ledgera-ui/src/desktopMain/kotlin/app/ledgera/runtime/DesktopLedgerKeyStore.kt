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

    override fun rememberLedger(ledger: String, id: String) {
        if (rememberedLedger(ledger) == id) return
        runCatching {
            preferences.put(preferenceName(ledger), id)
            preferences.flush()
        }
    }

    /** A digest: preference names are short, and a path says more than it needs to. */
    internal fun preferenceName(ledger: String): String =
        "ledger_at_" + MessageDigest.getInstance("SHA-256")
            .digest(File(ledger).absoluteFile.normalize().path.toByteArray())
            .take(16)
            .joinToString("") { "%02x".format(it) }
}
