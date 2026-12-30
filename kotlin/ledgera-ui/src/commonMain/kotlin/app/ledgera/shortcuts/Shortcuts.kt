package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import app.ledgera.shell.DesktopSection

enum class ShortcutKey {
    F1, F2, F5, QUESTION, DIGIT1, DIGIT2, DIGIT3, DIGIT4, DIGIT5, DIGIT6, DIGIT7, DIGIT8, DIGIT9,
    ENTER, ESCAPE, DELETE, HOME, END, UP, DOWN, LEFT, RIGHT, LEFT_BRACKET, RIGHT_BRACKET, I, E, G, R, T, P, W, C, X, D, L,
}

data class ShortcutStroke(
    val key: ShortcutKey,
    val ctrl: Boolean = false,
    val alt: Boolean = false,
    val shift: Boolean = false,
    val meta: Boolean = false,
)

enum class ShortcutScope { GLOBAL, TAB, DIALOG }

enum class ShortcutInputKind {
    NONE,
    TEXT,
    DATE,

    /** A figure that opens its records: it takes Enter and the arrows itself. */
    LINK,
}

enum class ShortcutId {
    HELP, REFRESH_ALL, SWITCH_TAB, GO_BACK, GO_FORWARD, CYCLE_THEME, CYCLE_LANGUAGE,
    OPERATION_INCOME, OPERATION_EXPENSE, OPERATION_TRANSFER, OPERATION_FIRST, OPERATION_LAST,
    OPERATION_DELETE, OPERATION_DELETE_ALL, OPERATION_EDIT,
    REPORT_GENERATE, REPORT_EXPORT_CSV, REPORT_EXPORT_XLSX, REPORT_EXPORT_PDF,
    ANALYTICS_REFRESH, ANALYTICS_TAG_MODE,
    DASHBOARD_CREATE, DASHBOARD_EDIT, DASHBOARD_DELETE,
    BUDGET_CREATE, BUDGET_EDIT, BUDGET_DELETE, BUDGET_PREVIOUS, BUDGET_NEXT,
    MANDATORY_CREATE, MANDATORY_EDIT, MANDATORY_DELETE, MANDATORY_ADD_TO_RECORDS,
    DEBT_CREATE, DEBT_PAY, DEBT_WRITE_OFF, DEBT_DELETE,
    DISTRIBUTION_CREATE, DISTRIBUTION_EDIT, DISTRIBUTION_DELETE, DISTRIBUTION_PREVIOUS, DISTRIBUTION_NEXT,
    ;

    /** Leads to a change of the ledger: does nothing while it is only viewed. Editing an operation also shows it. */
    val changesLedger: Boolean
        get() = when (this) {
            OPERATION_INCOME, OPERATION_EXPENSE, OPERATION_TRANSFER, OPERATION_DELETE, OPERATION_DELETE_ALL,
            DASHBOARD_CREATE, DASHBOARD_EDIT, DASHBOARD_DELETE,
            BUDGET_CREATE, BUDGET_EDIT, BUDGET_DELETE,
            MANDATORY_CREATE, MANDATORY_DELETE, MANDATORY_ADD_TO_RECORDS,
            DEBT_CREATE, DEBT_PAY, DEBT_WRITE_OFF, DEBT_DELETE,
            DISTRIBUTION_CREATE, DISTRIBUTION_EDIT, DISTRIBUTION_DELETE,
            -> true
            else -> false
        }
}

data class ShortcutBinding(
    val id: ShortcutId,
    val label: String,
    val stroke: ShortcutStroke,
    val scope: ShortcutScope,
    val section: DesktopSection? = null,
    val allowedInputKinds: Set<ShortcutInputKind> = setOf(ShortcutInputKind.NONE),
    val allowInModal: Boolean = false,
    /** A second stroke for the same command: help shows it beside the first one. */
    val second: Boolean = false,
)

data class ShortcutContext(
    val section: DesktopSection,
    val modalOpen: Boolean = false,
    val inputKind: ShortcutInputKind = ShortcutInputKind.NONE,
    val activeScope: ShortcutScope = ShortcutScope.TAB,
)

