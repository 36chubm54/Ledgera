package app.ledgera.bridge

import app.ledgera.lock.FakeStore
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerGate
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.LedgerRecoveryException
import app.ledgera.lock.ProtectionChange
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.Money
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SyncException
import app.ledgera.model.SyncStartRequest
import app.ledgera.profiles.CarriedRate
import app.ledgera.profiles.CarriedWallet
import app.ledgera.profiles.JoinSource
import app.ledgera.profiles.LedgerElsewhereException
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.NewProfile
import app.ledgera.profiles.ProfileContent
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import app.ledgera.settings.InitialSetupInput
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking

/** Several profiles on real files, with the password store of the tests. */
class RustProfilesTest {
    private val folder: Path = Files.createTempDirectory("ledgera-profiles")
    private val profiles = RustProfiles(folder, installId = { "installation" })
    private val store = FakeStore()
    private val first = folder.resolve("ledgera.db").toString()

    @AfterTest
    fun clean() {
        folder.toFile().deleteRecursively()
    }

    private fun protection(ledger: String) = LedgerProtection(
        ledger, RustLedgerLock, store, store, forgetUpdateCopies = {}, nowSeconds = { 0 },
        others = { profiles.list().profiles.map { it.ledger } - ledger },
    )

    private fun change(ledger: String, change: ProtectionChange) {
        val outcome = protection(ledger).apply(change)
        assertFalse(outcome.failed, outcome.message)
    }

    private fun <T> opened(ledger: String, use: suspend (RustEngineAdapter) -> T): T = runBlocking {
        assertEquals(LedgerDoor.Open, LedgerGate(ledger, RustLedgerLock, store, store).open())
        protection(ledger).catchUp()
        val engine = RustEngineAdapter(ledger)
        try { use(engine) } finally { engine.close() }
    }

    private fun create(name: String, currency: String): LedgerProfile =
        create(name, ProfileContent.Empty(InitialSetupInput(currency, "Cash", "10")))

    private fun create(name: String, content: ProfileContent): LedgerProfile = opened(first) {
        val draft = profiles.draft(NewProfile(name, "teal", content), first)
        protection(first).encryptLikeThis(draft.ledger)
        draft.finish()
    }

    private fun opensWith(ledger: String, recoveryKey: String) = try {
        RustLedgerLock.recover(ledger, recoveryKey)
        RustEngineAdapter(ledger).let { runBlocking { it.close() } }
        true
    } catch (_: LedgerRecoveryException) {
        false
    }

    @Test
    fun theFirstLedgerMayHaveAnotherName() {
        // As on a phone, where it was there before profiles.
        val own = folder.resolve("ledger.db").toString()
        val here = RustProfiles(folder, installId = { "installation" }, firstLedger = own)
        opened(own) { it.completeInitialSetup(InitialSetupInput("KZT", "Cash", "10")) }
        val made = opened(own) {
            here.draft(NewProfile("Second", "teal", ProfileContent.Empty(InitialSetupInput("EUR", "Cash", "5"))), own).finish()
        }
        here.rename(LedgerProfile.FIRST_ID, "Home")
        assertEquals(listOf(own, made.ledger), here.list().profiles.map { it.ledger })
        assertEquals("Home", here.list().profiles.first().name)
        assertFalse(Path.of(first).exists())
    }

    @Test
    fun aNewProfileIsAnotherLedgerInAnotherCurrency() {
        opened(first) { it.completeInitialSetup(InitialSetupInput("KZT", "Cash", "0")) }
        assertEquals(listOf(LedgerProfile.FIRST_ID), profiles.list().profiles.map { it.id })
        val spain = create("Spain", "EUR")
        assertEquals("EUR", opened(spain.ledger) { it.baseCurrency() })
        assertEquals("KZT", opened(first) { it.baseCurrency() })
        profiles.opened(spain.id)
        assertEquals(spain.id, profiles.list().last)

        val (ledgers, others) = profiles.files(spain.ledger)
        assertEquals(listOf(spain.ledger, first), ledgers.map { it.toString() })
        assertTrue(others.single().exists())
    }

