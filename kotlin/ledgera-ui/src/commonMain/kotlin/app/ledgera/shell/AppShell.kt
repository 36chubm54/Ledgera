package app.ledgera.shell

import app.ledgera.ui.LocalTouchHints
import androidx.compose.runtime.CompositionLocalProvider
import app.ledgera.localization.LText
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.profiles.ArchiveStrip
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraMotion

import app.ledgera.ui.shrinkToFit
import app.ledgera.ui.PhonePage
import app.ledgera.ui.LocalPhonePage
import app.ledgera.ui.CreateButtonSize
import app.ledgera.ui.LocalViewOnly
import kotlinx.coroutines.launch
import androidx.compose.ui.semantics.Role
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.foundation.clickable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.ledgera.debts.DebtsScreen
import app.ledgera.debts.DebtsViewModel
import app.ledgera.distribution.DistributionScreen
import app.ledgera.distribution.DistributionViewModel
import app.ledgera.distribution.DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.dashboard.DashboardScreen
import app.ledgera.dashboard.DashboardViewModel
import app.ledgera.analytics.AnalyticsScreen
import app.ledgera.analytics.AnalyticsViewModel
import app.ledgera.budget.BudgetScreen
import app.ledgera.budget.BudgetViewModel
import app.ledgera.mandatory.MandatoryFileActions
import app.ledgera.mandatory.MandatoryScreen
import app.ledgera.mandatory.MandatoryViewModel
import app.ledgera.mandatory.NoMandatoryFileActions
import app.ledgera.mandatory.PendingPaymentsDialog
import app.ledgera.settings.IncomingAskDialog
import app.ledgera.operations.OperationsScreen
import app.ledgera.operations.OperationsFileActions
import app.ledgera.operations.NoOperationsFileActions
import app.ledgera.operations.OperationsViewModel
import app.ledgera.profiles.ProfileDialogs
import app.ledgera.profiles.ProfileMenu
import app.ledgera.profiles.ProfilesViewModel
import app.ledgera.reports.ReportsScreen
import app.ledgera.reports.ReportsViewModel
import app.ledgera.reports.ReportsFileActions
import app.ledgera.reports.NoReportsFileActions
import app.ledgera.settings.SettingsScreen
import app.ledgera.model.AppBuild
import app.ledgera.settings.SettingsPage
import app.ledgera.settings.SettingsPageScroll
import app.ledgera.settings.rememberSettingsPageScroll
import app.ledgera.settings.BackgroundWork
import app.ledgera.settings.SettingsFileActions
import app.ledgera.settings.NoSettingsFileActions
import app.ledgera.settings.ImportantUpdateDialog
import app.ledgera.settings.SettingsViewModel
import app.ledgera.settings.UpdateViewModel
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.RegionOption
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.ThemeMode
import app.ledgera.theme.reportPdfPalette
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.ui.ErrorDetailsHost
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.ShortcutContext
import app.ledgera.shortcuts.ShortcutDispatcher
import app.ledgera.shortcuts.ShortcutId
import app.ledgera.shortcuts.ShortcutRuntime
import app.ledgera.shortcuts.ShortcutStroke
import app.ledgera.shortcuts.ShortcutTraceEntry
import app.ledgera.shortcuts.ShortcutTraceSink
import app.ledgera.shortcuts.helpShortcutContext
import app.ledgera.shortcuts.shouldRestoreShellFocus
import app.ledgera.shortcuts.toShortcutStroke
import app.ledgera.shortcuts.rememberShortcutController
import app.ledgera.shortcuts.ShortcutHelpDialog
import app.ledgera.ui.ToastHost
import app.ledgera.resources.Res
import app.ledgera.resources.ic_analytics
import app.ledgera.resources.ic_analytics_selected
import app.ledgera.resources.ic_budget
import app.ledgera.resources.ic_budget_selected
import app.ledgera.resources.ic_dashboard
import app.ledgera.resources.ic_dashboard_selected
import app.ledgera.resources.ic_debts
import app.ledgera.resources.ic_debts_selected
import app.ledgera.resources.ic_distribution
import app.ledgera.resources.ic_distribution_selected
import app.ledgera.resources.ic_mandatory
import app.ledgera.resources.ic_mandatory_selected
import app.ledgera.resources.ic_operations
import app.ledgera.resources.ic_operations_selected
import app.ledgera.resources.ic_reports
import app.ledgera.resources.ic_reports_selected
import app.ledgera.resources.ic_settings
import app.ledgera.resources.ic_settings_selected
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource

