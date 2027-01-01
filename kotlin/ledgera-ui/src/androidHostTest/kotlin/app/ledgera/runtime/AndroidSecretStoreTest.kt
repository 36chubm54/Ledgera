package app.ledgera.runtime

import android.content.Context
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class AndroidSecretStoreTest {
    private val stored = RuntimeEnvironment.getApplication().getSharedPreferences("ledgera_secrets", Context.MODE_PRIVATE)

    @BeforeTest
    fun connect() {
        FakeAndroidKeyStore.install()
        AndroidSecretStore.connect(RuntimeEnvironment.getApplication())
    }

    @AfterTest
    fun disconnect() = FakeAndroidKeyStore.remove()

    @Test
    fun aSecretIsReadBackAndIsNotWrittenOpenly() {
        assertNull(AndroidSecretStore.read("sync.group"))
        AndroidSecretStore.save("sync.group", " the group key ")
        assertEquals("the group key", AndroidSecretStore.read("sync.group"))
        val written = stored.getString("sync.group", null).orEmpty()
        assertFalse("group" in android.util.Base64.decode(written, android.util.Base64.NO_WRAP).decodeToString())
    }

    @Test
    fun theSameSecretIsSealedAnewEachTime() {
        AndroidSecretStore.save("one", "secret")
        val first = stored.getString("one", null)
        AndroidSecretStore.save("one", "secret")
        assertTrue(first != stored.getString("one", null))
    }

    @Test
    fun aSecretPutUnderAnotherNameDoesNotOpen() {
        AndroidSecretStore.save("ledger.1", "secret")
        stored.edit().putString("ledger.2", stored.getString("ledger.1", null)).commit()
        assertFails { AndroidSecretStore.read("ledger.2") }
    }

    /** "Not there" would let the app make a new key over one it only failed to open. */
    @Test
    fun aSecretWhoseKeyIsGoneIsAFailureAndNotAnAbsence() {
        AndroidSecretStore.save("ledger.1", "secret")
        FakeAndroidKeyStore.keys.clear()
        assertFails { AndroidSecretStore.read("ledger.1") }
        assertNull(AndroidSecretStore.read("ledger.2"))
    }

    @Test
    fun withoutAKeystoreNothingIsKept() {
        FakeAndroidKeyStore.remove()
        assertFalse(AndroidSecretStore.isAvailable())
        assertFails { AndroidSecretStore.save("one", "secret") }
        assertFalse(stored.contains("one"))
    }

    @Test
    fun aBlankSecretIsRefusedAndADeletedOneIsGone() {
        assertFails { AndroidSecretStore.save("one", "  ") }
        AndroidSecretStore.save("one", "secret")
        AndroidSecretStore.delete("one")
        AndroidSecretStore.delete("one")
        assertNull(AndroidSecretStore.read("one"))
        assertTrue(AndroidSecretStore.isAvailable())
    }

    @Test
    fun keysOfLedgersDoNotMeetThoseOfPersons() {
        AndroidLedgerKeyStore.saveLedgerKey("7", "ledger key")
        AndroidLedgerKeyStore.savePersonKey("7", "person key")
        AndroidLedgerKeyStore.deleteLedgerKey("7")
        assertNull(AndroidLedgerKeyStore.ledgerKey("7"))
        assertEquals("person key", AndroidLedgerKeyStore.personKey("7"))
    }
}