    @Test
    fun anEncryptedLedgerPassesItsWalletsAndItsCopyOn() {
        opened(first) { it.completeInitialSetup(InitialSetupInput("KZT", "Cash", "1000")) }
        change(first, ProtectionChange.Encrypt(RustLedgerLock.newRecoveryKey()))
        val copy = folder.resolve("copy.ledgera").toString()
        val carried = opened(first) {
            it.exportFullBackup(copy, "a password")
            val offer = profiles.walletOffers(first).single()
            assertEquals(Money(100_000, "KZT"), offer.balance)
            assertEquals(mapOf("KZT" to "KZT"), profiles.missingRates(first, "EUR"))
            assertTrue(profiles.checkBackup(first, copy, secret = null) > 0)
            ProfileContent.Carried(
                "EUR", listOf(CarriedWallet(offer.id, "1000")), listOf(CarriedRate("KZT", "1", "500")), tags = true,
            )
        }
        val spain = create("Spain", carried)
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(spain.ledger).kind)
        opened(spain.ledger) {
            assertEquals("EUR", it.baseCurrency())
            assertEquals(Money(100_000, "KZT"), profiles.walletOffers(spain.ledger).single().balance)
        }
        val restored = create("Copy", ProfileContent.Backup(copy, secret = null))
        assertEquals("KZT", opened(restored.ledger) { it.baseCurrency() })
        assertEquals(3, profiles.list().profiles.size)
    }

    @Test
    fun oneRecoveryKeyOpensEveryProfileAlsoAfterItWasReplaced() {
        opened(first) { }
        val old = RustLedgerLock.newRecoveryKey()
        val plain = create("Plain", "USD")
        change(first, ProtectionChange.Encrypt(old))
        val spain = create("Spain", "EUR")
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(spain.ledger).kind)
        assertTrue(protection(plain.ledger).hasSharedKey())
        change(plain.ledger, ProtectionChange.EncryptAsOthers)
        assertEquals(1, store.people.size)
        for (ledger in listOf(first, spain.ledger, plain.ledger)) assertTrue(opensWith(ledger, old))

        val new = RustLedgerLock.newRecoveryKey()
        change(first, ProtectionChange.Renew(new))
        assertEquals(1, store.people.size, "the old key of the person is needed no more")
        for (ledger in listOf(first, spain.ledger, plain.ledger)) {
            assertFalse(opensWith(ledger, old))
            assertTrue(opensWith(ledger, new))
        }
        assertTrue(RustLedgerLock.lock(spain.ledger).ledgerKeyDue)
        val before = store.ledgers.keys.toSet()
        assertEquals("EUR", opened(spain.ledger) { it.baseCurrency() })
        assertFalse(RustLedgerLock.lock(spain.ledger).ledgerKeyDue)
        assertEquals(1, (store.ledgers.keys - before).size)
        assertEquals(3, store.ledgers.size, "the key it had is gone")

        change(first, ProtectionChange.Decrypt)
        assertEquals("EUR", opened(spain.ledger) { it.baseCurrency() })
        assertEquals(1, store.people.size)
        change(spain.ledger, ProtectionChange.Decrypt)
        change(plain.ledger, ProtectionChange.Decrypt)
        assertTrue(store.people.isEmpty() && store.ledgers.isEmpty())
    }

    @Test
    fun aLedgerLeftByAnUpdateIsEncryptedAlsoWhenTheLedgerAlreadyWas() {
        opened(first) { }
        val left = first + ".from-update-7-1"
        Files.copy(Path.of(first), Path.of(left))
        change(first, ProtectionChange.Encrypt(RustLedgerLock.newRecoveryKey()))
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(left).kind)

        val earlier = first + ".from-update-6-1"
        val plain = create("Plain", "USD").ledger.also { change(it, ProtectionChange.Decrypt) }
        Files.copy(Path.of(plain), Path.of(earlier))
        opened(first) { }
        assertEquals(LedgerFileKind.Encrypted, RustLedgerLock.lock(earlier).kind)
    }

    @Test
    fun aLostKeyFileComesBackFromAnotherProfile() {
        opened(first) { }
        val recoveryKey = RustLedgerLock.newRecoveryKey()
        change(first, ProtectionChange.Encrypt(recoveryKey))
        val spain = create("Spain", "EUR")
        // Once opened with its key file, as a new profile is right away.
        opened(spain.ledger) { }
        val keyFile = Path.of(spain.ledger + ".key")
        for (lose in listOf({ Files.delete(keyFile) }, { Files.writeString(keyFile, "not a key file"); Unit })) {
            lose()
            assertTrue(protection(spain.ledger).keyFileLost)
            assertEquals("EUR", opened(spain.ledger) { it.baseCurrency() })
            assertFalse(protection(spain.ledger).keyFileLost)
            assertTrue(opensWith(spain.ledger, recoveryKey))
            assertEquals(2, store.ledgers.size, "the key it had is gone")
            assertEquals(1, store.people.size)
        }

        // Alone it needs a new key.
        change(spain.ledger, ProtectionChange.Decrypt)
        Files.delete(Path.of("$first.key"))
        opened(first) { }
        assertTrue(protection(first).keyFileLost)
        val new = RustLedgerLock.newRecoveryKey()
        change(first, ProtectionChange.Renew(new))
        assertTrue(opensWith(first, new))
        assertEquals(1, store.ledgers.size)
    }

    private fun income(amount: String) = CreateOperationRequest(
        type = "income", date = "2026-01-05", walletId = 1, amountOriginal = amount, currency = "KZT",
        rateAtOperation = "1", amountBase = amount, category = "Salary", note = "",
    )

    /** Every screen reads the ledger, and nothing gets into it. */
    @Test
    fun aLedgerOfTheArchiveShowsEverythingAndTakesNothing() {
        val journal = folder.resolve("journal.csv").toString()
        val copy = folder.resolve("copy.json").toString()
        opened(first) {
            it.completeInitialSetup(InitialSetupInput("KZT", "Cash", "1000"))
            it.createRecord(income("50"))
            it.exportRecordsCsv(journal)
            it.exportFullBackup(copy)
        }
        val before = Files.readAllBytes(Path.of(first))
        runBlocking {
            val engine = RustEngineAdapter(first, viewOnly = true)
            val ledger = OpenLedger(
                engine,
                setupPending = false,
                LedgerSurroundings(
                    syncStore = InMemorySyncSettingsStore(key = "key", enabled = true),
                    cloudStore = InMemoryCloudSettingsStore(),
                    deviceName = "Desk",
                    importFiles = { null },
                    distributionReserveDays = 3,
                    storeDispatcher = Dispatchers.IO,
                    viewOnly = true,
                    protection = protection(first),
                ),
                context = Dispatchers.Default,
            )
            assertNull(ledger.protection, "nothing sends a person to a card that is not there")
            val failures = with(ledger) {
                listOf(operations, debts, mandatory, reports, budget, analytics, distribution, dashboard, settings)
                    .forEach { it.refresh() }
                mapOf(
                    "operations" to operations.state.first { !it.loading && it.records.isNotEmpty() }.error,
                    "debts" to debts.state.first { !it.loading }.error,
                    "mandatory" to mandatory.state.first { !it.loading }.error,
                    "reports" to reports.state.first { !it.loading }.error,
                    "budget" to budget.state.first { !it.loading }.error,
                    "analytics" to analytics.state.first { !it.loading }.error,
                    "distribution" to distribution.state.first { !it.loading }.error,
                    "dashboard" to dashboard.state.first { !it.loading }.error,
                    "settings" to settings.state.first { !it.loading }.error,
                )
            }
            assertEquals(emptyMap(), failures.filterValues { it != null })
            engine.runAudit()

            val refused = "This profile is in the archive. It can only be viewed"
            for (change in listOf<suspend () -> Any?>(
                { engine.createRecord(income("1")) },
                { engine.importRecordsCsv(journal) },
                { engine.importFullBackup(copy) },
                { engine.setBaseCurrency("EUR") },
            )) {
                assertTrue(refused in runCatching { change() }.exceptionOrNull()?.message.orEmpty())
            }
            assertTrue(runCatching { engine.startSync(SyncStartRequest("Desk", groupKey = null, discovery = false)) }.isFailure)
            assertTrue(engine.exportFullBackup(copy).importedRows > 0)
            ledger.close()
        }
        assertContentEquals(before, Files.readAllBytes(Path.of(first)))
        opened(first) { it.createRecord(income("1")) }
    }

    @Test
    fun theLedgerOfAnotherDeviceBecomesAProfileOnce() {
        opened(first) { it.completeInitialSetup(InitialSetupInput("KZT", "Cash", "0")) }
        val elsewhere = RustEngineAdapter(folder.resolve("other-device.db").toString())
        runBlocking {
            try {
                elsewhere.completeInitialSetup(InitialSetupInput("EUR", "Card", "10"))
                val sync = elsewhere.startSync(SyncStartRequest("Laptop", groupKey = null, discovery = false))
                val source = JoinSource.Network("127.0.0.1:${sync.port}", elsewhere.openSyncPairing().code)
                val wrong = JoinSource.Network(source.address, "AAAAAAAAAA")
                assertFailsWith<SyncException> { profiles.join("Joined", "teal", wrong, first, emptyList()) }
                assertEquals(1, profiles.list().profiles.size)

                val joined = profiles.join("Joined", "teal", source, first, emptyList())
                val made = joined.draft.finish()
                assertEquals("EUR", opened(made.ledger) { it.baseCurrency() })
                assertEquals("KZT", opened(first) { it.baseCurrency() })

                val here = ProfileGroup(made.id, made.name, joined.ledger, "EUR", joined.groupKey, inCloud = false)
                val again = JoinSource.Network(source.address, elsewhere.openSyncPairing().code)
                val refused = assertFailsWith<LedgerElsewhereException> {
                    profiles.join("Again", "teal", again, first, listOf(here))
                }
                assertEquals(made.id, refused.profileId)
                assertEquals(2, profiles.list().profiles.size)
            } finally {
                elsewhere.stopSync()
                elsewhere.close()
            }
        }
    }

    @Test
    fun aDeletedProfileTakesItsFolderAndItsKeysWithIt() {
        opened(first) { }
        change(first, ProtectionChange.Encrypt(RustLedgerLock.newRecoveryKey()))
        val spain = create("Spain", "EUR")
        assertEquals(2, store.ledgers.size)
        profiles.archive(LedgerProfile.FIRST_ID, at = 5)
        assertEquals(5, profiles.list().profiles.first().archivedAt)
        assertTrue(runCatching { profiles.delete(spain.id) }.isFailure, "the last one to work in")
        profiles.restore(LedgerProfile.FIRST_ID)

        opened(spain.ledger) { }
        val forget = protection(spain.ledger).forgetDeleted()
        profiles.delete(spain.id)
        assertTrue(forget())
        assertFalse(Path.of(spain.ledger).parent.exists())
        assertEquals(listOf(LedgerProfile.FIRST_ID), profiles.list().profiles.map { it.id })
        assertEquals(1, store.ledgers.size)
        assertEquals(1, store.people.size, "the other profile opens with it")
        assertEquals("KZT", opened(first) { it.baseCurrency() })
    }
}