@Composable
fun AppShell(
    ledger: OpenLedger,
    appearance: AppearanceSettings = AppearanceSettings(),
    onAppearanceChange: (AppearanceSettings) -> Unit = {},
    distributionReserveDays: Int = DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
    onDistributionReserveDaysChange: (Int) -> Unit = {},
    regionOptions: List<RegionOption> = emptyList(),
    onLanguageChange: (AppLanguage) -> Unit = {},
    onRegionChange: (String) -> Unit = {},
    modifier: Modifier = Modifier,
    operationsFileActions: OperationsFileActions = NoOperationsFileActions,
    mandatoryFileActions: MandatoryFileActions = NoMandatoryFileActions,
    reportsFileActions: ReportsFileActions = NoReportsFileActions,
    settingsFileActions: SettingsFileActions = NoSettingsFileActions,
    shortcutTrace: ShortcutTraceSink = {},
    shortcutRuntime: ShortcutRuntime? = null,
    trayModel: WindowTrayModel? = null,
    updateViewModel: UpdateViewModel? = null,
    startupNotice: String? = null,
    onStartupNoticeShown: () -> Unit = {},
    /** Null for a ledger outside the list of profiles. */
    profiles: ProfilesViewModel? = null,
    /** Offered as the base currency of a new profile. */
    suggestedCurrency: String? = null,
    sectionBar: SectionBar = SectionBar.Side,
    /** The running version, where no [updateViewModel] knows it. */
    appBuild: AppBuild? = null,
    /** Nobody sees the app now, so nothing opens by itself. Null where the tray knows it. */
    outOfSight: (() -> Boolean)? = null,
    backgroundWork: BackgroundWork? = null,
) {
    val viewModel = ledger.shell
    val operationsViewModel = ledger.operations
    val debtsViewModel = ledger.debts
    val mandatoryViewModel = ledger.mandatory
    val settingsViewModel = ledger.settings
    val reportsViewModel = ledger.reports
    val budgetViewModel = ledger.budget
    val analyticsViewModel = ledger.analytics
    val distributionViewModel = ledger.distribution
    val dashboardViewModel = ledger.dashboard
    val syncViewModel = ledger.sync
    val setupPending by ledger.setupPending.collectAsState()
    val accountViewModel = ledger.account
    val state by viewModel.state.collectAsState()
    val navigation = ledger.navigation
    val navigationState by navigation.state.collectAsState()
    val selectedSection = navigationState.section
    val currentLanguage = LocalAppLocalization.current.language
    val reportLanguage = currentLanguage.code
    val reportRegion = LocalAppLocalization.current.region
    val reportPdfPalette = remember(appearance.themeId) { appearance.theme.reportPdfPalette() }
    val shortcutDispatcher = remember { ShortcutDispatcher() }
    val registry = shortcutDispatcher.registry
    val shortcutController = rememberShortcutController()
    val shortcutFeedback by shortcutController.shortcutFeedback
    val shellFocusRequester = remember { FocusRequester() }
    var showShortcutHelp by remember { mutableStateOf(false) }
    val settingsPageScroll = rememberSettingsPageScroll()
    val analyticsScrollState = rememberScrollState()
    val dashboardScrollState = rememberScrollState()
    val reportsScrollState = rememberScrollState()
    val distributionScrollState = rememberScrollState()
    val navigationScrollState = rememberScrollState()
    // What a section keeps on its screen (a scroll, an open list of filters) waits here for its return.
    val sectionStates = rememberSaveableStateHolder()
    val operationsState by operationsViewModel.state.collectAsState()
    val debtsState by debtsViewModel.state.collectAsState()
    val mandatoryState by mandatoryViewModel.state.collectAsState()
    val pendingPayments = mandatoryViewModel.pendingPayments
    val pendingState by pendingPayments.state.collectAsState()
    val settingsState by settingsViewModel.state.collectAsState()
    val reportsState by reportsViewModel.state.collectAsState()
    val budgetState by budgetViewModel.state.collectAsState()
    val analyticsState by analyticsViewModel.state.collectAsState()
    val distributionState by distributionViewModel.state.collectAsState()
    val dashboardState by dashboardViewModel.state.collectAsState()
    val activity by ledger.activity.collectAsState()
    val shellModalOpen = shortcutController.isModalOpen || showShortcutHelp || pendingState.open ||
        activity != LedgerActivity.Open
    LaunchedEffect(Unit) {
        viewModel.refreshStatus()
    }
    val trayState = trayModel?.state?.collectAsState()?.value
    val updateState = updateViewModel?.state?.collectAsState()?.value
    // Restarting closes the app the same way as "Exit" in the tray menu: a form with input asks first.
    val installUpdate: () -> Unit = { trayModel?.let { updateViewModel?.requestInstall(it::requestExit) } }
    if (updateViewModel != null && trayState != null) UpdateDeclinedEffect(updateViewModel, trayState)
    LaunchedEffect(pendingPayments, shellModalOpen, trayState?.shownVersion) {
        if (ledger.viewOnly) return@LaunchedEffect
        // The first screen comes first. After that a new day is noticed within a minute,
        // also when it began while the computer slept, and right after a dialog closes.
        operationsViewModel.state.first { !it.loading }
        // Let a form asked for from the tray open first: the list must not cover it.
        delay(PENDING_PAYMENTS_SETTLE_MILLIS)
        while (true) {
            // Hidden windows do not recompose, so the state is asked for directly.
            val hidden = outOfSight?.invoke() ?: (trayModel?.state?.value?.hidden == true)
            if (!hidden) pendingPayments.check(canOpen = !shellModalOpen)
            delay(PENDING_PAYMENTS_CHECK_MILLIS)
        }
    }
    LaunchedEffect(selectedSection) {
        viewModel.rememberMoreSection(selectedSection)
        shortcutController.clearPending()
        shortcutController.focusTracker.clearAll()
        if (!shellModalOpen) {
            androidx.compose.runtime.withFrameNanos { }
            runCatching { shellFocusRequester.requestFocus() }
        }
    }
    LaunchedEffect(trayState?.command, selectedSection) {
        // Runs after the effect above, which drops queued commands when the tab changes.
        val command = trayState?.command ?: return@LaunchedEffect
        when {
            // A form left open keeps its input; the window just comes back with it.
            shellModalOpen -> trayModel.commandHandled()
            selectedSection != DesktopSection.Operations -> navigation.open(DesktopSection.Operations)
            else -> {
                trayModel.commandHandled()
                shortcutController.request(
                    when (command) {
                        TrayCommand.AddExpense -> ShortcutCommand.OperationExpense
                        TrayCommand.AddIncome -> ShortcutCommand.OperationIncome
                    },
                )
            }
        }
    }
    val windowInfo = LocalWindowInfo.current
    LaunchedEffect(windowInfo.isWindowFocused) {
        if (!windowInfo.isWindowFocused) {
            shortcutController.clearPending()
            // Do not clear focus owners here. The OS deactivation does not move Compose focus, so
            // clearing them would make the next keypress look idle and leak destructive shortcuts
            // into a still-focused text/date field. Owners are cleared when their composable leaves.
        } else if (shouldRestoreShellFocus(
                isWindowFocused = true,
                modalOpen = shellModalOpen,
                inputKind = shortcutController.focusTracker.inputKind,
            )
        ) {
            androidx.compose.runtime.withFrameNanos { }
            runCatching { shellFocusRequester.requestFocus() }
        }
    }
    LaunchedEffect(shortcutFeedback) {
        if (shortcutFeedback != null && !shortcutController.isModalOpen && !showShortcutHelp) {
            androidx.compose.runtime.withFrameNanos { }
            runCatching { shellFocusRequester.requestFocus() }
        }
    }
    LaunchedEffect(shortcutController.isModalOpen, showShortcutHelp, pendingState.open) {
        if (!shortcutController.isModalOpen && !showShortcutHelp && !pendingState.open) {
            androidx.compose.runtime.withFrameNanos { }
            runCatching { shellFocusRequester.requestFocus() }
        }
    }

    fun shortcutContext(): ShortcutContext = ShortcutContext(
        section = selectedSection,
        modalOpen = shortcutController.isModalOpen || showShortcutHelp || pendingState.open,
        inputKind = shortcutController.focusTracker.inputKind,
        activeScope = if (shortcutController.isModalOpen || showShortcutHelp || pendingState.open) {
            app.ledgera.shortcuts.ShortcutScope.DIALOG
        } else {
            app.ledgera.shortcuts.ShortcutScope.TAB
        },
    )

    fun dispatchShortcut(stroke: ShortcutStroke, rawKey: String? = null): Boolean =
        shortcutDispatcher.dispatch(
            stroke = stroke,
            context = shortcutContext(),
            rawKey = rawKey,
            trace = shortcutTrace,
            onFailure = shortcutController::recoverFromFailure,
        ) { binding, resolvedStroke ->
            if (ledger.viewOnly && binding.id.changesLedger) true else when (binding.id) {
                ShortcutId.HELP -> {
                    if (!showShortcutHelp) showShortcutHelp = true
                    true
                }
                ShortcutId.REFRESH_ALL -> {
                    ledger.refreshAll()
                    true
                }
                ShortcutId.CYCLE_THEME -> {
                    val modes = ThemeMode.entries
                    val next = modes[(modes.indexOf(appearance.mode) + 1) % modes.size]
                    onAppearanceChange(appearance.copy(mode = next))
                    true
                }
                ShortcutId.CYCLE_LANGUAGE -> {
                    onLanguageChange(currentLanguage.next())
                    true
                }
                ShortcutId.SWITCH_TAB -> {
                    val section = when (resolvedStroke.key) {
                        app.ledgera.shortcuts.ShortcutKey.DIGIT1 -> DesktopSection.Operations
                        app.ledgera.shortcuts.ShortcutKey.DIGIT2 -> DesktopSection.Reports
                        app.ledgera.shortcuts.ShortcutKey.DIGIT3 -> DesktopSection.Analytics
                        app.ledgera.shortcuts.ShortcutKey.DIGIT4 -> DesktopSection.Dashboard
                        app.ledgera.shortcuts.ShortcutKey.DIGIT5 -> DesktopSection.Budget
                        app.ledgera.shortcuts.ShortcutKey.DIGIT6 -> DesktopSection.Debts
                        app.ledgera.shortcuts.ShortcutKey.DIGIT7 -> DesktopSection.Distribution
                        app.ledgera.shortcuts.ShortcutKey.DIGIT8 -> DesktopSection.Mandatory
                        app.ledgera.shortcuts.ShortcutKey.DIGIT9 -> DesktopSection.Settings
                        else -> null
                    }
                    section?.let(navigation::open)
                    section != null
                }
                // The ends of the history are a no-op, not a failure: no recovery toast.
                ShortcutId.GO_BACK -> {
                    navigation.goBack()
                    true
                }
                ShortcutId.GO_FORWARD -> {
                    navigation.goForward()
                    true
                }
                ShortcutId.OPERATION_INCOME -> {
                    shortcutController.request(ShortcutCommand.OperationIncome)
                    true
                }
                ShortcutId.OPERATION_EXPENSE -> {
                    shortcutController.request(ShortcutCommand.OperationExpense)
                    true
                }
                ShortcutId.OPERATION_TRANSFER -> {
                    shortcutController.request(ShortcutCommand.OperationTransfer)
                    true
                }
                ShortcutId.OPERATION_FIRST -> {
                    operationsViewModel.selectFirst()
                    true
                }
                ShortcutId.OPERATION_LAST -> {
                    operationsViewModel.selectLast()
                    true
                }
                ShortcutId.OPERATION_DELETE -> {
                    shortcutController.request(ShortcutCommand.OperationDelete)
                    true
                }
                ShortcutId.OPERATION_DELETE_ALL -> {
                    shortcutController.request(ShortcutCommand.OperationDeleteAll)
                    true
                }
                ShortcutId.OPERATION_EDIT -> {
                    shortcutController.request(ShortcutCommand.OperationEdit)
                    true
                }
                ShortcutId.REPORT_GENERATE -> {
                    reportsViewModel.generate()
                    true
                }
                ShortcutId.REPORT_EXPORT_CSV -> {
                    reportsViewModel.export("csv", reportsFileActions, reportLanguage, reportRegion)
                    true
                }
                ShortcutId.REPORT_EXPORT_XLSX -> {
                    reportsViewModel.export("xlsx", reportsFileActions, reportLanguage, reportRegion)
                    true
                }
                ShortcutId.REPORT_EXPORT_PDF -> {
                    reportsViewModel.export("pdf", reportsFileActions, reportLanguage, reportRegion, reportPdfPalette)
                    true
                }
                ShortcutId.ANALYTICS_REFRESH -> {
                    analyticsViewModel.generate()
                    true
                }
                ShortcutId.ANALYTICS_TAG_MODE -> {
                    analyticsViewModel.updateTagMode(if (analyticsState.tagMode == "or") "and" else "or")
                    analyticsViewModel.generate()
                    true
                }
                ShortcutId.DASHBOARD_CREATE -> {
                    shortcutController.request(ShortcutCommand.DashboardCreate)
                    true
                }
                ShortcutId.DASHBOARD_EDIT -> {
                    shortcutController.request(ShortcutCommand.DashboardEdit)
                    true
                }
                ShortcutId.DASHBOARD_DELETE -> {
                    shortcutController.request(ShortcutCommand.DashboardDelete)
                    true
                }
                ShortcutId.BUDGET_CREATE -> {
                    shortcutController.request(ShortcutCommand.BudgetCreate)
                    true
                }
                ShortcutId.BUDGET_EDIT -> {
                    shortcutController.request(ShortcutCommand.BudgetEdit)
                    true
                }
                ShortcutId.BUDGET_DELETE -> {
                    shortcutController.request(ShortcutCommand.BudgetDelete)
                    true
                }
                ShortcutId.BUDGET_PREVIOUS -> {
                    budgetViewModel.selectPrevious()
                    true
                }
                ShortcutId.BUDGET_NEXT -> {
                    budgetViewModel.selectNext()
                    true
                }
                ShortcutId.MANDATORY_CREATE -> {
                    shortcutController.request(ShortcutCommand.MandatoryCreate)
                    true
                }
                ShortcutId.MANDATORY_EDIT -> {
                    shortcutController.request(ShortcutCommand.MandatoryEdit)
                    true
                }
                ShortcutId.MANDATORY_DELETE -> {
                    shortcutController.request(ShortcutCommand.MandatoryDelete)
                    true
                }
                ShortcutId.MANDATORY_ADD_TO_RECORDS -> {
                    shortcutController.request(ShortcutCommand.MandatoryAddToRecords)
                    true
                }
                ShortcutId.DEBT_CREATE -> {
                    shortcutController.request(ShortcutCommand.DebtCreate)
                    true
                }
                ShortcutId.DEBT_PAY -> {
                    shortcutController.request(ShortcutCommand.DebtPay)
                    true
                }
                ShortcutId.DEBT_WRITE_OFF -> {
                    shortcutController.request(ShortcutCommand.DebtWriteOff)
                    true
                }
                ShortcutId.DEBT_DELETE -> {
                    shortcutController.request(ShortcutCommand.DebtDelete)
                    true
                }
                ShortcutId.DISTRIBUTION_CREATE -> {
                    shortcutController.request(ShortcutCommand.DistributionCreate)
                    true
                }
                ShortcutId.DISTRIBUTION_EDIT -> {
                    shortcutController.request(ShortcutCommand.DistributionEdit)
                    true
                }
                ShortcutId.DISTRIBUTION_DELETE -> {
                    shortcutController.request(ShortcutCommand.DistributionDelete)
                    true
                }
                // An empty tree is a no-op, not a failure: reporting it would raise a recovery toast.
                ShortcutId.DISTRIBUTION_PREVIOUS -> {
                    distributionViewModel.selectPrevious()
                    true
                }
                ShortcutId.DISTRIBUTION_NEXT -> {
                    distributionViewModel.selectNext()
                    true
                }
            }
        }

    val currentPreviewKeyHandler by rememberUpdatedState<(KeyEvent) -> Boolean> { event ->
        if (event.type != KeyEventType.KeyDown) {
            false
        } else {
            val context = shortcutContext()
            val stroke = event.toShortcutStroke()
            if (stroke == null) {
                shortcutDispatcher.traceUnmapped(event.key.toString(), context, shortcutTrace)
                false
            } else {
                var modalHandled = false
                var modalFailure: String? = null
                if (context.modalOpen) {
                    try {
                        modalHandled = shortcutController.handleModalKey(
                            stroke = stroke,
                            inputKind = context.inputKind,
                            hasOpenOverlay = shortcutController.focusTracker.hasOpenOverlay,
                        )
                    } catch (error: Throwable) {
                        val failure = "${error::class.simpleName ?: "Unknown"} while handling ${stroke.key} in a dialog"
                        modalFailure = failure
                        shortcutController.recoverFromFailure(failure)
                    }
                }
                when {
                    modalFailure != null -> {
                        shortcutTrace(
                            ShortcutTraceEntry(
                                rawKey = event.key.toString(),
                                stroke = stroke,
                                context = context,
                                binding = null,
                                handled = false,
                                failure = modalFailure,
                                handledBy = "modal-stack",
                            ),
                        )
                        true
                    }
                    modalHandled -> {
                        shortcutTrace(
                            ShortcutTraceEntry(
                                rawKey = event.key.toString(),
                                stroke = stroke,
                                context = context,
                                binding = null,
                                handled = true,
                                handledBy = "modal-stack",
                            ),
                        )
                        true
                    }
                    else -> dispatchShortcut(stroke, event.key.toString())
                }
            }
        }
    }
    val unsavedInput = { shortcutController.isModalOpen || pendingState.editedKey != null }
    SideEffect {
        shortcutRuntime?.previewKeyHandler = { event -> currentPreviewKeyHandler(event) }
        // The question itself counts as a dialog and must not count as input.
        if (trayModel != null && trayState?.question == null) {
            trayModel.unsavedInput = unsavedInput()
        }
    }
    DisposableEffect(shortcutRuntime) {
        onDispose { shortcutRuntime?.previewKeyHandler = null }
    }

    ProvideShortcutController(shortcutController) {
        ErrorDetailsHost {
        CompositionLocalProvider(LocalViewOnly provides ledger.viewOnly) {
        val sectionNotice = when (selectedSection) {
            DesktopSection.Operations -> operationsState.notice
            DesktopSection.Debts -> debtsState.notice
            DesktopSection.Mandatory -> mandatoryState.notice
            DesktopSection.Settings -> settingsState.notice
            DesktopSection.Reports -> reportsState.notice
            DesktopSection.Budget -> budgetState.notice
            DesktopSection.Distribution -> distributionState.notice
            DesktopSection.Dashboard -> dashboardState.notice
            else -> null
        }
        val toastError = when (selectedSection) {
            DesktopSection.Operations -> operationsState.error
            DesktopSection.Debts -> debtsState.error
            DesktopSection.Mandatory -> mandatoryState.error
            DesktopSection.Settings -> settingsState.error
            DesktopSection.Reports -> reportsState.error
            DesktopSection.Budget -> budgetState.error
            DesktopSection.Distribution -> distributionState.error
            else -> null
        }
        // The error comes before the notice of its page: hiding the toast clears both.
        val toastNotice = startupNotice ?: shortcutFeedback ?: pendingState.notice
            ?: sectionNotice.takeIf { toastError == null }
        val phonePage = remember { PhonePage() }
        ToastHost(
        message = toastNotice ?: toastError,
        isError = toastNotice == null,
        modifier = modifier.fillMaxSize(),
        bottomBar = (if (sectionBar == SectionBar.Bottom && selectedSection != DesktopSection.Settings) SectionBottomBarHeight else 0.dp) +
            if (phonePage.hasCreateButton) CreateButtonSize else 0.dp,
        onDismiss = {
            if (startupNotice != null) {
                onStartupNoticeShown()
            } else if (shortcutFeedback != null) {
                shortcutController.clearShortcutFeedback()
            } else if (pendingState.notice != null) {
                pendingPayments.clearFeedback()
            } else {
                when (selectedSection) {
                    DesktopSection.Operations -> operationsViewModel.clearFeedback()
                    DesktopSection.Debts -> debtsViewModel.clearFeedback()
                    DesktopSection.Mandatory -> mandatoryViewModel.clearFeedback()
                    DesktopSection.Settings -> settingsViewModel.clearFeedback()
                    DesktopSection.Reports -> reportsViewModel.clearFeedback()
                    DesktopSection.Budget -> budgetViewModel.clearFeedback()
                    DesktopSection.Distribution -> distributionViewModel.clearFeedback()
                    DesktopSection.Dashboard -> dashboardViewModel.clearNotice()
                    else -> Unit
                }
            }
        },
        ) {
        Column(
            Modifier
                .fillMaxSize()
                .background(MaterialTheme.colorScheme.background)
                .tabHistoryMouseButtons(
                    enabled = !shellModalOpen,
                    onBack = navigation::goBack,
                    onForward = navigation::goForward,
                )
                .focusRequester(shellFocusRequester)
                .then(if (shellModalOpen) Modifier else Modifier.focusable())
                .then(
                    if (shortcutRuntime == null) {
                        Modifier.onPreviewKeyEvent { event -> currentPreviewKeyHandler(event) }
                    } else {
                        Modifier
                    },
                ),
        ) {
            val profileMenu: @Composable (letter: Boolean) -> Unit = { letter ->
                if (profiles != null && profiles.host.state.collectAsState().value.several) {
                    ProfileMenu(profiles, unsavedInput, letter) {
                        navigation.open(DesktopSection.Settings)
                        viewModel.selectSettingsPage(SettingsPage.General)
                    }
                }
            }
            // The screen stays the same child of this row wherever the sections are, so it keeps what it remembers.
            Row(Modifier.fillMaxWidth().weight(1f)) {
            if (sectionBar == SectionBar.Side) NavigationRail(
                modifier = Modifier.fillMaxHeight().width(112.dp),
                header = {
                    Column(
                        Modifier.padding(horizontal = 12.dp, vertical = 16.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        LText("Ledgera", Modifier.shrinkToFit(), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Medium, softWrap = false)
                        profileMenu(false)
                        if (updateState?.labelVisible == true) {
                            UpdateAvailableLabel(settingsPageScroll) {
                                navigation.open(DesktopSection.Settings)
                                viewModel.selectSettingsPage(SettingsPage.About)
                            }
                        } else {
                            LText(
                                updateState?.app?.shortName.orEmpty(),
                                style = MaterialTheme.typography.bodySmall,
                                color = Ledgera.colors.muted,
                            )
                        }
                    }
                },
            ) {
                TabHistoryButtons(
                    canGoBack = navigationState.canGoBack,
                    canGoForward = navigationState.canGoForward,
                    onBack = navigation::goBack,
                    onForward = navigation::goForward,
                )
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .verticalScroll(navigationScrollState),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    state.sections.forEach { section ->
                        val selected = selectedSection == section
                        NavigationRailItem(
                            selected = selected,
                            onClick = { navigation.open(section) },
                            icon = {
                                val waiting = if (section == DesktopSection.Mandatory && !ledger.viewOnly) pendingState.waitingCount else 0
                                BadgedBox(badge = { if (waiting > 0) Badge { Text(badgeText(waiting)) } }) {
                                    NavigationIcon(
                                        icons = section.iconResources(),
                                        selected = selected,
                                    )
                                }
                            },
                            label = { SectionName(if (LocalTouchHints.current != null) section.barLabel else section.label, LocalTextStyle.current, maxLines = 2) },
                            alwaysShowLabel = true,
                        )
                    }
                }
            }

            Column(Modifier.fillMaxSize()) {
                profiles?.let { ArchiveStrip(it) }
                if (state.error != null || state.engineMessage.isMeaningfulStatus()) {
                    StatusBanner(state.engineMessage, state.error)
                }
                val inSettings = selectedSection == DesktopSection.Settings
                // What the settings lie over, while they come and go.
                var under by remember { mutableStateOf(DesktopSection.Operations) }
                if (!inSettings) SideEffect { under = selectedSection }
                PlaceTransition(
                    inSettings,
                    forward = { _, toSettings -> toSettings && !navigationState.cameBack },
                    Modifier.fillMaxSize(),
                ) { settings ->
                // The bars belong to the screen: the settings of a phone cover them.
                val shownSection = when {
                    settings -> DesktopSection.Settings
                    inSettings -> under
                    else -> selectedSection
                }
                val sectionTransition = rememberPlaceTransitionState(shownSection)
                Surface(Modifier.fillMaxSize()) {
                Column(Modifier.fillMaxSize()) {
                    if (sectionBar != SectionBar.Side) {
                        if (settings) {
                            PhoneTopBar(
                                if (state.settingsListOpen) shownSection.label else state.settingsPage.label,
                                onBack = { if (state.settingsListOpen) navigation.goBack() else viewModel.openSettingsList() },
                            )
                        } else {
                            SectionTopBar(shownSection, phonePage.menu, profile = { profileMenu(true) }) {
                                viewModel.openSettingsList()
                                navigation.open(DesktopSection.Settings)
                            }
                        }
                        if (shownSection in MORE_SECTIONS) MoreSectionTabs(shownSection, { sectionTransition.position(MORE_SECTIONS) }, navigation::turnTo)
                    }
                    PlaceTransition(
                        shownSection,
                        forward = { from, to -> !navigationState.cameBack && sectionBar.order.run { indexOf(to) > indexOf(from) } },
                        Modifier.fillMaxWidth().weight(1f)
                            .then(if (sectionBar == SectionBar.Side) Modifier else Modifier.swipeBetween(MORE_SECTIONS, shownSection, sectionTransition, navigation::turnTo)),
                        state = sectionTransition,
                    ) { section ->
                    // A screen on its way out no longer speaks for the page.
                    CompositionLocalProvider(LocalPhonePage provides phonePage.takeIf { section == selectedSection }) {
                    sectionStates.SaveableStateProvider(section) {
                    when (section) {
                        DesktopSection.Operations -> OperationsScreen(
                            operationsViewModel,
                            scroll = navigation.scroll(DesktopSection.Operations),
                            onOpenDebt = navigation::openDebt,
                            onOpenTemplate = navigation::openTemplate,
                            fileActions = operationsFileActions,
                        )
                        DesktopSection.Reports -> ReportsScreen(reportsViewModel, reportsScrollState, reportsFileActions, reportPdfPalette)
                        DesktopSection.Analytics -> AnalyticsScreen(analyticsViewModel, analyticsScrollState, navigation::openRecords)
                        DesktopSection.Dashboard -> DashboardScreen(dashboardViewModel, dashboardScrollState)
                        DesktopSection.Budget -> BudgetScreen(
                            budgetViewModel,
                            navigation.scroll(DesktopSection.Budget),
                            navigation::openRecords,
                        )
                        DesktopSection.Debts -> DebtsScreen(
                            debtsViewModel,
                            navigation.scroll(DesktopSection.Debts),
                            onOpenRecord = { key: String -> navigation.openRecord(key) },
                        )
                        DesktopSection.Distribution -> DistributionScreen(distributionViewModel, distributionScrollState)
                        DesktopSection.Mandatory -> MandatoryScreen(
                            viewModel = mandatoryViewModel,
                            scroll = navigation.scroll(DesktopSection.Mandatory),
                            onOpenRecords = navigation::openRecords,
                            fileActions = mandatoryFileActions,
                        )
                        DesktopSection.Settings -> SettingsScreen(
                            viewModel = settingsViewModel,
                            page = state.settingsPage,
                            onPageChange = viewModel::selectSettingsPage,
                            pageScroll = settingsPageScroll,
                            appearance = appearance,
                            onAppearanceChange = onAppearanceChange,
                            distributionReserveDays = distributionReserveDays,
                            onDistributionReserveDaysChange = onDistributionReserveDaysChange,
                            regionOptions = regionOptions,
                            onLanguageChange = onLanguageChange,
                            onRegionChange = onRegionChange,
                            fileActions = settingsFileActions,
                            syncViewModel = syncViewModel,
                            hideOnClose = trayState?.takeIf { it.available }?.hideOnClose,
                            onHideOnCloseChange = { trayModel?.setHideOnClose(it) },
                            backgroundWork = backgroundWork,
                            updateViewModel = updateViewModel,
                            onInstallUpdate = installUpdate,
                            accountViewModel = accountViewModel,
                            protectionViewModel = ledger.protection,
                            profiles = profiles,
                            unsavedInput = unsavedInput,
                            appBuild = updateState?.app ?: appBuild,
                            listOpen = state.settingsListOpen,
                        )
                    }
                    }
                    }
                    }
                    if (sectionBar == SectionBar.Bottom && !settings) {
                        SectionBottomBar(
                            selected = shownSection,
                            waitingPayments = if (ledger.viewOnly) 0 else pendingState.waitingCount,
                            moreSection = state.moreSection,
                            onOpen = navigation::open,
                        )
                    }
                }
                }
                }
            }
            }
        }
        // The first-launch wizard covers this window and asks by itself.
        if (!setupPending) IncomingAskDialog(syncViewModel)
        if (pendingState.open) {
            PendingPaymentsDialog(
                viewModel = pendingPayments,
                onShowRecord = { recordId ->
                    pendingPayments.close()
                    navigation.openRecord(recordId)
                },
            )
        }
        profiles?.let {
            ProfileDialogs(it, suggestedCurrency, settingsFileActions::openBackupPath, settingsFileActions::saveBackupPath)
        }
        if (showShortcutHelp) {
            ShortcutHelpDialog(
                registry = registry,
                context = helpShortcutContext(selectedSection),
                onDismiss = { showShortcutHelp = false },
            )
        }
        if (updateState?.reminder == true && trayState?.question == null && !pendingState.open && !showShortcutHelp) {
            updateViewModel?.let { ImportantUpdateDialog(it, onInstall = installUpdate) }
        }
        trayModel?.let { model -> trayState?.question?.let { CloseQuestionDialog(it, model) } }
        }
        }
    }
}

}

