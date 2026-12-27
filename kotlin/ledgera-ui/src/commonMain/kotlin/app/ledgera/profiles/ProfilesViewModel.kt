package app.ledgera.profiles

import app.ledgera.lock.BackupSecretException
import app.ledgera.model.SavedLedger
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import app.ledgera.settings.AccountViewModel
import app.ledgera.settings.InitialSetupInput
import app.ledgera.settings.InitialSetupValidation
import app.ledgera.settings.ProfileRestorer
import app.ledgera.settings.normalizeSyncAddress
import app.ledgera.settings.syncErrorText
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.currentEpochSeconds
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface ProfileDialog {
    data object New : ProfileDialog
    data class Edit(val profile: LedgerProfile) : ProfileDialog

    data class Archive(val profile: LedgerProfile) : ProfileDialog

    /** [encrypted]: null until it is known. */
    data class Delete(val profile: LedgerProfile, val encrypted: Boolean? = null) : ProfileDialog

    /** A form has input that opening [profile] would lose. */
    data class UnsavedInput(val profile: LedgerProfile) : ProfileDialog
}

/** [byCurrency] is what [ProfileEngine.missingRates] says about [baseCurrency]; null until then. */
data class MissingRates(val baseCurrency: String, val byCurrency: Map<String, String>? = null) {
    /** The rates to ask for, for wallets in [currencies]. */
    fun ask(currencies: List<String>): List<String> = currencies.mapNotNull { byCurrency.orEmpty()[it] }.distinct()
}

/** The backup a new profile is made from. */
data class ChosenBackup(
    val path: String,
    val secret: String? = null,
    /** Null until the copy could be read. */
    val rows: Long? = null,
    /** It is protected, and the open ledger's key does not open it. */
    val needsSecret: Boolean = false,
) {
    val fileName: String get() = path.substringAfterLast('/').substringAfterLast('\\')
}

data class ProfilesUiState(
    val dialog: ProfileDialog? = null,
    /** The wallets of the open ledger for a new profile; null until they are read. */
    val offers: List<WalletOffer>? = null,
    val rates: MissingRates? = null,
    val backup: ChosenBackup? = null,
    val busy: Boolean = false,
    /** The group of the entered code belongs to this profile. */
    val elsewhere: LedgerProfile? = null,
    /** A catalog text. */
    val error: String? = null,
    /** What was done, for the card in Settings; a catalog text. */
    val notice: String? = null,
)

