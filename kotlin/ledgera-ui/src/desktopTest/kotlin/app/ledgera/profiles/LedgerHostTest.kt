package app.ledgera.profiles

import app.ledgera.lock.BackupSecretException
import app.ledgera.lock.LedgerDoor
import app.ledgera.lock.ProtectionOutcome
import app.ledgera.model.Money
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.model.SyncStartRequest
import app.ledgera.model.SyncStatus
import app.ledgera.operations.FakeEngineAdapter
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import app.ledgera.settings.InitialSetupInput
import app.ledgera.settings.syncErrorText
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.ManualTime
import app.ledgera.shell.OpenLedger
import app.ledgera.ui.SaveTarget
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow

private fun profile(id: String) = LedgerProfile(id, name = if (id == LedgerProfile.FIRST_ID) "" else id, colour = "", ledger = "$id.db")

/** Which ledger is open, and what a failure leads to, on a clock the test moves. */
class LedgerHostTest {
    private val time = ManualTime()
    private val scope = CoroutineScope(time)
    private val log = mutableListOf<String>()
    private val list = FakeList()
    private val opener = FakeOpener()
    private var quit = 0
    private val host = LedgerHost(
        opener, list, profile("main"), scope, time, windowHidden = MutableStateFlow(false), quit = { quit++ },
    )
    private val profiles = ProfilesViewModel(host, list, scope, time, nowSeconds = { 1_790_000_000 })

    private inner class FakeList : ProfileEngine {
        val all = mutableListOf(profile("main"), profile("spain"))
        var last = "main"
        var readable = true
        var draftFails = false
        var made: NewProfile? = null
        val offers = listOf(
            WalletOffer(1, "Cash", "KZT", Money(12_345, "KZT"), approximate = false),
            WalletOffer(2, "Card", "USD", Money(-500, "USD"), approximate = false),
        )
        override fun walletOffers(ledger: String) = offers.also { assertEquals("main.db", ledger) }
        override fun missingRates(ledger: String, baseCurrency: String) = mapOf("KZT" to "KZT", "USD" to "KZT", "GEL" to "GEL")
        override fun checkBackup(beside: String, path: String, secret: String?): Long = when {
            path == "torn" -> error("not a backup")
            secret != "right" -> throw BackupSecretException(wrong = secret != null)
            else -> 7
        }
        override fun list() = if (readable) ProfileList(all.toList(), last) else error("unreadable")
        override fun rename(id: String, name: String) = put(id) { it.copy(name = name) }
        override fun setColour(id: String, colour: String) = put(id) { it.copy(colour = colour) }
        private fun put(id: String, change: (LedgerProfile) -> LedgerProfile) = all.replaceAll { if (it.id == id) change(it) else it }
        var changeFails = false
        override fun archive(id: String, at: Long) = if (changeFails) error("read only") else put(id) { it.copy(archivedAt = at) }
        override fun restore(id: String) = put(id) { it.copy(archivedAt = null) }
        override fun delete(id: String) {
            check(all.removeAll { it.id == id })
            log += "delete $id"
        }
        override fun opened(id: String) { last = id }
        override fun clearDrafts() { log += "drafts" }
        var elsewhere: String? = null
        override fun join(
            name: String, colour: String, source: JoinSource, beside: String, others: List<ProfileGroup>,
        ): JoinedDraft {
            assertEquals(listOf("main"), others.map { it.profileId })
            elsewhere?.let { throw LedgerElsewhereException(it) }
            if (name == "gone") throw SyncException(SyncErrorCode.WRONG_CODE)
            return JoinedDraft(draft(NewProfile(name, colour, ProfileContent.Backup("", null)), beside), "group-key", "n5")
        }
        override fun draft(profile: NewProfile, beside: String) = object : ProfileDraft {
            override val ledger = "draft.db".also { made = profile }
            override fun finish(): LedgerProfile {
                if (draftFails) error("disk full")
                return LedgerProfile("new", profile.name, profile.colour, "new.db").also { all += it }
            }
            override fun discard() { log += "discarded" }
        }
    }