data class ShortcutTraceEntry(
    val rawKey: String?,
    val stroke: ShortcutStroke?,
    val context: ShortcutContext,
    val binding: ShortcutBinding?,
    val handled: Boolean,
    val failure: String? = null,
    val handledBy: String? = null,
)

/**
 * Help must describe the commands available on the active tab, not the commands that happen to
 * survive the input state at the moment F1 was pressed. Opened from a text field, the focused
 * input would otherwise hide every `NONE`-only command from the list.
 */
fun helpShortcutContext(section: DesktopSection): ShortcutContext = ShortcutContext(
    section = section,
    modalOpen = false,
    inputKind = ShortcutInputKind.NONE,
    activeScope = ShortcutScope.TAB,
)

/**
 * The shell only takes focus back when nothing else owns it. Pulling focus to the shell while a
 * field or an open dialog still owns the keyboard makes the next keystroke look idle and steals
 * the caret from the user.
 */
fun shouldRestoreShellFocus(
    isWindowFocused: Boolean,
    modalOpen: Boolean,
    inputKind: ShortcutInputKind,
): Boolean = isWindowFocused && !modalOpen && inputKind == ShortcutInputKind.NONE

typealias ShortcutTraceSink = (ShortcutTraceEntry) -> Unit

class ShortcutRegistry(
    val bindings: List<ShortcutBinding> = defaultShortcutBindings(),
) {
    init {
        val conflicts = bindings.groupBy { it.stroke to it.section }.filterValues { it.size > 1 }
        check(conflicts.isEmpty()) { "Conflicting shortcut bindings: ${conflicts.keys}" }
        check(bindings.all { it.allowedInputKinds.isNotEmpty() }) {
            "Shortcut bindings must allow at least one input kind"
        }
    }

    fun resolve(stroke: ShortcutStroke, context: ShortcutContext): ShortcutBinding? {
        val candidates = bindings.filter { binding ->
            binding.stroke == stroke &&
                (binding.section == null || binding.section == context.section) &&
                (context.inputKind in binding.allowedInputKinds) &&
                (!context.modalOpen || binding.allowInModal) &&
                binding.scopeMatches(context)
        }
        return candidates.firstOrNull { it.section == context.section } ?: candidates.firstOrNull()
    }

    fun helpRows(): List<ShortcutBinding> = bindings

    fun activeHelpRows(context: ShortcutContext): List<ShortcutBinding> = bindings.filter { binding ->
        (binding.scope == ShortcutScope.GLOBAL || binding.section == context.section) &&
            context.inputKind in binding.allowedInputKinds &&
            (!context.modalOpen || binding.allowInModal) &&
            binding.scopeMatches(context)
    }

    fun selfCheck(): List<ShortcutCheckResult> = buildList {
        val duplicateBindings = bindings.groupBy { it.stroke to it.section }.filterValues { it.size > 1 }
        add(
            ShortcutCheckResult(
                name = "registry-conflicts",
                passed = duplicateBindings.isEmpty(),
                details = if (duplicateBindings.isEmpty()) "no duplicate strokes" else duplicateBindings.keys.joinToString(),
            ),
        )
        val missingBindings = ShortcutId.entries.filterNot { id -> bindings.any { it.id == id } }
        add(
            ShortcutCheckResult(
                name = "registry-coverage",
                passed = missingBindings.isEmpty(),
                details = if (missingBindings.isEmpty()) "all shortcut ids are registered" else "missing: ${missingBindings.joinToString()}",
            ),
        )
        bindings.forEach { binding ->
            val section = binding.section ?: DesktopSection.Operations
            val inputKind = binding.allowedInputKinds.first()
            val resolved = resolve(
                binding.stroke,
                ShortcutContext(
                    section = section,
                    inputKind = inputKind,
                    modalOpen = binding.allowInModal && binding.scope == ShortcutScope.TAB,
                    activeScope = binding.scope,
                ),
            )
            add(
                ShortcutCheckResult(
                    name = "binding:${binding.id}:${binding.stroke}",
                    passed = resolved?.id == binding.id,
                    details = resolved?.label ?: "not resolved in ${section.label} with ${inputKind.name}",
                ),
            )
        }
        val modalBlocked = resolve(
            ShortcutStroke(ShortcutKey.F5),
            ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
        ) == null && resolve(
            ShortcutStroke(ShortcutKey.ENTER),
            ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
        ) == null
        add(ShortcutCheckResult("modal-blocks-global-and-tab", modalBlocked, "only explicitly allowed commands run in modals"))
        val operationCommandsInModal = resolve(
            ShortcutStroke(ShortcutKey.I, ctrl = true),
            ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
        )?.id == ShortcutId.OPERATION_INCOME && resolve(
            ShortcutStroke(ShortcutKey.E, ctrl = true),
            ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
        )?.id == ShortcutId.OPERATION_EXPENSE
        add(ShortcutCheckResult("modal-allows-operation-create", operationCommandsInModal, "Ctrl+I/Ctrl+E remain available"))
        val activeHelp = activeHelpRows(ShortcutContext(DesktopSection.Operations))
        add(
            ShortcutCheckResult(
                name = "help-context-filter",
                passed = activeHelp.any { it.id == ShortcutId.HELP } &&
                    activeHelp.any { it.id == ShortcutId.OPERATION_INCOME } &&
                    activeHelp.none { it.section == DesktopSection.Analytics },
                details = "help lists global and active-tab commands only",
            ),
        )
        val blockedInText = listOf(
            ShortcutStroke(ShortcutKey.DELETE),
            ShortcutStroke(ShortcutKey.ENTER),
            ShortcutStroke(ShortcutKey.HOME),
            ShortcutStroke(ShortcutKey.END),
            ShortcutStroke(ShortcutKey.F2),
            ShortcutStroke(ShortcutKey.P, ctrl = true),
            ShortcutStroke(ShortcutKey.W, ctrl = true),
            ShortcutStroke(ShortcutKey.C, ctrl = true, shift = true),
            ShortcutStroke(ShortcutKey.X, ctrl = true, shift = true),
            ShortcutStroke(ShortcutKey.P, ctrl = true, shift = true),
            ShortcutStroke(ShortcutKey.QUESTION, shift = true),
        ).all { stroke ->
            resolve(stroke, ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.TEXT)) == null &&
                resolve(stroke, ShortcutContext(DesktopSection.Debts, inputKind = ShortcutInputKind.TEXT)) == null &&
                resolve(stroke, ShortcutContext(DesktopSection.Reports, inputKind = ShortcutInputKind.TEXT)) == null
        }
        val allowedInText = listOf(
            ShortcutStroke(ShortcutKey.F1),
            ShortcutStroke(ShortcutKey.I, ctrl = true),
            ShortcutStroke(ShortcutKey.E, ctrl = true),
            ShortcutStroke(ShortcutKey.R, ctrl = true),
            ShortcutStroke(ShortcutKey.T, ctrl = true),
            ShortcutStroke(ShortcutKey.F5),
        ).all { stroke ->
            val section = when (stroke.key) {
                ShortcutKey.R, ShortcutKey.T -> DesktopSection.Analytics
                else -> DesktopSection.Operations
            }
            resolve(stroke, ShortcutContext(section, inputKind = ShortcutInputKind.TEXT)) != null
        }
        add(
            ShortcutCheckResult(
                name = "text-input-guard",
                passed = blockedInText && allowedInText,
                details = "destructive and printable shortcuts blocked; navigation and operation creation allowed",
            ),
        )
        val reportGenerate = ShortcutInputKind.entries.all { inputKind ->
            resolve(
                ShortcutStroke(ShortcutKey.G, ctrl = true),
                ShortcutContext(DesktopSection.Reports, inputKind = inputKind),
            )?.id == ShortcutId.REPORT_GENERATE
        }
        add(ShortcutCheckResult("report-generate-all-inputs", reportGenerate, "Ctrl+G works with any focused input"))
        val analyticsInTextAndDate = listOf(
            ShortcutStroke(ShortcutKey.R, ctrl = true),
            ShortcutStroke(ShortcutKey.T, ctrl = true),
        ).all { stroke ->
            listOf(ShortcutInputKind.TEXT, ShortcutInputKind.DATE).all { inputKind ->
                resolve(stroke, ShortcutContext(DesktopSection.Analytics, inputKind = inputKind)) != null
            }
        }
        add(ShortcutCheckResult("analytics-text-and-date", analyticsInTextAndDate, "Ctrl+R/Ctrl+T work in text and date fields"))
        val distributionNavigationGuard = listOf(ShortcutStroke(ShortcutKey.UP), ShortcutStroke(ShortcutKey.DOWN)).all { stroke ->
            resolve(stroke, ShortcutContext(DesktopSection.Distribution)) != null &&
                resolve(stroke, ShortcutContext(DesktopSection.Distribution, inputKind = ShortcutInputKind.TEXT)) == null &&
                resolve(stroke, ShortcutContext(DesktopSection.Distribution, inputKind = ShortcutInputKind.DATE)) == null &&
                resolve(stroke, ShortcutContext(DesktopSection.Distribution, modalOpen = true)) == null
        }
        add(ShortcutCheckResult("distribution-navigation-guard", distributionNavigationGuard, "Distribution arrows work only outside inputs and modals"))
        val languageChord = ShortcutStroke(ShortcutKey.L, ctrl = true, shift = true)
        val languageChordEverywhere = DesktopSection.entries.all { section ->
            ShortcutInputKind.entries.all { inputKind ->
                resolve(languageChord, ShortcutContext(section, inputKind = inputKind))?.id == ShortcutId.CYCLE_LANGUAGE
            }
        } && resolve(
            languageChord,
            ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
        ) == null
        add(ShortcutCheckResult("language-chord", languageChordEverywhere, "Ctrl+Shift+L cycles the language outside dialogs"))
    }
}