/** The profile menu, the card in Settings and their dialogs. Outlives the open ledger, like [host]. */
class ProfilesViewModel(
    val host: LedgerHost,
    private val engine: ProfileEngine,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher,
    private val nowSeconds: () -> Long = ::currentEpochSeconds,
) : ProfileRestorer {
    private val mutableState = MutableStateFlow(ProfilesUiState())
    val state: StateFlow<ProfilesUiState> = mutableState.asStateFlow()

    fun showNew() {
        show(ProfileDialog.New)
        mutableState.update { it.copy(offers = null, rates = null) }
        scope.launch {
            val ledger = host.state.value.current.ledger
            val offers = withContext(dispatcher) { runCatching { engine.walletOffers(ledger) } }
            mutableState.update {
                it.copy(offers = offers.getOrNull(), error = if (offers.isFailure) "The wallets could not be read" else it.error)
            }
        }
    }

    fun showEdit(profile: LedgerProfile) = show(ProfileDialog.Edit(profile))

    fun showArchive(profile: LedgerProfile) = show(ProfileDialog.Archive(profile))

    fun showDelete(profile: LedgerProfile) {
        show(ProfileDialog.Delete(profile))
        scope.launch {
            val encrypted = host.isEncrypted(profile)
            mutableState.update {
                val asked = it.dialog as? ProfileDialog.Delete
                if (asked?.profile == profile) it.copy(dialog = asked.copy(encrypted = encrypted)) else it
            }
        }
    }

    fun archive() {
        val profile = (state.value.dialog as? ProfileDialog.Archive)?.profile ?: return
        run("The profile could not be moved to the archive") {
            putAway(profile)
            mutableState.update { it.copy(dialog = null) }
        }
    }

    private suspend fun putAway(profile: LedgerProfile) {
        withContext(dispatcher) { engine.archive(profile.id, nowSeconds()) }
        listed(profile)
    }

    /** Out of the archive: it can be changed again and catches up with the other devices when it is open. */
    fun restore(profile: LedgerProfile) = run("The profile could not be returned from the archive") {
        withContext(dispatcher) { engine.restore(profile.id) }
        listed(profile)
    }

    private suspend fun listed(profile: LedgerProfile) {
        if (profile.id == host.state.value.current.id && host.open != null) host.reopen() else host.reload()
    }

    /** [pickPath] is asked for the file of the copy; without one nothing is deleted. */
    fun delete(password: String?, pickPath: (protectedCopy: Boolean) -> String?) {
        val profile = (state.value.dialog as? ProfileDialog.Delete)?.profile ?: return
        if (state.value.busy) return
        val path = pickPath(password != null) ?: return
        run("The profile could not be deleted") {
            val clean = try {
                host.delete(profile, path, password)
            } catch (refused: ProfileCopyException) {
                mutableState.update { it.copy(error = refused.message) }
                return@run
            }
            mutableState.update {
                it.copy(
                    dialog = null,
                    notice = if (clean) {
                        "The profile was deleted. Its copy is in the file you chose"
                    } else {
                        "The profile was deleted, but some of its keys or settings stayed on this device"
                    },
                )
            }
        }
    }

    fun closeDialog() {
        if (!state.value.busy) show(null)
    }

    private fun show(dialog: ProfileDialog?) = mutableState.update { it.copy(dialog = dialog, error = null, notice = null, backup = null, elsewhere = null) }

    /** [unsavedInput]: a form is open, so the person is asked first. */
    fun open(profile: LedgerProfile, unsavedInput: Boolean) {
        if (profile.id == host.state.value.current.id && host.open != null) return
        if (unsavedInput) show(ProfileDialog.UnsavedInput(profile)) else host.switchTo(profile.id)
    }

    fun confirmOpen() {
        val asked = state.value.dialog as? ProfileDialog.UnsavedInput ?: return
        show(null)
        host.switchTo(asked.profile.id)
    }

    /** The colour of a new profile: the first one no other profile has. */
    fun freeColour(): String {
        val taken = host.state.value.profiles.map { ProfileColour.of(it.colour).id }
        return ProfileColour.entries.map { it.id }.let { all -> all.find { it !in taken } ?: all.first() }
    }

    /** The base currency of a profile with carried wallets: which rates does the open ledger lack? */
    fun chooseBaseCurrency(typed: String) {
        val currency = CurrencyValidation.normalizeCurrencyCode(typed)
        val valid = CurrencyValidation.isValidCurrencyCode(typed)
        mutableState.update { it.copy(rates = if (valid) MissingRates(currency) else null) }
        if (!valid) return
        scope.launch {
            val ledger = host.state.value.current.ledger
            val missing = withContext(dispatcher) { runCatching { engine.missingRates(ledger, currency) } }
            mutableState.update {
                if (it.rates?.baseCurrency != currency) return@update it // another one was chosen since
                // Could not be found out: ask for all of them, the engine still prefers its own.
                val rates = missing.getOrElse { _ ->
                    it.offers.orEmpty().map(WalletOffer::currency).filter { own -> own != currency }.associateWith { own -> own }
                }
                it.copy(rates = MissingRates(currency, rates))
            }
        }
    }

    fun chooseBackup(path: String?) {
        if (!path.isNullOrBlank()) check(ChosenBackup(path.trim()))
    }

    /** [secret]: the password or the recovery key of the chosen copy. */
    fun openBackup(secret: String) {
        val chosen = state.value.backup ?: return
        if (secret.isNotBlank()) check(chosen.copy(secret = secret))
    }

    private fun check(backup: ChosenBackup) {
        mutableState.update { it.copy(backup = backup) }
        run("The copy could not be read") {
            val beside = host.state.value.current.ledger
            try {
                val rows = withContext(dispatcher) { engine.checkBackup(beside, backup.path, backup.secret) }
                mutableState.update { it.copy(backup = backup.copy(rows = rows, needsSecret = false)) }
            } catch (closed: BackupSecretException) {
                mutableState.update {
                    it.copy(backup = backup.copy(needsSecret = true), error = if (closed.wrong) closed.message else null)
                }
            }
        }
    }

    /** The account of the open profile; null while none is open. */
    val account: AccountViewModel? get() = host.open?.ledger?.takeIf { !it.viewOnly }?.account

    /** [cloud]: the profile syncs through the account from the start. */
    fun createEmpty(name: String, colour: String, setup: InitialSetupInput, cloud: Boolean = false) = create(
        name, colour, InitialSetupValidation.validate(setup), cloud = cloud,
    ) { ProfileContent.Empty(InitialSetupValidation.canonical(setup)) }

    /** Takes the ledger of the group of the device at [address] that shows [code]. */
    fun joinNetwork(name: String, colour: String, address: String, code: String, cloud: Boolean) = join(
        name, colour, code, if (address.isBlank()) "Device address is required" else null,
    ) { it(JoinSource.Network(normalizeSyncAddress(address), code), cloud) }

    /** The same for a device of the cloud account. */
    fun joinCloud(name: String, colour: String, code: String) = join(name, colour, code, null) { enter ->
        val account = account ?: throw SyncException(SyncErrorCode.CLOUD_STOPPED)
        account.lend { access -> enter(JoinSource.Cloud(access, code.filter { it.isLetterOrDigit() }.uppercase()), true) }
            ?: throw SyncException(SyncErrorCode.SIGNED_OUT)
    }

    private fun join(
        name: String,
        colour: String,
        code: String,
        problem: String?,
        enter: suspend (suspend (JoinSource, Boolean) -> LedgerProfile) -> LedgerProfile,
    ) {
        val found = nameProblem(name) ?: problem ?: if (code.none { it.isLetterOrDigit() }) "Pairing code is required" else null
        if (found != null) {
            mutableState.update { it.copy(error = found) }
            return
        }
        run("The profile could not be created") {
            val made = try {
                enter { source, cloud -> makeJoined(name.trim(), colour, source, cloud) }
            } catch (here: LedgerElsewhereException) {
                mutableState.update { state ->
                    state.copy(
                        elsewhere = host.state.value.profiles.find { it.id == here.profileId },
                        error = "The ledger of this group is already on this computer",
                    )
                }
                return@run
            } catch (refused: SyncException) {
                mutableState.update { it.copy(error = syncErrorText(refused.code)) }
                return@run
            }
            openNew(made)
        }
    }

    /** Opens the profile that is in the group already, out of the archive too. */
    fun openElsewhere() {
        val profile = state.value.elsewhere ?: return
        run("The profile could not be returned from the archive") {
            if (profile.isArchived) {
                withContext(dispatcher) { engine.restore(profile.id) }
                host.reload()
            }
            show(null)
            if (profile.id != host.state.value.current.id) host.switchTo(profile.id)
        }
    }

    override suspend fun restoreProfiles(ledgers: List<SavedLedger>): List<String> = ledgers.filter { saved ->
        val name = saved.name.trim().take(LedgerProfile.NAME_LIMIT)
        runCatching { makeJoined(name, freeColour(), JoinSource.Recovery(saved), cloud = true) }
            .also { host.reload() }
            .isFailure
    }.map { it.name }

    override suspend fun nameOpenProfile(name: String) {
        val open = host.state.value.current
        if (open.name.isNotEmpty()) return
        withContext(dispatcher) { engine.rename(open.id, name.trim().take(LedgerProfile.NAME_LIMIT)) }
        host.reload()
    }

    private suspend fun makeJoined(name: String, colour: String, source: JoinSource, cloud: Boolean): LedgerProfile = make {
        val joined = engine.join(name, colour, source, host.state.value.current.ledger, host.groups())
        joined.draft to ProfileStart(joined.groupKey, joined.ledger, cloud)
    }

    /**
     * [content] as typed; rates that turn out not to be needed are left out. [archiveOpen]: the
     * profile the wallets come from goes to the archive once the new one is open.
     */
    fun createCarried(
        name: String,
        colour: String,
        content: ProfileContent.Carried,
        archiveOpen: Boolean = false,
        cloud: Boolean = false,
    ) {
        val known = state.value
        val currencies = known.offers.orEmpty().filter { offer -> content.wallets.any { it.id == offer.id } }.map { it.currency }
        if (known.rates?.byCurrency == null && CurrencyValidation.isValidCurrencyCode(content.baseCurrency)) return // being read
        val needed = known.rates?.ask(currencies).orEmpty()
        val rates = content.rates.filter { it.currency in needed }
        val problem = when {
            !CurrencyValidation.isValidCurrencyCode(content.baseCurrency) -> "Currency code must contain 3 letters"
            content.wallets.isEmpty() -> "Choose at least one wallet"
            content.wallets.any { it.balance.isBlank() } -> "Enter the balance of every chosen wallet"
            !content.wallets.all { MoneyValidation.isNonNegativeMoneyAmount(it.balance) } -> "Enter a valid non-negative number"
            rates.size < needed.size || !rates.all { isRate(it.baseUnits) && isRate(it.currencyUnits) } ->
                "Rate must be a positive number"
            else -> null
        }
        create(name, colour, problem, archiveOpen, cloud) {
            ProfileContent.Carried(
                CurrencyValidation.normalizeCurrencyCode(content.baseCurrency),
                content.wallets.map { it.copy(balance = plain(it.balance)) },
                rates.map { it.copy(baseUnits = plain(it.baseUnits), currencyUnits = plain(it.currencyUnits)) },
                content.tags,
            )
        }
    }

    fun createFromBackup(name: String, colour: String, cloud: Boolean = false) {
        val backup = state.value.backup
        create(name, colour, if (backup?.rows == null) "Choose a backup first" else null, cloud = cloud) {
            ProfileContent.Backup(backup!!.path, backup.secret)
        }
    }

    private fun isRate(text: String) = MoneyValidation.parseFiniteDecimal(text).let { it != null && it > 0 }

    private fun plain(number: String) = MoneyValidation.normalizeDecimalText(number).removePrefix("+")

    /** Makes the profile, encrypted when the open one is, and opens it. */
    private fun create(
        name: String,
        colour: String,
        problem: String?,
        archiveOpen: Boolean = false,
        cloud: Boolean = false,
        content: () -> ProfileContent,
    ) {
        val found = nameProblem(name) ?: problem
        if (found != null) {
            mutableState.update { it.copy(error = found) }
            return
        }
        val request = NewProfile(name.trim(), colour, content())
        run("The profile could not be created") {
            val previous = host.state.value.current
            openNew(make { engine.draft(request, previous.ledger) to ProfileStart(cloud = cloud) })
            if (!archiveOpen) return@run
            host.idle()
            // Not when the new one did not open: the person is back in the old one and needs it.
            if (host.open != null && host.state.value.current.id != previous.id) {
                runCatching { putAway(previous) }.onFailure { _ ->
                    mutableState.update { it.copy(error = "The profile could not be moved to the archive") }
                }
            }
        }
    }

    private suspend fun openNew(made: LedgerProfile) {
        host.reload()
        mutableState.update { it.copy(dialog = null, backup = null) }
        host.switchTo(made.id)
    }

    /** Puts what [build] made in the list, encrypted when the open profile is. A failure leaves nothing. */
    private suspend fun make(build: suspend () -> Pair<ProfileDraft, ProfileStart>): LedgerProfile {
        val protection = host.open?.protection
        return withContext(dispatcher) {
            val (draft, start) = build()
            val keys = try {
                protection?.encryptLikeThis(draft.ledger)
            } catch (failure: Exception) {
                draft.discard()
                throw failure
            }
            val made = try {
                draft.finish()
            } catch (failure: Exception) {
                draft.discard()
                keys?.let { protection?.forgetNew(it) }
                throw failure
            }
            try {
                host.prepare(made, start)
            } catch (failure: Exception) {
                engine.delete(made.id)
                keys?.let { protection?.forgetNew(it) }
                throw failure
            }
            made
        }
    }

    fun edit(name: String, colour: String) {
        val profile = (state.value.dialog as? ProfileDialog.Edit)?.profile ?: return
        // The first profile may stay without a name of its own.
        val renamed = name.trim() != profile.name
        if (renamed) {
            nameProblem(name)?.let { problem ->
                mutableState.update { it.copy(error = problem) }
                return
            }
        }
        run("The profile could not be saved") {
            withContext(dispatcher) {
                if (renamed) engine.rename(profile.id, name.trim())
                if (colour != profile.colour) engine.setColour(profile.id, colour)
            }
            host.reload()
            mutableState.update { it.copy(dialog = null) }
        }
    }

    private fun nameProblem(name: String): String? = when {
        name.isBlank() -> "Enter a profile name"
        name.trim().length > LedgerProfile.NAME_LIMIT -> "The profile name must be 40 characters or fewer"
        else -> null
    }

    private fun run(failure: String, work: suspend () -> Unit) {
        if (state.value.busy) return
        mutableState.update { it.copy(busy = true, error = null, notice = null) }
        scope.launch {
            val failed = runCatching { work() }.isFailure
            mutableState.update { it.copy(busy = false, error = if (failed) failure else it.error) }
        }
    }
}
