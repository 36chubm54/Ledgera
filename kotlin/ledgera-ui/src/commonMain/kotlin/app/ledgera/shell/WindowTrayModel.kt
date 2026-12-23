package app.ledgera.shell

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What the close button does on this device. Not synced. */
interface TraySettingsStore {
    /** The close button hides the window to the tray instead of quitting. Off by default. */
    fun hideOnClose(): Boolean
    fun setHideOnClose(enabled: Boolean)

    /** The first close asked the user already. */
    fun closeAsked(): Boolean
    fun setCloseAsked()
}

enum class CloseQuestion {
    /** The first close: keep running in the tray, or quit? */
    HideOrExit,

    /** "Exit" in the tray menu while a form is open. */
    UnsavedInput,
}

/** What a tray menu item asks the main window to open. */
enum class TrayCommand { AddExpense, AddIncome }

data class WindowTrayState(
    /** False on desktops without a tray: the close button quits there. */
    val available: Boolean,
    val hideOnClose: Boolean,
    val hidden: Boolean = false,
    val question: CloseQuestion? = null,
    val command: TrayCommand? = null,
    /** Grows whenever the window has to come to the front. */
    val shownVersion: Long = 0,
    val exiting: Boolean = false,
) {
    /** The icon stands in the tray only while the close button leads there. */
    val iconVisible: Boolean get() = available && hideOnClose
}

/**
 * Whether the main window is on screen, in the tray or closing. The desktop entry point
 * shows the window and the tray icon by this state; the shell asks the questions.
 */
class WindowTrayModel(private val store: TraySettingsStore, available: Boolean) {
    private val mutableState = MutableStateFlow(
        WindowTrayState(available = available, hideOnClose = available && store.hideOnClose()),
    )
    val state: StateFlow<WindowTrayState> = mutableState.asStateFlow()

    /** Reported by the shell: a form with input the user has not saved is open. */
    var unsavedInput: Boolean = false

    /** The close button. [canHide] is false while there is no ledger on screen to come back to. */
    fun requestClose(canHide: Boolean) {
        val current = mutableState.value
        mutableState.value = when {
            !current.available || !canHide -> current.copy(exiting = true)
            current.hideOnClose -> current.copy(hidden = true)
            !store.closeAsked() -> current.copy(question = CloseQuestion.HideOrExit)
            else -> current.copy(exiting = true)
        }
    }

    /** The answer to the first close; it is remembered and can be changed in Settings. */
    fun answerFirstClose(hide: Boolean) {
        setHideOnClose(hide)
        val current = mutableState.value.copy(question = null)
        mutableState.value = if (hide) current.copy(hidden = true) else current.copy(exiting = true)
    }

    fun setHideOnClose(enabled: Boolean) {
        store.setHideOnClose(enabled)
        store.setCloseAsked()
        mutableState.value = mutableState.value.copy(hideOnClose = enabled)
    }

    /** "Exit" in the tray menu: asks only when there is something to lose. */
    fun requestExit() {
        if (unsavedInput) {
            show()
            mutableState.value = mutableState.value.copy(question = CloseQuestion.UnsavedInput)
        } else {
            confirmExit()
        }
    }

    fun confirmExit() {
        mutableState.value = mutableState.value.copy(question = null, exiting = true)
    }

    /** The app could not close after all (an update did not begin): the window stays. */
    fun cancelExit() {
        mutableState.value = mutableState.value.copy(exiting = false)
        show()
    }

    /** Leaves the window as it is; an unanswered first close asks again next time. */
    fun dismissQuestion() {
        mutableState.value = mutableState.value.copy(question = null)
    }

    /** Brings the window back from the tray, or to the front. */
    fun show(command: TrayCommand? = null) {
        val current = mutableState.value
        mutableState.value = current.copy(
            hidden = false,
            command = command ?: current.command,
            shownVersion = current.shownVersion + 1,
        )
    }

    fun commandHandled() {
        mutableState.value = mutableState.value.copy(command = null)
    }

    /** The desktop refused the icon: a hidden window could not be reached any more. */
    fun trayUnavailable() {
        val wasHidden = mutableState.value.hidden
        mutableState.value = mutableState.value.copy(available = false, hidden = false)
        if (wasHidden) show()
    }
}
