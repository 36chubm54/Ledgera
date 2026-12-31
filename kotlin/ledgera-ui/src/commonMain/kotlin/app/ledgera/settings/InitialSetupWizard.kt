package app.ledgera.settings

import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.layout.fillMaxSize
import app.ledgera.ui.FormDialog
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.ledgera.bridge.SettingsEngine
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.RegionOption
import app.ledgera.localization.regionNumber
import app.ledgera.lock.BackupSecretException
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.ui.ErrorDetailsHost
import app.ledgera.shortcuts.rememberShortcutController
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgeraCard
import app.ledgera.ui.LocalFormSideShown
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.dialogWidth
import kotlinx.coroutines.launch

/** The pages of the first-launch wizard, in order. [title] is the catalog key of the page heading. */
enum class InitialSetupStep(val title: String) {
    WELCOME("Welcome to Ledgera"),
    ACCOUNT("Sign in"),
    LEDGER("Your ledger"),
    SYNC("Sync between devices"),
    DONE("All set"),
}

/**
 * Page order of the first-launch wizard. The ledger page drops out once the ledger already holds
 * data, restored from a backup or received from another device: there is nothing left to set up.
 */
internal object InitialSetupFlow {
    fun steps(ledgerReady: Boolean): List<InitialSetupStep> =
        InitialSetupStep.entries.filter { !(ledgerReady && it == InitialSetupStep.LEDGER) }

    fun next(step: InitialSetupStep, ledgerReady: Boolean): InitialSetupStep? {
        val steps = steps(ledgerReady)
        val index = steps.indexOf(step)
        // The ledger page itself just dropped out: continue from where it stood.
        if (index < 0) return steps.firstOrNull { it.ordinal > step.ordinal }
        return steps.getOrNull(index + 1)
    }

    fun previous(step: InitialSetupStep, ledgerReady: Boolean): InitialSetupStep? {
        val steps = steps(ledgerReady)
        val index = steps.indexOf(step)
        if (index < 0) return steps.lastOrNull { it.ordinal < step.ordinal }
        return steps.getOrNull(index - 1)
    }

    /** 1-based position of [step] and the number of pages, for the "Step 2 of 5" line. */
    fun position(step: InitialSetupStep, ledgerReady: Boolean): Pair<Int, Int> {
        val steps = steps(ledgerReady)
        return (steps.indexOf(step) + 1).coerceAtLeast(1) to steps.size
    }
}

/** Where the ledger's data came from when the wizard did not have to set it up. */
private enum class LedgerSource { SETUP, BACKUP, SYNC }

/**
 * First launch of a new ledger, page by page with Back and Next: language, region and theme;
 * the account (for now only "Use without an account"); the base currency, system wallet and
 * starting balance, or a restore from a backup; sync with other devices; a summary.
 *
 * Nothing is written until Finish, so the user can step back and change any page. A ledger that
 * received data on the sync page (or from a backup) skips the setup: its currency and wallets
 * came with that data. The dialog cannot be dismissed.
 */
@Composable
fun InitialSetupWizard(
    engine: SettingsEngine,
    suggestedCurrency: String?,
    language: AppLanguage,
    region: String,
    regionOptions: List<RegionOption>,
    onLanguageChange: (AppLanguage) -> Unit,
    onRegionChange: (String) -> Unit,
    appearance: AppearanceSettings,
    onAppearanceChange: (AppearanceSettings) -> Unit,
    syncViewModel: SyncViewModel?,
    fileActions: SettingsFileActions,
    accountViewModel: AccountViewModel? = null,
    /** The ledger can be encrypted here: the last page offers it. */
    canProtect: Boolean = false,
    /** True: go on to protecting the ledger. */
    onCompleted: (Boolean) -> Unit,
) {
    // The wizard opens over the app shell, outside its shortcut scope; the Settings sections it
    // reuses (sync dialogs, the region search field) need a controller of their own here.
    ProvideShortcutController(rememberShortcutController()) {
        ErrorDetailsHost {
            WizardDialog(
                engine, suggestedCurrency, language, region, regionOptions, onLanguageChange, onRegionChange,
                appearance, onAppearanceChange, syncViewModel, fileActions, accountViewModel, canProtect, onCompleted,
            )
        }
    }
}

