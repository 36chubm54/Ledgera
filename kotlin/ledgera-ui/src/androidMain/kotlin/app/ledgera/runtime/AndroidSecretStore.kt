package app.ledgera.runtime

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.ledgera.lock.LedgerKeyStore
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Secrets of the app, encrypted with a key that the Android Keystore keeps and never gives out.
 * [read] throws when a secret is there but cannot be opened, [save] when it is not kept.
 */
internal object AndroidSecretStore {
    private const val KEYSTORE = "AndroidKeyStore"
    private const val MASTER_KEY = "ledgera.secrets"
    private const val CIPHER = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12
    private const val TAG_BITS = 128

    private lateinit var preferences: SharedPreferences

    /** Before anything else here is called. */
    fun connect(context: Context) {
        preferences = context.getSharedPreferences("ledgera_secrets", Context.MODE_PRIVATE)
    }

    @Synchronized
    fun read(name: String): String? {
        val sealed = Base64.decode(preferences.getString(name, null) ?: return null, Base64.NO_WRAP)
        val key = masterKey() ?: error("Secure storage unavailable")
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
        // Bound to its name: a value put under another name does not open.
        cipher.updateAAD(name.toByteArray())
        return cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES).decodeToString().takeIf { it.isNotBlank() }
    }

    @Synchronized
    fun save(name: String, secret: String) {
        require(secret.isNotBlank()) { "Credential cannot be blank" }
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, masterKey() ?: newMasterKey())
        cipher.updateAAD(name.toByteArray())
        val sealed = cipher.iv + cipher.doFinal(secret.trim().toByteArray())
        val written = preferences.edit().putString(name, Base64.encodeToString(sealed, Base64.NO_WRAP)).commit()
        check(written) { "Secure storage unavailable" }
    }

    @Synchronized
    fun delete(name: String) {
        if (preferences.contains(name)) check(preferences.edit().remove(name).commit()) { "Secure storage unavailable" }
    }

    @Synchronized
    fun isAvailable(): Boolean = runCatching { masterKey() ?: newMasterKey() }.isSuccess

    private fun masterKey(): SecretKey? =
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(MASTER_KEY, null) as SecretKey?

    private fun newMasterKey(): SecretKey {
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val spec = KeyGenParameterSpec.Builder(MASTER_KEY, purposes)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply { init(spec) }.generateKey()
    }
}

/** The keys of encrypted ledgers. */
internal object AndroidLedgerKeyStore : LedgerKeyStore {
    override fun ledgerKey(id: String): String? = AndroidSecretStore.read("ledger.$id")
    override fun saveLedgerKey(id: String, key: String) = AndroidSecretStore.save("ledger.$id", key)
    override fun personKey(id: String): String? = AndroidSecretStore.read("person.$id")
    override fun savePersonKey(id: String, key: String) = AndroidSecretStore.save("person.$id", key)
    override fun deleteLedgerKey(id: String) = AndroidSecretStore.delete("ledger.$id")
    override fun deletePersonKey(id: String) = AndroidSecretStore.delete("person.$id")
    override fun isAvailable(): Boolean = AndroidSecretStore.isAvailable()
}
