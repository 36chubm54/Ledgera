package app.ledgera.bridge

import app.ledgera.engine.CarriedRateDto
import app.ledgera.engine.CarriedWalletDto
import app.ledgera.engine.JoinSource as NativeJoinSource
import app.ledgera.engine.JoinedProfileDto
import app.ledgera.engine.NewProfileContent
import app.ledgera.engine.NewProfileDto
import app.ledgera.engine.ProfileDraft as NativeProfileDraft
import app.ledgera.engine.ProfileDto
import app.ledgera.engine.ProfileJoinException
import app.ledgera.engine.profileArchive
import app.ledgera.engine.profileCheckBackup
import app.ledgera.engine.profileClearDrafts
import app.ledgera.engine.profileDelete
import app.ledgera.engine.profileDraft
import app.ledgera.engine.profileDraftJoin
import app.ledgera.engine.profileList
import app.ledgera.engine.profileMissingRates
import app.ledgera.engine.profileOpened
import app.ledgera.engine.profileRename
import app.ledgera.engine.profileRestore
import app.ledgera.engine.profileSetColour
import app.ledgera.engine.profileWalletOffers
import app.ledgera.model.Money
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SyncException
import app.ledgera.profiles.JoinSource
import app.ledgera.profiles.JoinedDraft
import app.ledgera.profiles.LedgerElsewhereException
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.NewProfile
import app.ledgera.profiles.ProfileContent
import app.ledgera.profiles.ProfileDraft
import app.ledgera.profiles.ProfileEngine
import app.ledgera.profiles.ProfileList
import app.ledgera.profiles.WalletOffer
import java.nio.file.Path

/** The list of profiles in the folder of the first ledger. Used before [RustEngineAdapter] exists. */
internal class RustProfiles(
    private val folder: Path,
    /** The id of this installation, which all its profiles share. */
    private val installId: () -> String?,
    /** The name other devices see. */
    private val deviceName: () -> String = { "Ledgera" },
    /** Where the first ledger is when it does not have the name the engine expects in [folder]. */
    private val firstLedger: String? = null,
) : ProfileEngine {
    private val path: String by lazy {
        NativeLibraryLoader.ensureAvailable()
        folder.toString()
    }

    override fun list(): ProfileList = profileList(path).let { list ->
        ProfileList(list.profiles.map { it.toModel() }, last = list.lastId)
    }

    /** What an update copies: every ledger, [first] before the others, and the list. */
    fun files(first: String): Pair<List<Path>, List<Path>> {
        val all = profileList(path).profiles.map { it.ledger }
        val ledgers = (listOf(first) + (all - first)).map { Path.of(it) }
        return ledgers to listOf(folder.resolve("profiles.json"))
    }

    override fun rename(id: String, name: String) = profileRename(path, id, name)
    override fun setColour(id: String, colour: String) = profileSetColour(path, id, colour)
    override fun archive(id: String, at: Long) = profileArchive(path, id, at)
    override fun restore(id: String) = profileRestore(path, id)
    override fun delete(id: String) = profileDelete(path, id)
    override fun opened(id: String) = profileOpened(path, id)
    override fun clearDrafts() = profileClearDrafts(path)

    override fun walletOffers(ledger: String): List<WalletOffer> = profileWalletOffers(ledger).map { offer ->
        WalletOffer(
            offer.id, offer.name, offer.currency, offer.balanceMinor?.let { Money(it, offer.currency) }, offer.approximate,
        )
    }

    override fun missingRates(ledger: String, baseCurrency: String): Map<String, String> =
        profileMissingRates(ledger, baseCurrency).associate { it.currency to it.ask }

    override fun checkBackup(beside: String, path: String, secret: String?): Long =
        withBackupSecret { profileCheckBackup(beside, path, secret) }

    override fun draft(profile: NewProfile, beside: String): ProfileDraft {
        val draft = profileDraft(
            path,
            NewProfileDto(
                name = profile.name,
                colour = profile.colour,
                content = profile.content.toNative(),
                beside = beside,
                installId = installId().orEmpty(),
            ),
        )
        return draft.toModel()
    }

    override fun join(
        name: String,
        colour: String,
        source: JoinSource,
        beside: String,
        others: List<ProfileGroup>,
    ): JoinedDraft {
        val request = JoinedProfileDto(
            name = name,
            colour = colour,
            beside = beside,
            installId = installId().orEmpty(),
            deviceName = deviceName(),
            source = when (source) {
                is JoinSource.Network -> NativeJoinSource.Network(source.address, source.code)
                is JoinSource.Cloud -> NativeJoinSource.Cloud(source.access.server, source.access.token, source.code)
                is JoinSource.Recovery -> NativeJoinSource.Recovery(source.saved.toNative())
            },
            others = others.map { it.toNative() },
        )
        val joined = try {
            profileDraftJoin(path, request)
        } catch (refused: ProfileJoinException.Sync) {
            throw SyncException(refused.code.toModel())
        } catch (here: ProfileJoinException.AlreadyHere) {
            throw LedgerElsewhereException(here.profileId)
        }
        return JoinedDraft(joined.draft.toModel(), joined.groupKey, joined.ledger)
    }

    private fun NativeProfileDraft.toModel(): ProfileDraft {
        val draft = this
        return object : ProfileDraft {
            override val ledger = draft.ledger()
            override fun finish() = draft.finish().toModel().also { draft.close() }
            override fun discard() {
                draft.discard()
                draft.close()
            }
        }
    }

    private fun ProfileContent.toNative(): NewProfileContent = when (this) {
        is ProfileContent.Empty -> NewProfileContent.Empty(setup.baseCurrency, setup.walletName, setup.initialBalance)
        is ProfileContent.Carried -> NewProfileContent.CarryOver(
            baseCurrency,
            wallets.map { CarriedWalletDto(it.id, it.balance) },
            rates.map { CarriedRateDto(it.currency, it.baseUnits, it.currencyUnits) },
            tags,
        )
        is ProfileContent.Backup -> NewProfileContent.Backup(path, secret)
    }

    private fun ProfileDto.toModel() = LedgerProfile(
        id, name, colour, firstLedger.takeIf { id == LedgerProfile.FIRST_ID } ?: ledger, archivedAtS,
    )
}