@Composable
private fun WizardDialog(
    engine: SettingsEngine,
    suggestedCurrency: String?,
    language: AppLanguage,
    region: String,
    regionOptions: List<RegionOption>,
    onLanguageChange: (AppLanguage) -> Unit,
    onRegionChange: (String) -> Unit,
    appearance: AppearanceSettings,
    onAppearanceChange: (AppearanceSettings) -> Unit,
    syncViewModel: SyncViewModel?,
    fileActions: SettingsFileActions,
    accountViewModel: AccountViewModel?,
    canProtect: Boolean,
    onCompleted: (Boolean) -> Unit,
) {
    val localization = LocalAppLocalization.current
    var step by remember { mutableStateOf(InitialSetupStep.WELCOME) }
    var ledgerSource by remember { mutableStateOf(LedgerSource.SETUP) }
    val ledgerReady = ledgerSource != LedgerSource.SETUP

    val quickCurrencies = remember(suggestedCurrency) { InitialSetupValidation.quickCurrencies(suggestedCurrency) }
    // Follows the region picked on the first page until the user picks a currency.
    var chosenCurrency by rememberSaveable { mutableStateOf<String?>(null) }
    val currency = chosenCurrency ?: InitialSetupValidation.defaultCurrency(suggestedCurrency)
    // The catalog may still be loading when the wizard first composes, and the language can change
    // on the first page, so the default name follows the current translation until the user types.
    var customName by rememberSaveable { mutableStateOf<String?>(null) }
    val walletName = customName ?: localization.text("Main Wallet")
    var balance by rememberSaveable { mutableStateOf("") }
    var showLedgerErrors by remember { mutableStateOf(false) }

    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    // The ledger of another device is on its way: this one waits for it.
    val syncState = syncViewModel?.state?.collectAsState()?.value
    val transferring = syncViewModel?.pairing?.collectAsState()?.value?.transferring == true || syncState?.loading != null ||
        accountViewModel?.state?.collectAsState()?.value?.let { it.loading != null || it.entering } == true
    // Next was pressed though the ledger of the paired device has not arrived.
    var confirmWithout by remember { mutableStateOf<UnfinishedLoad?>(null) }
    // The account page: stay without an account (default) or sign in to sync through the cloud.
    var useCloud by remember { mutableStateOf(false) }
    var protect by remember { mutableStateOf(false) }
    // A protected backup was chosen: its password is being asked for.
    var protectedBackup by remember { mutableStateOf<String?>(null) }
    var backupSecretError by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    // 0 = hidden, 1 = shown: the dialog and its scrim fade in on open and out after Finish.
    val visibility = remember { Animatable(0f) }
    LaunchedEffect(Unit) { visibility.animateTo(1f, LedgeraMotion.enter()) }

    fun goBack() {
        if (busy || transferring) return
        error = null
        InitialSetupFlow.previous(step, ledgerReady)?.let { step = it }
    }

    fun finish() {
        busy = true
        scope.launch {
            runCatching {
                // Data may have arrived from another device after the ledger page: then the
                // ledger is already set up and the values typed there are not needed.
                if (!ledgerReady && engine.initialSetupPending()) {
                    engine.completeInitialSetup(
                        InitialSetupValidation.canonical(InitialSetupInput(currency, walletName, balance)),
                    )
                }
            }.onSuccess {
                visibility.animateTo(0f, tween(WIZARD_CLOSE_MILLIS, easing = LedgeraMotion.easing))
                onCompleted(protect)
            }.onFailure { failure ->
                busy = false
                error = failure.message ?: "Unable to save balance"
                step = InitialSetupStep.LEDGER
            }
        }
    }

    fun goNext() {
        if (busy || transferring) return
        error = null
        when (step) {
            InitialSetupStep.LEDGER -> {
                InitialSetupValidation.validate(InitialSetupInput(currency, walletName, balance))?.let {
                    showLedgerErrors = true
                    error = it
                    return
                }
            }
            InitialSetupStep.ACCOUNT -> {
                if (useCloud && accountViewModel != null) {
                    val account = accountViewModel.state.value
                    if (account.stage != AccountStage.SIGNED_IN) {
                        error = "Finish signing in, or choose to use Ledgera without an account"
                        return
                    }
                    if (account.needsPairing) {
                        error = "Enter the code from your other device first"
                        return
                    }
                    // Joining the account's group fills this ledger; the setup is then done.
                    busy = true
                    scope.launch {
                        val pending = runCatching { engine.initialSetupPending() }.getOrDefault(true)
                        if (!pending && ledgerSource == LedgerSource.SETUP) ledgerSource = LedgerSource.SYNC
                        busy = false
                        InitialSetupFlow.next(step, ledgerSource != LedgerSource.SETUP)?.let { step = it }
                    }
                    return
                }
            }
            InitialSetupStep.SYNC -> {
                // Joining a group fills this ledger with the group's data; the setup is then done.
                busy = true
                scope.launch {
                    val pending = runCatching { engine.initialSetupPending() }.getOrDefault(true)
                    if (!pending && ledgerSource == LedgerSource.SETUP) ledgerSource = LedgerSource.SYNC
                    busy = false
                    val missing = syncViewModel?.state?.value?.unfinished
                    if (missing?.gives == false) {
                        confirmWithout = missing
                        return@launch
                    }
                    InitialSetupFlow.next(step, ledgerSource != LedgerSource.SETUP)?.let { step = it }
                }
                return
            }
            InitialSetupStep.DONE -> return finish()
            else -> Unit
        }
        InitialSetupFlow.next(step, ledgerReady)?.let { step = it }
    }

    fun restoreBackup(path: String, secret: String?) {
        busy = true
        error = null
        scope.launch {
            runCatching { engine.importFullBackup(path, secret) }
                .onSuccess {
                    busy = false
                    protectedBackup = null
                    backupSecretError = null
                    ledgerSource = LedgerSource.BACKUP
                    InitialSetupFlow.next(InitialSetupStep.LEDGER, ledgerReady = true)?.let { step = it }
                }
                .onFailure { failure ->
                    busy = false
                    if (failure is BackupSecretException) {
                        protectedBackup = path
                        backupSecretError = if (failure.wrong) failure.message else null
                    } else {
                        protectedBackup = null
                        error = failure.message ?: "Unable to restore backup"
                    }
                }
        }
    }

    fun chooseBackup() {
        fileActions.openBackupPath { restoreBackup(it, secret = null) }
    }

    protectedBackup?.let { path ->
        BackupSecretDialog(
            busy = busy,
            error = backupSecretError,
            onSubmit = { restoreBackup(path, it) },
            onCancel = { protectedBackup = null; backupSecretError = null },
        )
    }

    // The whole screen of a phone or a tablet; the desktop keeps its dialog.
    val fullScreen = LocalTouchHints.current != null
    FormDialog(
        // Only the system Back asks for it.
        onDismissRequest = { if (fullScreen) goBack() },
        fullScreen = fullScreen,
        side = { StepList(step, ledgerReady) },
        modifier = Modifier.graphicsLayer {
            val shown = visibility.value
            alpha = shown
            scaleX = CLOSED_SCALE + (1f - CLOSED_SCALE) * shown
            scaleY = scaleX
        },
        properties = fadingDialogProperties(visibility.value),
        title = {
            Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                if (!LocalFormSideShown.current) StepIndicator(step, ledgerReady)
                AnimatedContent(
                    targetState = step,
                    transitionSpec = { crossfade() },
                    contentAlignment = Alignment.TopStart,
                    label = "wizard-title",
                ) { shownStep ->
                    val (position, total) = InitialSetupFlow.position(shownStep, ledgerReady)
                    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        LText(
                            "Step $position of $total",
                            style = MaterialTheme.typography.labelMedium,
                            color = Ledgera.colors.muted,
                        )
                        LText(shownStep.title)
                    }
                }
            }
        },
        text = {
            Column(Modifier.dialogWidth(LedgeraDialogWidth.wide)) {
                // Pages slide in the direction of travel while the dialog eases to the new height.
                AnimatedContent(
                    targetState = step,
                    transitionSpec = { pageTransition() },
                    // On the whole screen every page has the same height: resizing a window of the system stutters.
                    modifier = if (fullScreen) Modifier.weight(1f) else Modifier,
                    contentAlignment = Alignment.TopStart,
                    label = "wizard-page",
                ) { page ->
                    Column(
                        modifier = Modifier
                            .then(if (fullScreen) Modifier.fillMaxSize() else Modifier.fillMaxWidth().heightIn(max = 520.dp))
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
                    ) {
                        when (page) {
                            InitialSetupStep.WELCOME -> {
                                LText("Let's set up Ledgera. You can change all of this later in Settings.")
                                LocalizationSection(
                                    language = language,
                                    region = region,
                                    regionOptions = regionOptions,
                                    onLanguageChange = onLanguageChange,
                                    onRegionChange = onRegionChange,
                                )
                                AppearanceSection(appearance = appearance, onAppearanceChange = onAppearanceChange)
                            }
                            InitialSetupStep.ACCOUNT -> AccountPage(
                                accountViewModel = accountViewModel,
                                useCloud = useCloud,
                                onUseCloudChange = { useCloud = it; error = null },
                                fileActions = fileActions,
                            )
                            InitialSetupStep.LEDGER -> {
                                LedgerSetupFields(
                                    quickCurrencies = quickCurrencies,
                                    currency = currency,
                                    onCurrencyChange = { chosenCurrency = it; error = null },
                                    walletName = walletName,
                                    onWalletNameChange = { customName = it; error = null },
                                    balance = balance,
                                    onBalanceChange = { balance = it; error = null },
                                    showErrors = showLedgerErrors,
                                )
                                LText(
                                    "Moving from another device? Restore a Ledgera backup instead of starting from scratch.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = Ledgera.colors.muted,
                                )
                                OutlinedButton(onClick = ::chooseBackup, enabled = !busy) { LText("Restore from backup") }
                            }
                            InitialSetupStep.SYNC -> {
                                LText("Already use Ledgera on another device? Open Settings, Sync there and tap it in the list below to get the same ledger here. You can skip this step.")
                                if (syncViewModel != null) {
                                    SyncSection(syncViewModel)
                                } else {
                                    LText("Sync is not available in this build.", color = Ledgera.colors.muted)
                                }
                            }
                            InitialSetupStep.DONE -> DonePage(
                                ledgerSource = ledgerSource,
                                currency = currency,
                                walletName = walletName,
                                balance = balance,
                                syncViewModel = syncViewModel,
                                protect = protect.takeIf { canProtect },
                                onProtectChange = { protect = it },
                            )
                        }
                    }
                }
                // The error grows in under the page instead of pushing the buttons down at once.
                AnimatedContent(
                    targetState = error,
                    transitionSpec = { crossfade() },
                    contentAlignment = Alignment.TopStart,
                    label = "wizard-error",
                ) { shownError ->
                    if (shownError != null) {
                        Box(Modifier.fillMaxWidth().padding(top = LedgeraSpacing.field)) { FormErrors(shownError) }
                    }
                }
            }
        },
        confirmButton = {
            Button(onClick = ::goNext, enabled = !busy && !transferring) {
                AnimatedContent(
                    targetState = step == InitialSetupStep.DONE,
                    transitionSpec = { crossfade() },
                    label = "wizard-next-label",
                ) { last ->
                    LText(if (last) "Start using Ledgera" else "Next")
                }
            }
        },
        dismissButton = {
            AnimatedVisibility(
                visible = InitialSetupFlow.previous(step, ledgerReady) != null,
                enter = fadeIn(LedgeraMotion.feedback()),
                exit = fadeOut(LedgeraMotion.feedback()),
            ) {
                TextButton(onClick = ::goBack, enabled = !busy && !transferring) { LText("Back") }
            }
        },
    )
    confirmWithout?.let { missing ->
        ShortcutsAside()
        AlertDialog(
            onDismissRequest = { confirmWithout = null },
            title = { LText("The ledger has not arrived yet") },
            text = {
                LText("If you go on, Ledgera opens without it. The entries of ${missing.name} come later, when the two devices connect again.")
            },
            confirmButton = { Button(onClick = { confirmWithout = null }) { LText("Stay here") } },
            dismissButton = {
                TextButton(
                    onClick = {
                        confirmWithout = null
                        InitialSetupFlow.next(step, ledgerReady)?.let { step = it }
                    },
                ) { LText("Go on without it") }
            },
        )
    }
    syncViewModel?.let { IncomingAskDialog(it) }
}