    private inner class FakeOpener : LedgerOpener {
        val results = mutableMapOf<String, LedgerOpening>()
        var afterUpdate = false
        var hold = CompletableDeferred(Unit)

        override suspend fun open(profile: LedgerProfile, unlocked: Boolean): LedgerOpening {
            hold.await()
            log += "open ${profile.id}"
            val result = results[profile.id]
            if (result != null && !(unlocked && result is LedgerOpening.Locked)) return result
            return LedgerOpening.Ready(LoggingEngine(profile.id), setupPending = false, protection = null)
        }

        override fun load(profile: LedgerProfile, ready: LedgerOpening.Ready, change: ProtectionOutcome?) = OpenLedger(
            ready.engine,
            setupPending = false,
            LedgerSurroundings(
                syncStore = InMemorySyncSettingsStore(key = "key", enabled = true),
                cloudStore = InMemoryCloudSettingsStore(),
                deviceName = "Desk",
                importFiles = { null },
                distributionReserveDays = 5,
                storeDispatcher = time,
                viewOnly = profile.isArchived,
            ),
            context = time,
            journalContext = EmptyCoroutineContext,
        )

        val prepared = mutableListOf<ProfileStart>()
        var prepareFails = false
        override fun groups() = listOf(ProfileGroup("main", "", "", "KZT", "key", inCloud = true))
        override fun prepare(profile: LedgerProfile, start: ProfileStart) {
            if (prepareFails) error("secure storage is locked")
            prepared += start
            log += "prepare ${profile.id}"
        }

        var copyProblem: String? = null
        var secretsStay = false
        override fun isEncrypted(profile: LedgerProfile) = true
        override suspend fun saveCopy(profile: LedgerProfile, path: String, password: String?) {
            copyProblem?.let { throw ProfileCopyException(it) }
            log += "copy ${profile.id} $path $password"
        }
        override fun forgetDeleted(profile: LedgerProfile): () -> Boolean {
            check(list.all.any { it.id == profile.id }) { "the keys are read before the ledger goes" }
            return { log += "forget ${profile.id}"; !secretsStay }
        }

        override fun reportFailedStart() = afterUpdate.also { log += "failed start" }
    }

    private inner class LoggingEngine(private val id: String) : FakeEngineAdapter() {
        private var syncing = false
        override suspend fun startSync(request: SyncStartRequest): SyncStatus {
            log += "sync+ $id"
            syncing = true
            return syncStatus()!!
        }
        override suspend fun stopSync() {
            if (syncing) log += "sync- $id"
            syncing = false
        }
        override suspend fun syncStatus(): SyncStatus? = if (!syncing) null else SyncStatus(
            running = true, deviceId = "me", deviceName = "Desk", port = 1, paired = false, pairingOpen = false,
            pairingExpiresInSeconds = 0, discoveryActive = true, lastError = null,
        )
        override suspend fun close() { log += "close $id" }
    }

    private fun started() {
        host.start()
        settle()
        log.clear()
    }

    private fun settle() = time.advance(2 * OpenLedger.SETTLE_MILLIS)

    private val shown get() = host.state.value

    @Test
    fun theProfileThatWasOpenLastOpensAtTheStart() {
        list.last = "spain"
        host.start()
        settle()
        assertEquals(listOf("drafts", "open spain", "sync+ spain"), log)
        assertEquals("spain", shown.current.id)
        assertTrue(shown.several)
    }

    @Test
    fun aListThatCannotBeReadLeavesTheFirstProfile() {
        list.readable = false
        host.start()
        settle()
        assertEquals("main", shown.current.id)
        assertIs<LedgerView.Open>(shown.view)
        assertEquals(false, shown.several)
    }

    @Test
    fun theOldLedgerIsStoppedAndClosedBeforeTheNextOneOpens() {
        started()
        val before = host.open!!.ledger
        host.switchTo("spain")
        settle()
        assertEquals(listOf("sync- main", "close main", "open spain", "sync+ spain"), log)
        assertEquals("spain", list.last)
        assertTrue(host.open!!.ledger !== before)
    }

