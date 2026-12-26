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
    val sections: List<DesktopSection> = DesktopSection.entries,
    /** The page the Settings tab shows; kept until the app exits and not part of the tab history. */
    val settingsPage: SettingsPage = SettingsPage.General,
    val engineMessage: String = "Checking engine",
    val error: String? = null,
)

class AppShellViewModel(
    private val engine: RuntimeEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
) {
    private val mutableState = MutableStateFlow(AppShellUiState())
    val state: StateFlow<AppShellUiState> = mutableState.asStateFlow()

    fun selectSettingsPage(page: SettingsPage) {
        mutableState.update { it.copy(settingsPage = page) }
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