data class ShortcutCheckResult(
    val name: String,
    val passed: Boolean,
    val details: String,
)

enum class ShortcutCommand {
    OperationIncome, OperationExpense, OperationTransfer,
    OperationEdit, OperationDelete, OperationDeleteAll,
    DashboardCreate, DashboardEdit, DashboardDelete,
    BudgetCreate, BudgetEdit, BudgetDelete,
    MandatoryCreate, MandatoryEdit, MandatoryDelete, MandatoryAddToRecords,
    DebtCreate, DebtPay, DebtWriteOff, DebtDelete,
    DistributionCreate, DistributionEdit, DistributionDelete,
}

class ShortcutController {
    private val modalDepth = mutableStateOf(0)
    private val command = mutableStateOf<ShortcutCommand?>(null)
    private val feedback = mutableStateOf<String?>(null)
    private data class OwnedModalKeyHandler(
        val owner: Any,
        val handler: (ShortcutStroke) -> Boolean,
    )

    private val modalKeyHandler = mutableStateOf<((ShortcutStroke) -> Boolean)?>(null)
    private val modalKeyHandlers = mutableStateListOf<OwnedModalKeyHandler>()
    private val queuedCommands = ArrayDeque<ShortcutCommand>()

    val focusTracker = ShortcutFocusTracker()
    val isModalOpen: Boolean get() = modalDepth.value > 0
    val pendingCommand: State<ShortcutCommand?> get() = command
    val shortcutFeedback: State<String?> get() = feedback
    val queued: List<ShortcutCommand> get() = queuedCommands.toList()