    @Test
    fun switchingBackAndForthLeavesNothingRunning() {
        started()
        repeat(20) {
            host.switchTo(if (it % 2 == 0) "spain" else "main")
            settle()
        }
        assertEquals(20, log.count { it.startsWith("close") })
        assertEquals(log.count { it.startsWith("sync-") }, log.count { it.startsWith("sync+") })
        log.clear()
        host.switchTo("spain")
        settle()
        log.clear()
        time.advance(3 * 60 * 60_000L)
        assertEquals(emptyList(), log, "only the open ledger works, and quietly")
    }

    @Test
    fun aSecondClickWhileAProfileOpensIsIgnored() {
        started()
        opener.hold = CompletableDeferred()
        host.switchTo("spain")
        settle()
        assertTrue(host.busy.value)
        assertEquals("main", shown.current.id)
        host.switchTo("spain")
        opener.hold.complete(Unit)
        settle()
        assertEquals(1, log.count { it == "open spain" })
        assertEquals(false, host.busy.value)
    }

    @Test
    fun aProfileThatDoesNotOpenGivesThePreviousOneBackAndDoesNotBlameTheUpdate() {
        for ((opening, words) in listOf(LedgerOpening.Failed to "could not be opened", LedgerOpening.TooNew to "newer version")) {
            opener.results["spain"] = opening
            opener.afterUpdate = true
            started()
            host.switchTo("spain")
            settle()
            assertEquals("main", shown.current.id)
            assertTrue(words in host.open!!.notice!!)
            assertTrue("failed start" !in log)
            assertEquals(0, quit)
            assertEquals("main", list.last)
        }
    }

    @Test
    fun atTheStartNoOtherProfileOpensByItself() {
        opener.results["main"] = LedgerOpening.Failed
        host.start()
        settle()
        assertEquals(LedgerView.Failed(tooNew = false), shown.view)
        assertEquals(listOf("spain"), shown.others.map { it.id })
        assertEquals(0, quit)

        profiles.open(shown.others.single(), unsavedInput = false)
        settle()
        assertEquals("spain", shown.current.id)
        assertIs<LedgerView.Open>(shown.view)
    }

    @Test
    fun aFailedFirstStartAfterAnUpdateGoesBackToTheOldVersion() {
        opener.results["main"] = LedgerOpening.Failed
        opener.afterUpdate = true
        host.start()
        settle()
        assertEquals(1, quit)
        assertEquals(LedgerView.Opening, shown.view)
    }

    @Test
    fun aLockedProfileShowsItsLockAndOpensAfterIt() {
        opener.results["spain"] = LedgerOpening.Locked(LedgerDoor.Locked(recoverable = true, storeFailed = false))
        started()
        host.switchTo("spain")
        settle()
        assertIs<LedgerView.Locked>(shown.view)
        assertEquals("spain", shown.current.id)
        assertEquals("main", list.last, "the next start does not lead to the lock")
        host.unlocked("notice")
        settle()
        assertEquals("notice", host.open!!.notice)
        assertEquals("spain", list.last)
    }

    @Test
    fun aNewProfileOpensAtOnce() {
        started()
        profiles.showNew()
        profiles.createEmpty(ProfileBasics(" ", "teal"), InitialSetupInput("EUR", "Cash", ""))
        assertEquals("Enter a profile name", profiles.state.value.error)
        profiles.createEmpty(ProfileBasics(" Portugal ", "teal"), InitialSetupInput("EUR", "Cash", ""))
        settle()
        assertEquals(LedgerProfile("new", "Portugal", "teal", "new.db"), shown.current)
        assertNull(profiles.state.value.dialog)
        assertEquals(3, shown.profiles.size)
    }