/** The sections as they lie on the screen, which says where the next one comes from. */
private val SectionBar.order: List<DesktopSection>
    get() = if (this == SectionBar.Side) DesktopSection.entries else PHONE_SECTION_ORDER

private const val PENDING_PAYMENTS_CHECK_MILLIS = 60_000L
private const val PENDING_PAYMENTS_SETTLE_MILLIS = 300L

internal fun badgeText(count: Int): String = if (count > 99) "99+" else count.toString()

private fun String.isMeaningfulStatus(): Boolean =
    trim().isNotEmpty() && !equals("ready", ignoreCase = true)

internal data class NavigationIconResources(
    val outline: DrawableResource,
    val solid: DrawableResource,
)

internal fun DesktopSection.iconResources(): NavigationIconResources = when (this) {
    DesktopSection.Operations -> NavigationIconResources(Res.drawable.ic_operations, Res.drawable.ic_operations_selected)
    DesktopSection.Reports -> NavigationIconResources(Res.drawable.ic_reports, Res.drawable.ic_reports_selected)
    DesktopSection.Analytics -> NavigationIconResources(Res.drawable.ic_analytics, Res.drawable.ic_analytics_selected)
    DesktopSection.Dashboard -> NavigationIconResources(Res.drawable.ic_dashboard, Res.drawable.ic_dashboard_selected)
    DesktopSection.Budget -> NavigationIconResources(Res.drawable.ic_budget, Res.drawable.ic_budget_selected)
    DesktopSection.Debts -> NavigationIconResources(Res.drawable.ic_debts, Res.drawable.ic_debts_selected)
    DesktopSection.Distribution -> NavigationIconResources(Res.drawable.ic_distribution, Res.drawable.ic_distribution_selected)
    DesktopSection.Mandatory -> NavigationIconResources(Res.drawable.ic_mandatory, Res.drawable.ic_mandatory_selected)
    DesktopSection.Settings -> NavigationIconResources(Res.drawable.ic_settings, Res.drawable.ic_settings_selected)
}