    fun request(command: ShortcutCommand) {
        if (queuedCommands.lastOrNull() == command) return
        queuedCommands.addLast(command)
        this.command.value = queuedCommands.first()
    }

    fun consume(command: ShortcutCommand): Boolean {
        if (queuedCommands.firstOrNull() != command) return false
        queuedCommands.removeFirst()
        this.command.value = queuedCommands.firstOrNull()
        return true
    }

    fun clearPending() {
        queuedCommands.clear()
        command.value = null
    }

    /**
     * Drops queued commands and reports the failure. Focus and overlay owners are kept on purpose:
     * they are maintained by focus events and disposal, and forgetting a still-focused field would
     * make the next keypress look idle and leak idle-only commands (`Delete`, `Enter`) into it.
     */
    fun recoverFromFailure(message: String) {
        clearPending()
        feedback.value = "Keyboard shortcut recovered: $message"
    }

    fun clearShortcutFeedback() {
        feedback.value = null
    }

    fun setModalKeyHandler(handler: ((ShortcutStroke) -> Boolean)?) {
        modalKeyHandler.value = handler
    }

    fun pushModalKeyHandler(owner: Any, handler: (ShortcutStroke) -> Boolean) {
        modalKeyHandlers.removeAll { it.owner == owner }
        modalKeyHandlers.add(OwnedModalKeyHandler(owner, handler))
    }