    @Test
    fun aProfileThatCannotBeMadeLeavesTheOpenOneAlone() {
        started()
        list.draftFails = true
        profiles.showNew()
        profiles.createEmpty(ProfileBasics("Portugal", "teal"), InitialSetupInput("EUR", "Cash", ""))
        settle()
        assertEquals("The profile could not be created", profiles.state.value.error)
        assertEquals(ProfileDialog.New, profiles.state.value.dialog)
        assertEquals(listOf("discarded"), log)
    }

    @Test
    fun walletsAreCarriedWithTheBalancesAndRatesThePersonConfirmed() {
        started()
        profiles.showNew()
        profiles.chooseBaseCurrency("EUR")
        settle()
        assertEquals(list.offers, profiles.state.value.offers)
        assertEquals(MissingRates("EUR", mapOf("KZT" to "KZT", "USD" to "KZT", "GEL" to "GEL")), profiles.state.value.rates)

        fun attempt(wallets: List<CarriedWallet>, rate: String): String? {
            // The lari is of no wallet: its rate is not needed.
            val rates = listOf(CarriedRate("KZT", "1", rate), CarriedRate("GEL", "1", ""))
            profiles.createCarried(ProfileBasics("Spain", "teal"), ProfileContent.Carried("eur", wallets, rates, tags = true))
            return profiles.state.value.error
        }
        val both = listOf(CarriedWallet(1, "1 200,50"), CarriedWallet(2, "0"))
        assertEquals("Choose at least one wallet", attempt(emptyList(), "2"))
        assertEquals("Enter the balance of every chosen wallet", attempt(listOf(CarriedWallet(1, " ")), "2"))
        assertEquals("Enter a valid non-negative number", attempt(listOf(CarriedWallet(1, "-5")), "2"))
        assertEquals("Rate must be a positive number", attempt(both, "0"))
        assertNull(list.made)

        attempt(both, "550,5")
        settle()
        assertEquals("new", shown.current.id)
        assertEquals(
            ProfileContent.Carried(
                "EUR",
                listOf(CarriedWallet(1, "1200.50"), CarriedWallet(2, "0")),
                listOf(CarriedRate("KZT", "1", "550.5")),
                tags = true,
            ),
            list.made!!.content,
        )
    }

    @Test
    fun aBackupIsOpenedBeforeItBecomesAProfile() {
        started()
        profiles.showNew()
        profiles.createFromBackup(ProfileBasics("Copy", "teal"))
        assertEquals("Choose a backup first", profiles.state.value.error)
        profiles.chooseBackup("torn")
        settle()
        assertEquals("The copy could not be read", profiles.state.value.error)

        profiles.chooseBackup("/home/me/copy.ledgera")
        settle()
        assertEquals("copy.ledgera", profiles.state.value.backup!!.fileName)
        assertTrue(profiles.state.value.backup!!.needsSecret)
        assertNull(profiles.state.value.error)
        profiles.openBackup("guess")
        settle()
        assertEquals("Wrong password or recovery key. One mistyped character is enough: compare it with what you saved", profiles.state.value.error)
        profiles.openBackup("right")
        settle()
        assertEquals(7, profiles.state.value.backup!!.rows)
        assertNull(profiles.state.value.error)

        profiles.createFromBackup(ProfileBasics("Copy", "teal"))
        settle()
        assertEquals(ProfileContent.Backup("/home/me/copy.ledgera", "right"), list.made!!.content)
        assertEquals("new", shown.current.id)
        assertNull(profiles.state.value.backup, "the password is not kept")
    }

    private fun archive(id: String) {
        profiles.showArchive(shown.profiles.single { it.id == id })
        profiles.archive()
        settle()
    }

    @Test
    fun aProfileInTheArchiveOnlyShowsItsLedger() {
        started()
        archive("main")
        // The open one is opened again, and nothing works on it.
        assertEquals(listOf("sync- main", "close main", "open main"), log)
        assertTrue(host.open!!.ledger.viewOnly)
        assertEquals(1_790_000_000, shown.current.archivedAt)
        assertEquals(listOf("spain"), shown.active.map { it.id })
        assertTrue(!shown.canLeave(shown.active.single()), "one stays to work in")
        log.clear()
        time.advance(3 * 60 * 60_000L)
        assertEquals(emptyList(), log)

        profiles.restore(shown.current)
        settle()
        assertEquals(listOf("close main", "open main", "sync+ main"), log)
        assertTrue(!host.open!!.ledger.viewOnly)
    }

