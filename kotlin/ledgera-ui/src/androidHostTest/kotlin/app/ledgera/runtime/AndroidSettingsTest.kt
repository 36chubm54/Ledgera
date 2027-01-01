package app.ledgera.runtime

import android.content.Context
import app.ledgera.localization.AppLanguage
import app.ledgera.shell.KnownNotices
import java.util.Locale
import java.util.UUID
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
class AndroidSettingsTest {
    private val context = RuntimeEnvironment.getApplication()
    private val locale = Locale.getDefault()
    private val other = LedgerProfileId(UUID.randomUUID().toString().replace("-", ""))

    /** Read anew, as after a restart. */
    private fun settings() = AndroidSettings(context)

    @BeforeTest
    fun connect() {
        FakeAndroidKeyStore.install()
        AndroidSecretStore.connect(context)
    }

    @AfterTest
    fun putBack() {
        FakeAndroidKeyStore.remove()
        Locale.setDefault(locale)
    }

    @Test
    fun theLanguageOfTheSystemIsTakenOnce() {
        Locale.setDefault(Locale.forLanguageTag("ru-RU"))
        assertEquals(AppLanguage.RUSSIAN, settings().language)
        Locale.setDefault(Locale.forLanguageTag("en-US"))
        assertEquals(AppLanguage.RUSSIAN, settings().language)
    }

    @Test
    fun whatBelongsToOneProfileDoesNotShowInAnother() {
        AndroidProfileSettings(settings(), LedgerProfileId.First).sync.setEnabled(true)
        AndroidProfileSettings(settings(), other).apply {
            assertFalse(sync.isEnabled())
            sync.setAutoSync(false)
            sync.saveGroupKey("other group")
            saveDistributionReserveDays(5)
            knownNotices = KnownNotices(paymentsOn = "2027-01-01", replacedEdits = 3, keyChange = true)
        }
        AndroidProfileSettings(settings(), LedgerProfileId.First).apply {
            assertTrue(sync.isEnabled())
            assertTrue(sync.isAutoSync())
            assertNull(sync.loadGroupKey())
            assertFalse(knownNotices.keyChange)
        }
        val again = AndroidProfileSettings(settings(), other)
        assertEquals(5, again.distributionReserveDays())
        assertEquals(KnownNotices(paymentsOn = "2027-01-01", replacedEdits = 3, keyChange = true), again.knownNotices)
    }

    @Test
    fun aForgottenProfileLeavesNothingAndTouchesNoOther() {
        val first = AndroidProfileSettings(settings(), LedgerProfileId.First)
        first.sync.setEnabled(true)
        first.sync.saveGroupKey("first group")
        AndroidProfileSettings(settings(), other).apply {
            sync.setEnabled(true)
            sync.saveGroupKey("other group")
            saveDistributionReserveDays(5)
            forget()
        }
        val left = context.getSharedPreferences("ledgera", Context.MODE_PRIVATE).all.keys.filter { other.value in it }
        assertEquals(emptyList(), left)
        assertNull(AndroidProfileSettings(settings(), other).sync.loadGroupKey())
        assertTrue(first.sync.isEnabled())
        assertEquals("first group", first.sync.loadGroupKey())
        assertFails { first.forget() }
    }

    @Test
    fun theInstallationKeepsItsId() {
        assertEquals(settings().installId(), settings().installId())
    }

    @Test
    fun theDeviceTokenOfTheCloudIsASecretAndTheServerIsNot() {
        val store = AndroidCloudSettingsStore(settings(), relayServer = "")
        store.saveAccount("https://relay.example", "someone@example.com")
        store.saveDeviceToken("token-of-this-device")
        val open = context.getSharedPreferences("ledgera", Context.MODE_PRIVATE).all.values
        assertTrue("https://relay.example" in open)
        assertTrue(open.none { it.toString() == "token-of-this-device" })
        assertEquals("token-of-this-device", AndroidCloudSettingsStore(settings(), relayServer = "").loadDeviceToken())
        store.clearDeviceToken()
        assertNull(store.loadDeviceToken())
    }

    @Test
    fun marksOfTheFirstLedgerKeepTheirOldNames() {
        val marks = AndroidLedgerMarks(settings(), first = "/data/ledger.db")
        marks.rememberLedger("/data/ledger.db", "first")
        marks.rememberLedger("/data/profiles/two/ledger.db", "second")
        marks.setPlainCopies("/data/profiles/two/ledger.db", true)
        assertEquals("first", settings().text("ledger_id"))
        assertEquals("second", settings().text("ledger_id.two"))
        assertFalse(marks.plainCopies("/data/ledger.db"))
        marks.setPlainCopies("/data/profiles/two/ledger.db", false)
        assertFalse("ledger_plain_copies.two" in context.getSharedPreferences("ledgera", Context.MODE_PRIVATE).all)
    }

    @Test
    fun theRegionsHaveNames() {
        val regions = regionOptions(AppLanguage.RUSSIAN)
        assertTrue(regions.any { it.code == "KZ" && it.displayName != "KZ" })
        assertTrue(regions.none { it.code == it.displayName })
    }
}