    fun popModalKeyHandler(owner: Any) {
        modalKeyHandlers.removeAll { it.owner == owner }
    }

    fun handleModalKey(
        stroke: ShortcutStroke,
        inputKind: ShortcutInputKind = ShortcutInputKind.NONE,
        hasOpenOverlay: Boolean = false,
    ): Boolean {
        if (inputKind != ShortcutInputKind.NONE || hasOpenOverlay) return false
        val handlers = modalKeyHandlers.toList().asReversed()
        handlers.forEach { owned ->
            if (owned.handler(stroke)) return true
        }
        return modalKeyHandler.value?.invoke(stroke) == true
    }

    fun openModal() { modalDepth.value += 1 }
    fun closeModal() { modalDepth.value = (modalDepth.value - 1).coerceAtLeast(0) }
}

val LocalShortcutController = compositionLocalOf<ShortcutController> { error("ShortcutController is not provided") }

@Composable
fun rememberShortcutController(): ShortcutController = remember { ShortcutController() }

@Composable
fun ProvideShortcutController(controller: ShortcutController, content: @Composable () -> Unit) {
    CompositionLocalProvider(
        LocalShortcutController provides controller,
        LocalShortcutFocusTracker provides controller.focusTracker,
        content = content,
    )
}

@Composable
fun DialogShortcutMarker() {
    val controller = LocalShortcutController.current
    DisposableEffect(controller) {
        controller.openModal()
        onDispose { controller.closeModal() }
    }
}

fun Modifier.shortcutKeyHandler(onKey: (ShortcutStroke) -> Boolean): Modifier = onKeyEvent { event ->
    if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
    event.toShortcutStroke()?.let(onKey) ?: false
}

internal expect fun KeyEvent.toShortcutKey(): ShortcutKey?

/**
 * Android apps in a window of Windows never get Alt+Right, and Windows beeps at every other stroke
 * with Alt. There the tabs have strokes with Ctrl as well.
 */
internal expect val TabsHaveCtrlStrokes: Boolean

fun KeyEvent.toShortcutStroke(): ShortcutStroke? {
    val shortcutKey = toShortcutKey() ?: return null
    return ShortcutStroke(
        shortcutKey,
        ctrl = isCtrlPressed,
        alt = isAltPressed,
        shift = isShiftPressed,
        meta = isMetaPressed,
    )
}

private val AllInputKinds = setOf(
    ShortcutInputKind.NONE,
    ShortcutInputKind.TEXT,
    ShortcutInputKind.DATE,
    ShortcutInputKind.LINK,
)

/** Alt+[key], and Ctrl+[ctrlKey] where the tabs have both. Ctrl with an arrow moves the caret by words. */
private fun MutableList<ShortcutBinding>.tabs(id: ShortcutId, label: String, key: ShortcutKey, ctrlKey: ShortcutKey, withCtrl: Boolean) {
    val alt = ShortcutBinding(id, label, ShortcutStroke(key, alt = true), ShortcutScope.GLOBAL, allowedInputKinds = AllInputKinds)
    add(alt)
    if (withCtrl) add(alt.copy(stroke = ShortcutStroke(ctrlKey, ctrl = true), second = true))
}