    @Test
    fun theArchiveIsViewedButDoesNotOpenByItself() {
        started()
        archive("spain")
        assertEquals(emptyList(), log, "it was closed and stays closed")
        profiles.open(shown.archived.single(), unsavedInput = false)
        settle()
        assertEquals("spain", shown.current.id)
        assertEquals(listOf("main"), shown.others.map { it.id })
        assertEquals("main", list.last)

        list.last = "spain"
        host.start()
        settle()
        assertEquals("main", shown.current.id)
    }

    @Test
    fun aListThatDoesNotChangeSaysSo() {
        started()
        list.changeFails = true
        archive("spain")
        assertEquals("The profile could not be moved to the archive", profiles.state.value.error)
        assertEquals(emptyList(), shown.archived)
    }

    private fun carryOverAndArchive() {
        profiles.showNew()
        profiles.chooseBaseCurrency("EUR")
        settle()
        val content = ProfileContent.Carried("EUR", listOf(CarriedWallet(1, "5")), listOf(CarriedRate("KZT", "1", "2")), tags = true)
        profiles.createCarried(ProfileBasics("Georgia", "teal"), content, archiveOpen = true)
        settle()
    }

    @Test
    fun theOldProfileGoesToTheArchiveOnceTheNewOneIsOpen() {
        started()
        carryOverAndArchive()
        assertEquals("new", shown.current.id)
        assertEquals(listOf("main"), shown.archived.map { it.id })
        assertTrue(!host.open!!.ledger.viewOnly)
    }

    @Test
    fun theOldProfileStaysWhenTheNewOneDoesNotOpen() {
        opener.results["new"] = LedgerOpening.Failed
        started()
        carryOverAndArchive()
        assertEquals("main", shown.current.id)
        assertEquals(emptyList(), shown.archived)
    }

    @Test
    fun aProfileThatJoinedAGroupOpensWithItsKey() {
        started()
        profiles.showNew()
        profiles.joinNetwork(ProfileBasics("Joined", "teal", cloud = true), " 10.0.0.2 ", "ABCD-1234")
        settle()
        assertEquals("new", shown.current.id)
        assertTrue(log.indexOf("prepare new") < log.indexOf("open new"))
        val start = opener.prepared.single()
        assertEquals(Triple("group-key", "n5", true), Triple(start.groupKey, start.ledger, start.cloud))
        assertNull(profiles.state.value.dialog)
    }

    @Test
    fun aGroupThatIsHereAlreadyOffersItsProfile() {
        list.elsewhere = "spain"
        list.archive("spain", 5)
        started()
        profiles.showNew()
        profiles.joinNetwork(ProfileBasics("Again", "teal"), "10.0.0.2", "ABCD1234")
        settle()
        assertEquals("main", shown.current.id)
        assertEquals("spain", profiles.state.value.elsewhere?.id)
        assertEquals(2, list.all.size)
        profiles.openElsewhere()
        settle()
        assertEquals("spain", shown.current.id)
        assertEquals(false, shown.current.isArchived)
        assertNull(profiles.state.value.dialog)
    }

    @Test
    fun aRefusedJoinSaysWhyAndLeavesNothing() {
        started()
        profiles.showNew()
        profiles.joinNetwork(ProfileBasics("gone", "teal"), "10.0.0.2", " ")
        assertEquals("Pairing code is required", profiles.state.value.error)
        profiles.joinNetwork(ProfileBasics("gone", "teal"), "10.0.0.2", "ABCD1234")
        settle()
        assertEquals(syncErrorText(SyncErrorCode.WRONG_CODE), profiles.state.value.error)
        opener.prepareFails = true
        profiles.joinNetwork(ProfileBasics("Joined", "teal"), "10.0.0.2", "ABCD1234")
        settle()
        assertEquals("The profile could not be created", profiles.state.value.error)
        assertEquals(listOf("main", "spain"), list.all.map { it.id })
        assertEquals("main", shown.current.id)
    }