private const val WIZARD_CLOSE_MILLIS = 220
private const val CLOSED_SCALE = 0.96f
private val SegmentGap = 6.dp

/** Forward pages come in from the right and Back pages from the left; the old page fades out first. */
private fun AnimatedContentTransitionScope<InitialSetupStep>.pageTransition(): ContentTransform {
    val direction = if (targetState.ordinal > initialState.ordinal) 1 else -1
    val slide = tween<IntOffset>(LedgeraMotion.ENTER_MILLIS, easing = LedgeraMotion.easing)
    val enter = slideInHorizontally(slide) { width -> direction * width / 5 } +
        fadeIn(tween(LedgeraMotion.ENTER_MILLIS - PAGE_FADE_DELAY_MILLIS, PAGE_FADE_DELAY_MILLIS, LedgeraMotion.easing))
    val exit = slideOutHorizontally(slide) { width -> -direction * width / 5 } +
        fadeOut(LedgeraMotion.feedback())
    return enter togetherWith exit using SizeTransform(clip = true) { _, _ -> LedgeraMotion.enter() }
}

private const val PAGE_FADE_DELAY_MILLIS = 60

private fun <S> AnimatedContentTransitionScope<S>.crossfade(): ContentTransform =
    fadeIn(LedgeraMotion.enter()) togetherWith fadeOut(LedgeraMotion.feedback()) using
        SizeTransform(clip = false) { _, _ -> LedgeraMotion.enter() }

