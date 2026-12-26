package app.ledgera.profiles

import app.ledgera.settings.InitialSetupInput
import app.ledgera.settings.InitialSetupValidation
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

    /** A form has input that opening [profile] would lose. */
    data class UnsavedInput(val profile: LedgerProfile) : ProfileDialog
}

data class ProfilesUiState(
    val dialog: ProfileDialog? = null,
    val busy: Boolean = false,
    /** A catalog text. */
    val error: String? = null,
)

/** The profile menu, the card in Settings and their dialogs. Outlives the open ledger, like [host]. */
class ProfilesViewModel(
    val host: LedgerHost,
    private val engine: ProfileEngine,
    private val scope: CoroutineScope,
    private val dispatcher: CoroutineDispatcher,
) {
    private val mutableState = MutableStateFlow(ProfilesUiState())
    val state: StateFlow<ProfilesUiState> = mutableState.asStateFlow()

    fun showNew() = show(ProfileDialog.New)
    fun showEdit(profile: LedgerProfile) = show(ProfileDialog.Edit(profile))

    fun closeDialog() {
        if (!state.value.busy) show(null)
    }

    private fun show(dialog: ProfileDialog?) = mutableState.update { it.copy(dialog = dialog, error = null) }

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

    /** Makes an empty profile, encrypted when the open one is, and opens it. */
    fun create(name: String, colour: String, setup: InitialSetupInput) {
        val problem = nameProblem(name) ?: InitialSetupValidation.validate(setup)
        if (problem != null) {
            mutableState.update { it.copy(error = problem) }
            return
        }
        val request = NewProfile(name.trim(), colour, InitialSetupValidation.canonical(setup))
        run("The profile could not be created") {
            val beside = host.state.value.current.ledger
            val protection = host.open?.protection
            val made = withContext(dispatcher) {
                val draft = engine.draft(request, beside)
                val keys = try {
                    protection?.encryptLikeThis(draft.ledger)
                } catch (failure: Exception) {
                    draft.discard()
                    throw failure
                }
                try {
                    draft.finish()
                } catch (failure: Exception) {
                    draft.discard()
                    keys?.let { protection?.forgetNew(it) }
                    throw failure
                }
            }
            host.reload()
            mutableState.update { it.copy(dialog = null) }
            host.switchTo(made.id)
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
        mutableState.update { it.copy(busy = true, error = null) }
        scope.launch {
            val failed = runCatching { work() }.isFailure
            mutableState.update { it.copy(busy = false, error = if (failed) failure else null) }
        }
    }
}
