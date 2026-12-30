package app.ledgera.lock

import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

private const val LEDGER = "ledgera.db"

/** The copies of an account: which recovery key each ledger is saved under. */
internal class FakeCloud(var signedIn: Boolean = true) : CloudRecovery {
    val keys = mutableMapOf<String, String>()
    var mine = setOf("")
    var offline = false
    /** The next save: "lost", nothing arrives; "unanswered", everything does; then the server is out of reach. */
    var breaks: String? = null
    var told: String? = null

    fun put(vararg copies: Pair<String, String>) = keys.putAll(copies)
    private fun reach() { if (offline) throw SyncException(SyncErrorCode.SERVER_UNREACHABLE) }

    override suspend fun copies(): CloudCopies? {
        if (!signedIn) return null
        reach()
        return CloudCopies(keys.mapValues { "id-of-${it.value.replace(' ', '-')}" }, mine, "")
    }
    override suspend fun openedBy(recoveryKey: String): OpenedCopies {
        reach()
        return OpenedCopies(keys.filterValues { it == recoveryKey }.keys)
    }
    override suspend fun save(recoveryKey: String) {
        reach()
        val broken = breaks
        breaks = null
        if (broken != "lost") mine.forEach { keys[it] = recoveryKey }
        if (broken != null) {
            offline = true
            reach()
        }
    }
    override fun tell(notice: String) { told = notice }
}

class RecoveryKeyAgreementTest {
    private val engine = FakeLock(LedgerLock(LedgerFileKind.Encrypted, listOf(NAMES)))
    private val store = FakeStore().apply {
        ledgers["ledger-1"] = "ledger-key"
        rememberLedger(LEDGER, "ledger-1")
    }
    private val cloud = FakeCloud().apply { put("" to "recovery") }

    /** As after a start of the program. */
    private fun protection() = LedgerProtection(LEDGER, engine, store, store, forgetUpdateCopies = {}, nowSeconds = { 0 })
    private fun agreement() = protection().agreement

    /** After a start, once the account has answered. */
    private fun match(): RecoveryKeyMatch = runBlocking {
        val agreement = agreement()
        agreement.seen(cloud.copies())
        agreement.match.value
    }

    private fun align(typed: String) = runBlocking { agreement().align(cloud, typed) }
    private fun renew(key: String = "new key") = runBlocking { agreement().renew(cloud, key) }

    @Test
    fun anInstallationThatNeverComparedTheKeysSaysNothing() {
        assertEquals(RecoveryKeyMatch.UNKNOWN, match())
        cloud.put("" to "another")
        assertEquals(RecoveryKeyMatch.UNKNOWN, match())
        // After the first check it follows the cloud by itself.
        cloud.put("" to "recovery")
        runBlocking { assertEquals(RecoveryKeyCheck(ledger = true, cloud = true), agreement().check(cloud, "recovery")) }
        assertEquals(RecoveryKeyMatch.SAME, match())
        cloud.put("" to "another")
        assertEquals(RecoveryKeyMatch.CLOUD_CHANGED, match())
        assertEquals(RecoveryKeyMatch.UNKNOWN, agreement().match.value, "nobody has asked the cloud yet")
    }

    @Test
    fun aNewKeyReachesBoth() {
        assertFalse(protection().apply(renew()).failed)
        assertEquals("new key", cloud.keys[""])
        assertEquals("new key", engine.recoveryKey)
        assertEquals(RecoveryKeyMatch.SAME, match())
    }

    @Test
    fun aLedgerThatDidNotGetTheNewKeyIsKnownToBeBehind() {
        val change = renew()
        engine.conversionFails = true
        val outcome = protection().apply(change)
        assertTrue(outcome.failed)
        assertEquals(RecoveryKeyMatch.CLOUD_NEWER.warning, outcome.message)
        // Also without the cloud, and after a restart.
        assertEquals(RecoveryKeyMatch.CLOUD_NEWER, agreement().match.value)
        engine.conversionFails = false
        val again = align("new key")
        assertFalse(protection().apply(assertIs<ProtectionChange.Renew>(again)).failed)
        assertEquals(RecoveryKeyMatch.SAME, match())
        assertEquals("new key", engine.recoveryKey)
    }

    @Test
    fun theOldKeyCanBeKeptInstead() {
        renew()
        assertNull(align("recovery"))
        assertEquals("recovery", cloud.keys[""])
        assertEquals(RecoveryKeyMatch.SAME, match())
    }

    @Test
    fun aCrashAfterTheLedgerTookTheKeyLeavesNothingToTell() {
        renew()
        // The keys are in the ledger, and the program ended before the mark was cleared.
        engine.lock = LedgerLock(LedgerFileKind.Encrypted, listOf(LedgerKeyNames("ledger-2", "person-2")))
        store.rememberLedger(LEDGER, "ledger-2")
        assertEquals(RecoveryKeyMatch.UNKNOWN, agreement().match.value)
        assertEquals(RecoveryKeyMatch.SAME, match())
        cloud.put("" to "another")
        assertEquals(RecoveryKeyMatch.CLOUD_CHANGED, match())
    }