/**
 * One segment per page. The segments up to the current page fill from left to right (and drain
 * back on Back); a page that drops out of the flow, like the ledger page after a restore,
 * narrows away instead of the bar jumping from five segments to four.
 */
@Composable
private fun StepIndicator(step: InitialSetupStep, ledgerReady: Boolean) {
    val steps = InitialSetupFlow.steps(ledgerReady)
    val filled = MaterialTheme.colorScheme.primary
    val track = MaterialTheme.colorScheme.outlineVariant
    Row(
        Modifier
            .fillMaxWidth()
            .height(4.dp)
            // Each segment carries half a gap on both sides; widen the row by one gap so the outer
            // segments still line up with the dialog's text.
            .layout { measurable, constraints ->
                val gap = SegmentGap.roundToPx()
                val wide = if (constraints.hasBoundedWidth) {
                    constraints.copy(minWidth = constraints.minWidth + gap, maxWidth = constraints.maxWidth + gap)
                } else {
                    constraints
                }
                val placeable = measurable.measure(wide)
                layout(placeable.width - (wide.maxWidth - constraints.maxWidth), placeable.height) {
                    placeable.place(-gap / 2, 0)
                }
            },
    ) {
        InitialSetupStep.entries.forEach { entry ->
            val presence by animateFloatAsState(
                if (entry in steps) 1f else 0f,
                LedgeraMotion.enter(),
                label = "wizard-segment-" + entry.name,
            )
            val fill by animateFloatAsState(
                if (entry.ordinal <= step.ordinal) 1f else 0f,
                LedgeraMotion.enter(),
                label = "wizard-fill-" + entry.name,
            )
            Box(
                Modifier
                    .weight(presence.coerceAtLeast(0.0001f))
                    .fillMaxHeight()
                    .padding(horizontal = SegmentGap / 2 * presence)
                    .clip(RoundedCornerShape(2.dp))
                    .background(track),
            ) {
                Box(Modifier.fillMaxHeight().fillMaxWidth(fill).background(filled))
            }
        }
    }
}

