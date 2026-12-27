package app.ledgera.runtime

import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.lock.LedgerFileKind
import app.ledgera.profiles.LedgerOpening
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.ProfileCopyException
import app.ledgera.profiles.ProfileStart
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import java.nio.file.Files
import java.nio.file.Path
import java.util.UUID
import kotlin.io.path.deleteIfExists
import kotlin.io.path.exists
import kotlin.io.path.writeBytes
import kotlin.random.Random
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

class DesktopLedgerOpenerTest {
    private val folder: Path = Files.createTempDirectory("ledgera-opener")
    // Random ids: the settings are the real ones of whoever runs the tests.
    private val one = profile("one")
    private val two = profile("two")
    /** Stands for the first profile, whose real settings belong to this installation. */
    private val first = profile("first")
    private val stores = listOf(one, two, first).associate { it.id to InMemorySyncSettingsStore(key = "group of ${it.name}") }
    private val account = InMemoryCloudSettingsStore(email = "somebody@example.com", token = "token")
    private var list = listOf(one, two)
    private val opener = DesktopLedgerOpener(
        { list },
        importFiles = { error("no import") },
        restorer = { null },
        settingsOf = { id ->
            val asked = if (id == LedgerProfileId.First) LedgerProfileId(first.id) else id
            ProfileSettings(asked, stores.getValue(asked.value))
        },
        account = account,
    )

    private fun profile(name: String) =
        LedgerProfile(UUID.randomUUID().toString().replace("-", ""), name, "", folder.resolve(name).resolve("ledgera.db").toString())

    private fun settings(profile: LedgerProfile) = opener.settings(profile)

    init {
        settings(two).memory.inCloud = true
        settings(one).apply {
            sync.setEnabled(true)
            memory.inCloud = true
            memory.remember("number", "KZT")
        }
        lockOne()
    }

    /** A file nobody has the key of. */
    private fun lockOne() {
        Files.createDirectories(Path.of(one.ledger).parent)
        Path.of(one.ledger).writeBytes(Random(1).nextBytes(8192))
    }

    @AfterTest
    fun cleanUp() {
        listOf(one, two, first).forEach { runCatching { settings(it).forget() } }
        folder.toFile().deleteRecursively()
    }

    private fun assertOnItsOwn() = settings(one).run {
        assertFalse(sync.isEnabled())
        assertNull(sync.loadGroupKey())
        assertEquals(false, memory.inCloud)
        assertNull(memory.ledger)
        assertFalse(memory.leavingSync)
    }

    @Test
    fun aNewLedgerForgetsTheGroupOfTheLockedOne() {
        startOver()
        assertOnItsOwn()
        assertEquals(true, settings(two).memory.inCloud)
        assertEquals("group of two", settings(two).sync.loadGroupKey())
        assertEquals("token", account.loadDeviceToken(), "the other profile still uses it")
    }

    private fun startOver() = opener.leavingSync(one) { RustLedgerLock.replaceLocked(one.ledger, backup = null, secret = null) }

    @Test
    fun theLastProfileInTheCloudSignsOut() {
        settings(two).memory.inCloud = false
        startOver()
        assertNull(account.loadDeviceToken())
    }

    @Test
    fun beforeProfilesBeingSignedInMeantTheFirstOne() {
        settings(two).memory.inCloud = false
        list = listOf(first, one, two)
        assertNull(settings(first).memory.inCloud)
        startOver()
        assertEquals(true, settings(first).memory.inCloud)
        assertEquals("token", account.loadDeviceToken(), "the first profile still uses it")

        // Asked once: leaving the cloud later is not undone by the sign-in.
        settings(first).memory.inCloud = false
        lockOne()
        startOver()
        assertEquals(false, settings(first).memory.inCloud)
    }

    @Test
    fun aJoinedProfileStartsInItsGroup() {
        settings(two).run { sync.setEnabled(false); memory.inCloud = false }
        opener.prepare(two, ProfileStart(groupKey = "joined", ledger = "number", cloud = false))
        settings(two).run {
            assertTrue(sync.isEnabled())
            assertEquals("joined", sync.loadGroupKey())
            assertEquals("number", memory.ledger)
            assertNull(memory.baseCurrency)
            assertEquals(emptyList(), memory.revokesDue())
            assertEquals(false, memory.inCloud)
        }
    }

    @Test
    fun aNewProfileSyncsOnlyWhenAsked() {
        settings(two).run { sync.setEnabled(false); memory.inCloud = false }
        opener.prepare(two, ProfileStart())
        assertFalse(settings(two).sync.isEnabled())
        assertEquals(false, settings(two).memory.inCloud)
        opener.prepare(two, ProfileStart(cloud = true))
        assertTrue(settings(two).sync.isEnabled())
        assertEquals(true, settings(two).memory.inCloud)
    }

    @Test
    fun aCopyBeforeDeletingLiesOutsideTheProfileAndOpens(): Unit = runBlocking {
        Files.createDirectories(Path.of(two.ledger).parent)
        RustEngineAdapter(two.ledger).close()
        val inside = Path.of(two.ledger).resolveSibling("copy.json")
        assertFailsWith<ProfileCopyException> { opener.saveCopy(two, inside.toString(), password = null) }
        assertFalse(inside.exists())

        val plain = folder.resolve("copy.json")
        opener.saveCopy(two, plain.toString(), password = null)
        val protectedCopy = folder.resolve("copy.ledgera")
        opener.saveCopy(two, protectedCopy.toString(), password = "a long password")
        assertTrue(plain.exists() && protectedCopy.exists())
    }

    @Test
    fun aProfileThatDoesNotOpenGetsNoCopy(): Unit = runBlocking {
        val copy = folder.resolve("copy.json")
        assertFailsWith<ProfileCopyException> { opener.saveCopy(one, copy.toString(), password = null) }
        assertFalse(copy.exists())
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(one.ledger).kind)
    }

    @Test
    fun aLedgerThatWasNotReplacedKeepsItsSync() {
        assertFailsWith<IllegalStateException> { opener.leavingSync(one) { error("rename failed") } }
        settings(one).run {
            assertTrue(sync.isEnabled())
            assertEquals("group of one", sync.loadGroupKey())
            assertEquals("number", memory.ledger)
            assertFalse(memory.leavingSync)
        }
    }

    @Test
    fun aCrashAfterTheReplacementIsMadeGoodAtTheNextOpening(): Unit = runBlocking {
        settings(one).memory.leavingSync = true
        assertIs<LedgerOpening.Locked>(opener.open(one, unlocked = false))
        assertTrue(settings(one).sync.isEnabled(), "it had not been replaced yet")

        settings(one).memory.leavingSync = true
        Path.of(one.ledger).deleteIfExists()
        assertIs<LedgerOpening.Ready>(opener.open(one, unlocked = false)).engine.close()
        assertOnItsOwn()
    }

    @Test
    fun readableCopiesLeftByACrashAreRemovedInEveryProfile(): Unit = runBlocking {
        Files.createDirectories(Path.of(two.ledger).parent)
        RustEngineAdapter(two.ledger).close()
        val left = listOf(one, two).flatMap { listOf(Path.of(it.ledger + ".converting"), Path.of(it.ledger + ".restored")) }
        left.forEach { it.writeBytes(ByteArray(10)) }
        opener.open(one, unlocked = false)
        assertEquals(emptyList(), left.filter { it.exists() })
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(one.ledger).kind)
        assertEquals(LedgerFileKind.Plain, RustLedgerLock.lock(two.ledger).kind)
    }
}