    @Test
    fun aLostAnswerIsSaidHonestlyAndFoundOutLater() {
        for ((breaks, found) in listOf("unanswered" to RecoveryKeyMatch.CLOUD_NEWER, "lost" to RecoveryKeyMatch.NEW_KEY_UNUSED)) {
            cloud.put("" to "recovery")
            align("recovery")
            cloud.breaks = breaks
            val refusal = assertFailsWith<LedgerRecoveryException> { renew() }
            assertTrue("Keep both keys" in refusal.message.orEmpty())
            assertEquals(RecoveryKeyMatch.IN_DOUBT, agreement().match.value)
            assertTrue(agreement().inDoubt)
            cloud.offline = false
            assertEquals(found, match())
            assertFalse(agreement().inDoubt)
        }
        agreement().dismiss()
        assertEquals(RecoveryKeyMatch.SAME, match())
        assertEquals("recovery", engine.recoveryKey)
        cloud.signedIn = false
        assertTrue("Sign in" in assertFailsWith<LedgerRecoveryException> { align("recovery") }.message.orEmpty())
    }

    @Test
    fun aRefusalChangesNothing() {
        align("recovery")
        val refusing = object : CloudRecovery by cloud {
            override suspend fun save(recoveryKey: String) = throw SyncException(SyncErrorCode.OTHER)
        }
        runBlocking { assertFailsWith<SyncException> { agreement().renew(refusing, "new key") } }
        assertEquals(RecoveryKeyMatch.SAME, match())
        // Nothing at all is sent while the server is out of reach.
        cloud.offline = true
        assertFailsWith<SyncException> { renew() }
        assertFalse(agreement().inDoubt)
    }

    @Test
    fun aRequestOnItsWayIsNotJudged() = runBlocking {
        val agreement = agreement()
        val slow = object : CloudRecovery by cloud {
            override suspend fun save(recoveryKey: String) {
                agreement.seen(cloud.copies())
                assertEquals(RecoveryKeyMatch.IN_DOUBT, agreement.match.value)
                assertFalse(agreement.inDoubt)
                cloud.save(recoveryKey)
            }
        }
        agreement.renew(slow, "new key")
        assertEquals(RecoveryKeyMatch.CLOUD_NEWER, agreement.match.value)
    }

    @Test
    fun aKeyMadeWhileSignedOutIsAskedForLater() {
        cloud.signedIn = false
        assertFalse(protection().apply(renew()).failed)
        cloud.signedIn = true
        assertEquals(RecoveryKeyMatch.LEDGER_NEWER, match())
        cloud.breaks = "unanswered"
        assertFailsWith<LedgerRecoveryException> { align("new key") }
        cloud.offline = false
        assertEquals(RecoveryKeyMatch.SAME, match())
        assertEquals("new key", cloud.keys[""])
    }

    @Test
    fun aCopyLeftUnderAnEarlierKeyFollowsToo() {
        cloud.mine = setOf("", "n1")
        cloud.put("" to "cloud key", "n1" to "recovery")
        runBlocking { assertEquals(RecoveryKeyCheck(ledger = true, cloud = false), agreement().check(cloud, "recovery")) }
        assertEquals(RecoveryKeyMatch.CLOUD_CHANGED, match())
        assertFalse(protection().apply(assertIs<ProtectionChange.Renew>(align("cloud key"))).failed)
        assertEquals(mapOf("" to "cloud key", "n1" to "cloud key"), cloud.keys.toMap())
        assertEquals(RecoveryKeyMatch.SAME, match())
    }

    @Test
    fun aKeyThatOpensOnlyWhatIsNotHereIsNotTaken() {
        cloud.put("n9" to "old key")
        val refusal = assertFailsWith<LedgerRecoveryException> { align("old key") }
        assertTrue("opens neither" in refusal.message.orEmpty())
        assertEquals("recovery", cloud.keys[""])
    }

    @Test
    fun theFirstEncryptedLedgerTakesTheKeyOfTheCloud() {
        engine.lock = LedgerLock(LedgerFileKind.Plain)
        cloud.put("" to "cloud key")
        runBlocking { assertFailsWith<SyncException> { agreement().takeCloudKey(cloud, "other") } }
        val change = runBlocking { agreement().takeCloudKey(cloud, "cloud key") }
        assertFalse(protection().apply(change).failed)
        assertEquals(RecoveryKeyMatch.SAME, match())
        assertFalse(protection().apply(ProtectionChange.Decrypt).failed)
        assertNull(store.cloudMark)
    }
}