/** The pages by name, next to the form on a wide screen. */
@Composable
private fun StepList(step: InitialSetupStep, ledgerReady: Boolean) {
    Column(
        Modifier.verticalScroll(rememberScrollState()).padding(LedgeraSpacing.xl),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg),
    ) {
        InitialSetupFlow.steps(ledgerReady).forEachIndexed { index, entry ->
            val reached = entry.ordinal <= step.ordinal
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                Box(
                    Modifier.size(28.dp).clip(CircleShape).background(
                        if (reached) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
                    ),
                    contentAlignment = Alignment.Center,
                ) {
                    LText(
                        "${index + 1}",
                        style = MaterialTheme.typography.labelMedium,
                        color = if (reached) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                LText(
                    entry.title,
                    style = if (entry == step) MaterialTheme.typography.titleSmall else MaterialTheme.typography.bodyMedium,
                    color = if (entry == step) MaterialTheme.colorScheme.onSurface else Ledgera.colors.muted,
                )
            }
        }
    }
}

/**
 * The account page: use Ledgera without an account (the default: data stays on this device and
 * devices on one network sync directly) or sign in by email to sync through the cloud. A device
 * that joins an account with other devices enters the code one of them shows.
 */
@Composable
private fun AccountPage(
    accountViewModel: AccountViewModel?,
    useCloud: Boolean,
    onUseCloudChange: (Boolean) -> Unit,
    fileActions: SettingsFileActions,
) {
    val accountState = accountViewModel?.state?.collectAsState()?.value
    val signedIn = accountState?.stage == AccountStage.SIGNED_IN
    LText("Choose how to use Ledgera on this device.")
    AccountChoice(
        selected = !useCloud && !signedIn,
        enabled = !signedIn,
        title = "Use without an account",
        description = "Your data stays on this device. Devices on the same network can still sync directly.",
        onSelect = { onUseCloudChange(false) },
    )
    if (accountViewModel == null || accountState == null) {
        LText(
            "Signing in to sync through the cloud is not available in this build.",
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
        return
    }
    AccountChoice(
        selected = useCloud || signedIn,
        enabled = true,
        title = "Sign in with Google or email",
        description = "Sync your devices through the cloud wherever they are. The server only keeps encrypted changes.",
        onSelect = { onUseCloudChange(true) },
    )
    if (signedIn) {
        LText("Signed in as ${accountState.email}", style = MaterialTheme.typography.bodyMedium)
        if (accountState.showsJoinForm) {
            CloudJoinForm(accountState, accountViewModel)
            CloudJoinChoiceDialog(accountState, accountViewModel)
            RestoreOfferDialog(accountState, accountViewModel)
        } else if (accountState.status?.running == true) {
            // The account's first device: offer the key while the person is setting things up.
            RecoveryKeySection(accountState, accountViewModel, onDelete = null)
            RecoveryKeyDialog(accountState, accountViewModel, fileActions)
        }
        if (accountState.receiving || accountState.notice != null || accountState.error != null) {
            accountState.notice?.let { LText(it, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.success) }
            if (accountState.receiving) LText("Receiving the ledger…", style = MaterialTheme.typography.bodySmall)
            accountState.error?.let { FormErrors(it) }
        }
    } else if (useCloud) {
        AccountSignInForm(accountViewModel)
    }
}

@Composable
private fun AccountChoice(
    selected: Boolean,
    enabled: Boolean,
    title: String,
    description: String,
    onSelect: () -> Unit,
) {
    LedgeraCard(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .selectable(selected = selected, enabled = enabled, role = Role.RadioButton, onClick = onSelect)
                .padding(LedgeraSpacing.card),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            RadioButton(selected = selected, onClick = null, enabled = enabled)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                LText(title, style = MaterialTheme.typography.titleSmall)
                LText(description, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
            }
        }
    }
}

