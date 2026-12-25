package app.ledgera.shell

import app.ledgera.bridge.RuntimeEngine
import app.ledgera.settings.SettingsPage
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class AppShellUiState(
    val selectedSection: DesktopSection = DesktopSection.Operations,
    val sections: List<DesktopSection> = DesktopSection.entries,
    /** Tabs visited before and after the selected one, nearest last. They live until the app exits. */
    val backStack: List<DesktopSection> = emptyList(),
    val forwardStack: List<DesktopSection> = emptyList(),
    /** The page the Settings tab shows; kept until the app exits and not part of the tab history. */
    val settingsPage: SettingsPage = SettingsPage.General,
    val engineMessage: String = "Checking engine",
    val error: String? = null,
) {
    val canGoBack: Boolean get() = backStack.isNotEmpty()
    val canGoForward: Boolean get() = forwardStack.isNotEmpty()
}

/** Oldest entries are dropped beyond this, so a long session does not grow the history forever. */
internal const val MAX_TAB_HISTORY = 50

class AppShellViewModel(
    private val engine: RuntimeEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
) {
    private val mutableState = MutableStateFlow(AppShellUiState())
    val state: StateFlow<AppShellUiState> = mutableState.asStateFlow()

    fun select(section: DesktopSection) {
        mutableState.update { current ->
            if (current.selectedSection == section) return@update current
            current.copy(
                selectedSection = section,
                backStack = (current.backStack + current.selectedSection).takeLast(MAX_TAB_HISTORY),
                forwardStack = emptyList(),
            )
        }
    }

    fun selectSettingsPage(page: SettingsPage) {
        mutableState.update { it.copy(settingsPage = page) }
    }

    /** Returns to the tab opened before this one; does nothing at the start of the history. */
    fun goBack() {
        mutableState.update { current ->
            val previous = current.backStack.lastOrNull() ?: return@update current
            current.copy(
                selectedSection = previous,
                backStack = current.backStack.dropLast(1),
                forwardStack = current.forwardStack + current.selectedSection,
            )
        }
    }

    /** Undoes [goBack]; does nothing when no tab was left by going back. */
    fun goForward() {
        mutableState.update { current ->
            val next = current.forwardStack.lastOrNull() ?: return@update current
            current.copy(
                selectedSection = next,
                backStack = current.backStack + current.selectedSection,
                forwardStack = current.forwardStack.dropLast(1),
            )
        }
    }

    fun refreshStatus() {
        scope.launch {
            runCatching { engine.status() }
                .onSuccess { status ->
                    mutableState.update {
                        it.copy(
                            engineMessage = status.message.ifBlank { status.dbPath },
                            error = if (status.ok) null else status.message,
                        )
                    }
                }
                .onFailure { error ->
                    mutableState.update {
                        it.copy(
                            engineMessage = "Engine unavailable",
                            error = error.message ?: error::class.simpleName ?: "Unknown error",
                        )
                    }
                }
        }
    }
}
