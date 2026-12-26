package app.ledgera.bridge

import app.ledgera.engine.NewProfileDto
import app.ledgera.engine.ProfileDto
import app.ledgera.engine.profileClearDrafts
import app.ledgera.engine.profileDraft
import app.ledgera.engine.profileList
import app.ledgera.engine.profileOpened
import app.ledgera.engine.profileRename
import app.ledgera.engine.profileSetColour
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.NewProfile
import app.ledgera.profiles.ProfileDraft
import app.ledgera.profiles.ProfileEngine
import app.ledgera.profiles.ProfileList
import java.nio.file.Path

/** The list of profiles in the folder of the first ledger. Used before [RustEngineAdapter] exists. */
internal class RustProfiles(
    private val folder: Path,
    /** The id of this installation, which all its profiles share. */
    private val installId: () -> String?,
) : ProfileEngine {
    private val path: String by lazy {
        NativeLibraryLoader.ensureAvailable()
        folder.toString()
    }

    override fun list(): ProfileList = profileList(path).let { list ->
        ProfileList(list.profiles.filter { it.archivedAtS == null }.map { it.toModel() }, last = list.lastId)
    }

    /** What an update copies: every ledger, [first] before the others, and the list. */
    fun files(first: String): Pair<List<Path>, List<Path>> {
        val all = profileList(path).profiles.map { it.ledger }
        val ledgers = (listOf(first) + (all - first)).map { Path.of(it) }
        return ledgers to listOf(folder.resolve("profiles.json"))
    }

    override fun rename(id: String, name: String) = profileRename(path, id, name)
    override fun setColour(id: String, colour: String) = profileSetColour(path, id, colour)
    override fun opened(id: String) = profileOpened(path, id)
    override fun clearDrafts() = profileClearDrafts(path)

    override fun draft(profile: NewProfile, beside: String): ProfileDraft {
        val draft = profileDraft(
            path,
            NewProfileDto(
                name = profile.name,
                colour = profile.colour,
                baseCurrency = profile.setup.baseCurrency,
                walletName = profile.setup.walletName,
                initialBalance = profile.setup.initialBalance,
                beside = beside,
                installId = installId().orEmpty(),
            ),
        )
        return object : ProfileDraft {
            override val ledger = draft.ledger()
            override fun finish() = draft.finish().toModel().also { draft.close() }
            override fun discard() {
                draft.discard()
                draft.close()
            }
        }
    }

    private fun ProfileDto.toModel() = LedgerProfile(id, name, colour, ledger)
}