@Composable
private fun DonePage(
    ledgerSource: LedgerSource,
    currency: String,
    walletName: String,
    balance: String,
    syncViewModel: SyncViewModel?,
    /** Null where the ledger cannot be encrypted. */
    protect: Boolean?,
    onProtectChange: (Boolean) -> Unit,
) {
    val syncState = syncViewModel?.state?.collectAsState()?.value
    LText("Everything is ready. Here is what will be saved:")
    when (ledgerSource) {
        LedgerSource.SETUP -> {
            val canonical = InitialSetupValidation.canonical(InitialSetupInput(currency, walletName, balance))
            LText("Base currency: ${canonical.baseCurrency}")
            LText("Wallet: ${canonical.walletName}")
            LText("Starting balance: ${canonical.initialBalance.regionNumber()}\u00A0${canonical.baseCurrency}")
        }
        LedgerSource.BACKUP -> LText("The ledger was restored from a backup.")
        LedgerSource.SYNC -> LText(
            if (syncState?.unfinished?.gives == false) {
                "The ledger of the other device has not arrived yet. It comes when the two connect again."
            } else {
                "The ledger was received from another device."
            },
        )
    }
    LText(
        when {
            syncState == null || !syncState.enabled -> "Sync is off. You can turn it on in Settings."
            syncState.peers.isNotEmpty() -> "Sync is on. Paired devices: ${syncState.peers.size}"
            else -> "Sync is on. No paired devices yet"
        },
    )
    if (protect != null) {
        LedgeraCard(Modifier.fillMaxWidth()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .toggleable(value = protect, role = Role.Checkbox, onValueChange = onProtectChange)
                    .padding(LedgeraSpacing.card),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                Checkbox(checked = protect, onCheckedChange = null)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    LText("Protect the ledger", style = MaterialTheme.typography.titleSmall)
                    LText(
                        "Encrypt the ledger file and get a recovery key right after this. You can also do it later in Settings.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
            }
        }
    }
}