    @Test
    fun aProfileIsDeletedAfterItsCopy() {
        started()
        val spain = shown.others.single()
        assertTrue(shown.canDelete(spain))
        assertTrue(!shown.canDelete(shown.current))
        profiles.showDelete(spain)
        settle()
        assertEquals(ProfileDialog.Delete(spain, encrypted = true), profiles.state.value.dialog)
        profiles.delete("password") { _, _ -> }
        settle()
        assertEquals(emptyList(), log, "no place for the copy was chosen")

        opener.copyProblem = "locked"
        profiles.delete("password") { _, onChosen -> onChosen(SaveTarget("/copy")) }
        settle()
        assertEquals("locked", profiles.state.value.error)
        assertEquals(2, shown.profiles.size)

        opener.copyProblem = null
        profiles.delete("password") { protected, onChosen ->
            assertTrue(protected)
            onChosen(SaveTarget("/copy"))
        }
        settle()
        assertEquals(listOf("copy spain /copy password", "delete spain", "forget spain"), log)
        assertEquals(listOf("main"), shown.profiles.map { it.id })
        assertNull(profiles.state.value.dialog)
        assertEquals("The profile was deleted. Its copy is in the file you chose", profiles.state.value.notice)
        assertEquals(false, host.busy.value)
    }

    @Test
    fun withoutItsCopyInTheChosenPlaceTheProfileStays() {
        started()
        profiles.showDelete(shown.others.single())
        settle()
        profiles.delete(null) { _, onChosen ->
            onChosen(SaveTarget("/private", deliver = { throw IllegalStateException() }, discard = { log += "discard" }))
        }
        settle()
        assertEquals(listOf("copy spain /private null", "discard"), log)
        assertEquals(listOf("main", "spain"), shown.profiles.map { it.id })
        assertEquals("The profile could not be deleted", profiles.state.value.error)
        assertEquals(false, host.busy.value)
    }

    @Test
    fun theLetterOfAProfileIsWhole() {
        assertEquals("И", profileLetter(" испания"))
        assertEquals("\uD83C\uDFE0", profileLetter("\uD83C\uDFE0 Home"))
        assertEquals("", profileLetter(""))
    }

    @Test
    fun keysThatStayedAreMentioned() {
        started()
        opener.secretsStay = true
        profiles.showDelete(shown.others.single())
        settle()
        profiles.delete(null) { _, onChosen -> onChosen(SaveTarget("/copy")) }
        settle()
        assertTrue("stayed" in profiles.state.value.notice!!)
    }

    @Test
    fun theFirstProfileCannotBeDeleted() {
        list.last = "spain"
        started()
        assertTrue(shown.canLeave(shown.others.single()))
        assertTrue(!shown.canDelete(shown.others.single()))
    }

    @Test
    fun aFormWithInputAsksFirst() {
        started()
        profiles.open(profile("spain"), unsavedInput = true)
        settle()
        assertEquals("main", shown.current.id)
        assertIs<ProfileDialog.UnsavedInput>(profiles.state.value.dialog)
        profiles.closeDialog()
        profiles.confirmOpen()
        settle()
        assertEquals("main", shown.current.id)
        profiles.open(profile("spain"), unsavedInput = true)
        profiles.confirmOpen()
        settle()
        assertEquals("spain", shown.current.id)
    }

    @Test
    fun aProfileIsRenamedWithoutBeingClosed() {
        started()
        profiles.showEdit(shown.current)
        profiles.edit("", "red")
        settle()
        assertEquals("" to "red", shown.current.name to shown.current.colour)
        profiles.showEdit(shown.current)
        profiles.edit("Kazakhstan", "red")
        settle()
        assertEquals("Kazakhstan", shown.current.name)
        assertEquals(emptyList(), log)
        assertEquals("teal", profiles.freeColour())
    }
}