internal fun defaultShortcutBindings(tabsWithCtrl: Boolean = TabsHaveCtrlStrokes): List<ShortcutBinding> = buildList {
    add(ShortcutBinding(ShortcutId.HELP, "Show keyboard shortcuts", ShortcutStroke(ShortcutKey.F1), ShortcutScope.GLOBAL, allowedInputKinds = AllInputKinds))
    // `?` is a printable character: in a text field it must be typed, not open the help dialog.
    add(ShortcutBinding(ShortcutId.HELP, "Show keyboard shortcuts", ShortcutStroke(ShortcutKey.QUESTION, shift = true), ShortcutScope.GLOBAL))
    add(ShortcutBinding(ShortcutId.REFRESH_ALL, "Refresh all data", ShortcutStroke(ShortcutKey.F5), ShortcutScope.GLOBAL, allowedInputKinds = AllInputKinds))
    add(ShortcutBinding(ShortcutId.CYCLE_THEME, "Cycle theme mode", ShortcutStroke(ShortcutKey.D, ctrl = true, shift = true), ShortcutScope.GLOBAL, allowedInputKinds = AllInputKinds))
    add(ShortcutBinding(ShortcutId.CYCLE_LANGUAGE, "Cycle interface language", ShortcutStroke(ShortcutKey.L, ctrl = true, shift = true), ShortcutScope.GLOBAL, allowedInputKinds = AllInputKinds))
    listOf(
        ShortcutKey.DIGIT1 to DesktopSection.Operations,
        ShortcutKey.DIGIT2 to DesktopSection.Reports,
        ShortcutKey.DIGIT3 to DesktopSection.Analytics,
        ShortcutKey.DIGIT4 to DesktopSection.Dashboard,
        ShortcutKey.DIGIT5 to DesktopSection.Budget,
        ShortcutKey.DIGIT6 to DesktopSection.Debts,
        ShortcutKey.DIGIT7 to DesktopSection.Distribution,
        ShortcutKey.DIGIT8 to DesktopSection.Mandatory,
        ShortcutKey.DIGIT9 to DesktopSection.Settings,
    ).forEach { (key, section) ->
        tabs(ShortcutId.SWITCH_TAB, "Switch to ${section.label}", key, key, tabsWithCtrl)
    }
    tabs(ShortcutId.GO_BACK, "Back to the previous tab", ShortcutKey.LEFT, ShortcutKey.LEFT_BRACKET, tabsWithCtrl)
    tabs(ShortcutId.GO_FORWARD, "Forward to the next tab", ShortcutKey.RIGHT, ShortcutKey.RIGHT_BRACKET, tabsWithCtrl)
    tab(
        DesktopSection.Operations,
        ShortcutId.OPERATION_INCOME,
        "Create income",
        ShortcutStroke(ShortcutKey.I, ctrl = true),
        allowedInputKinds = AllInputKinds,
        allowInModal = true,
    )
    tab(
        DesktopSection.Operations,
        ShortcutId.OPERATION_EXPENSE,
        "Create expense",
        ShortcutStroke(ShortcutKey.E, ctrl = true),
        allowedInputKinds = AllInputKinds,
        allowInModal = true,
    )
    tab(
        DesktopSection.Operations,
        ShortcutId.OPERATION_TRANSFER,
        "Create transfer",
        ShortcutStroke(ShortcutKey.T, ctrl = true),
        allowedInputKinds = AllInputKinds,
    )
    tab(DesktopSection.Operations, ShortcutId.OPERATION_FIRST, "Select first operation", ShortcutStroke(ShortcutKey.HOME))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_LAST, "Select last operation", ShortcutStroke(ShortcutKey.END))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_DELETE, "Delete selected operation", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_DELETE_ALL, "Delete all operations", ShortcutStroke(ShortcutKey.DELETE, ctrl = true))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_EDIT, "Edit selected operation", ShortcutStroke(ShortcutKey.F2))
    tab(
        DesktopSection.Reports,
        ShortcutId.REPORT_GENERATE,
        "Generate report",
        ShortcutStroke(ShortcutKey.G, ctrl = true),
        allowedInputKinds = AllInputKinds,
    )
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_CSV, "Export CSV", ShortcutStroke(ShortcutKey.C, ctrl = true, shift = true))
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_XLSX, "Export XLSX", ShortcutStroke(ShortcutKey.X, ctrl = true, shift = true))
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_PDF, "Export PDF", ShortcutStroke(ShortcutKey.P, ctrl = true, shift = true))
    tab(
        DesktopSection.Analytics,
        ShortcutId.ANALYTICS_REFRESH,
        "Refresh analytics",
        ShortcutStroke(ShortcutKey.R, ctrl = true),
        allowedInputKinds = AllInputKinds,
    )
    tab(
        DesktopSection.Analytics,
        ShortcutId.ANALYTICS_TAG_MODE,
        "Toggle tag mode",
        ShortcutStroke(ShortcutKey.T, ctrl = true),
        allowedInputKinds = AllInputKinds,
    )
    tab(DesktopSection.Dashboard, ShortcutId.DASHBOARD_CREATE, "Create goal", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Dashboard, ShortcutId.DASHBOARD_EDIT, "Edit selected asset", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Dashboard, ShortcutId.DASHBOARD_DELETE, "Delete selected asset or goal", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_CREATE, "Create budget", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_EDIT, "Edit budget", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_DELETE, "Delete budget", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_PREVIOUS, "Select previous budget", ShortcutStroke(ShortcutKey.UP))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_PREVIOUS, "Select previous budget", ShortcutStroke(ShortcutKey.LEFT))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_NEXT, "Select next budget", ShortcutStroke(ShortcutKey.DOWN))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_NEXT, "Select next budget", ShortcutStroke(ShortcutKey.RIGHT))
    tab(DesktopSection.Mandatory, ShortcutId.MANDATORY_CREATE, "Create mandatory template", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Mandatory, ShortcutId.MANDATORY_EDIT, "Edit mandatory template", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Mandatory, ShortcutId.MANDATORY_DELETE, "Delete mandatory template", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Mandatory, ShortcutId.MANDATORY_ADD_TO_RECORDS, "Add mandatory template to records", ShortcutStroke(ShortcutKey.ENTER, ctrl = true))
    tab(DesktopSection.Debts, ShortcutId.DEBT_CREATE, "Create debt", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Debts, ShortcutId.DEBT_PAY, "Register debt payment", ShortcutStroke(ShortcutKey.P, ctrl = true))
    tab(DesktopSection.Debts, ShortcutId.DEBT_WRITE_OFF, "Write off debt", ShortcutStroke(ShortcutKey.W, ctrl = true))
    tab(DesktopSection.Debts, ShortcutId.DEBT_DELETE, "Delete debt", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Distribution, ShortcutId.DISTRIBUTION_CREATE, "Create distribution item", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Distribution, ShortcutId.DISTRIBUTION_EDIT, "Edit selected distribution node", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Distribution, ShortcutId.DISTRIBUTION_DELETE, "Delete selected distribution node", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Distribution, ShortcutId.DISTRIBUTION_PREVIOUS, "Select previous distribution node", ShortcutStroke(ShortcutKey.UP))
    tab(DesktopSection.Distribution, ShortcutId.DISTRIBUTION_NEXT, "Select next distribution node", ShortcutStroke(ShortcutKey.DOWN))
}

private fun MutableList<ShortcutBinding>.tab(
    section: DesktopSection,
    id: ShortcutId,
    label: String,
    stroke: ShortcutStroke,
    allowedInputKinds: Set<ShortcutInputKind> = setOf(ShortcutInputKind.NONE),
    allowInModal: Boolean = false,
) {
    add(
        ShortcutBinding(
            id = id,
            label = label,
            stroke = stroke,
            scope = ShortcutScope.TAB,
            section = section,
            allowedInputKinds = allowedInputKinds,
            allowInModal = allowInModal,
        ),
    )
}

private fun ShortcutBinding.scopeMatches(context: ShortcutContext): Boolean = when {
    scope == ShortcutScope.GLOBAL -> true
    scope == context.activeScope -> true
    context.modalOpen && allowInModal && scope == ShortcutScope.TAB -> true
    else -> false
}