@Composable
internal fun NavigationIcon(icons: NavigationIconResources, selected: Boolean) {
    val solidAlpha by animateFloatAsState(
        targetValue = if (selected) 1f else 0f,
        animationSpec = LedgeraMotion.feedback(),
        label = "navigation-icon-solid-alpha",
    )
    Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
        Icon(
            painter = painterResource(icons.outline),
            contentDescription = null,
            modifier = Modifier.size(24.dp).alpha(1f - solidAlpha),
        )
        Icon(
            painter = painterResource(icons.solid),
            contentDescription = null,
            modifier = Modifier.size(24.dp).alpha(solidAlpha),
        )
    }
}

@Composable
private fun StatusBanner(message: String, error: String?) {
    val containerColor = if (error == null) {
        MaterialTheme.colorScheme.surfaceVariant
    } else {
        MaterialTheme.colorScheme.errorContainer
    }
    val textColor = if (error == null) {
        MaterialTheme.colorScheme.onSurfaceVariant
    } else {
        MaterialTheme.colorScheme.onErrorContainer
    }
    Row(
        Modifier.fillMaxWidth().background(containerColor).padding(horizontal = 24.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LText(message, color = textColor, style = MaterialTheme.typography.bodyMedium)
        error?.let { LErrorText(it, color = textColor, style = MaterialTheme.typography.bodyMedium) }
    }
}

/** Staying in the app after "Restart and update", because of a form with input, calls the update off. */
@Composable
private fun UpdateDeclinedEffect(viewModel: UpdateViewModel, tray: WindowTrayState) {
    LaunchedEffect(tray.question, tray.exiting) {
        if (viewModel.state.value.installRequested && tray.question == null && !tray.exiting) {
            viewModel.installDeclined()
        }
    }
}

/** Replaces the version under the app name; opens the update card on the About page of Settings. */
@Composable
private fun UpdateAvailableLabel(settingsScroll: SettingsPageScroll, onOpenSettings: () -> Unit) {
    val scope = rememberCoroutineScope()
    LText(
        "Update available",
        modifier = Modifier.clickable(role = Role.Button) {
            onOpenSettings()
            scope.launch { settingsScroll[SettingsPage.About].scrollTo(0) }
        },
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.primary,
    )
}
