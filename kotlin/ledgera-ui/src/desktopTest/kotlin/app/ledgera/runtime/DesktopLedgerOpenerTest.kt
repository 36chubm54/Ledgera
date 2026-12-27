package app.ledgera.runtime

import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.lock.LedgerFileKind
import app.ledgera.profiles.LedgerOpening
import app.ledgera.profiles.LedgerProfile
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
    private val stores = listOf(one, two).associate { it.id to InMemorySyncSettingsStore(key = "group of ${it.name}") }
    private val opener = DesktopLedgerOpener(
        { listOf(one, two) },
        importFiles = { error("no import") },
        restorer = { null },
        settingsOf = { ProfileSettings(it, stores.getValue(it.value)) },
    )

    private fun profile(name: String) =
        LedgerProfile(UUID.randomUUID().toString().replace("-", ""), name, "", folder.resolve(name).resolve("ledgera.db").toString())

    private fun settings(profile: LedgerProfile) = opener.settings(profile)

    init {
        // Keeps the sign-in of this computer: another profile uses it.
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
        listOf(one, two).forEach { runCatching { settings(it).forget() } }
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
        opener.leavingSync(one) { RustLedgerLock.replaceLocked(one.ledger, backup = null, secret = null) }
        assertOnItsOwn()
        assertEquals(true, settings(two).memory.inCloud)
        assertEquals("group of two", settings(two).sync.loadGroupKey())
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
