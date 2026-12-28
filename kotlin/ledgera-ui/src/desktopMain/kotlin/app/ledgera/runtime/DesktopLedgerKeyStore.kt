package app.ledgera.runtime

import app.ledgera.lock.LedgerKeyStore

/** Ledger and person keys in the OS secure storage. */
object DesktopLedgerKeyStore : LedgerKeyStore {
    override fun ledgerKey(id: String): String? = DesktopCredentialStore.readLedgerKey(id)

    override fun saveLedgerKey(id: String, key: String) = DesktopCredentialStore.saveLedgerKey(id, key)

    override fun personKey(id: String): String? = DesktopCredentialStore.readPersonKey(id)

    override fun savePersonKey(id: String, key: String) = DesktopCredentialStore.savePersonKey(id, key)

    override fun deleteLedgerKey(id: String) = DesktopCredentialStore.deleteLedgerKey(id)

    override fun deletePersonKey(id: String) = DesktopCredentialStore.deletePersonKey(id)

    override fun isAvailable(): Boolean = DesktopCredentialStore.isAvailable()
}
