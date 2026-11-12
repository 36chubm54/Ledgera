package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import app.ledgera.shell.DesktopSection

enum class ShortcutKey {
    F1, F2, F5, QUESTION, DIGIT1, DIGIT2, DIGIT3, DIGIT4, DIGIT5, DIGIT6, DIGIT7, DIGIT8, DIGIT9,
    ENTER, DELETE, HOME, END, I, E, G, R, T, P, W, C, X, D, L,
}

data class ShortcutStroke(
    val key: ShortcutKey,
    val ctrl: Boolean = false,
    val alt: Boolean = false,
    val shift: Boolean = false,
)

enum class ShortcutScope { GLOBAL, TAB, DIALOG, FORM }

enum class ShortcutId {
    HELP, REFRESH_ALL, SWITCH_TAB, CYCLE_THEME,
    OPERATION_INCOME, OPERATION_EXPENSE, OPERATION_FIRST, OPERATION_LAST,
    OPERATION_DELETE, OPERATION_DELETE_ALL, OPERATION_EDIT, OPERATION_SAVE,
    REPORT_GENERATE, REPORT_EXPORT_CSV, REPORT_EXPORT_XLSX, REPORT_EXPORT_PDF,
    ANALYTICS_REFRESH, ANALYTICS_TAG_MODE,
    BUDGET_CREATE, BUDGET_EDIT, BUDGET_DELETE,
    MANDATORY_CREATE, MANDATORY_EDIT, MANDATORY_DELETE, MANDATORY_ADD_TO_RECORDS,
    DEBT_CREATE, DEBT_PAY, DEBT_WRITE_OFF, DEBT_DELETE,
    DISTRIBUTION_CREATE, DISTRIBUTION_EDIT, DISTRIBUTION_DELETE,
}

data class ShortcutBinding(
    val id: ShortcutId,
    val label: String,
    val stroke: ShortcutStroke,
    val scope: ShortcutScope,
    val section: DesktopSection? = null,
    val allowInTextInput: Boolean = false,
)

data class ShortcutContext(
    val section: DesktopSection,
    val modalOpen: Boolean = false,
    val textInputFocused: Boolean = false,
)

data class ShortcutTraceEntry(
    val rawKey: String?,
    val stroke: ShortcutStroke?,
    val context: ShortcutContext,
    val binding: ShortcutBinding?,
    val handled: Boolean,
)

typealias ShortcutTraceSink = (ShortcutTraceEntry) -> Unit

class ShortcutRegistry(
    val bindings: List<ShortcutBinding> = defaultShortcutBindings(),
) {
    init {
        val conflicts = bindings.groupBy { it.stroke to it.section }.filterValues { it.size > 1 }
        check(conflicts.isEmpty()) { "Conflicting shortcut bindings: ${conflicts.keys}" }
    }

    fun resolve(stroke: ShortcutStroke, context: ShortcutContext): ShortcutBinding? = bindings.firstOrNull { binding ->
        binding.stroke == stroke &&
            (binding.section == null || binding.section == context.section) &&
            (!context.modalOpen || binding.scope == ShortcutScope.DIALOG) &&
            (!context.textInputFocused || binding.allowInTextInput)
    }

    fun helpRows(): List<ShortcutBinding> = bindings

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
            val resolved = resolve(binding.stroke, ShortcutContext(section = section))
            add(
                ShortcutCheckResult(
                    name = "binding:${binding.id}:${binding.stroke}",
                    passed = resolved?.id == binding.id,
                    details = resolved?.label ?: "not resolved in ${section.label}",
                ),
            )
        }
        val modalBlocked = resolve(
            ShortcutStroke(ShortcutKey.F5),
            ShortcutContext(DesktopSection.Operations, modalOpen = true),
        ) == null && resolve(
            ShortcutStroke(ShortcutKey.DELETE),
            ShortcutContext(DesktopSection.Operations, modalOpen = true),
        ) == null
        add(ShortcutCheckResult("modal-blocks-global-and-tab", modalBlocked, "modal context"))
        val textInputGuard = resolve(
            ShortcutStroke(ShortcutKey.DELETE),
            ShortcutContext(DesktopSection.Operations, textInputFocused = true),
        ) == null && resolve(
            ShortcutStroke(ShortcutKey.F1),
            ShortcutContext(DesktopSection.Operations, textInputFocused = true),
        )?.id == ShortcutId.HELP
        add(ShortcutCheckResult("text-input-guard", textInputGuard, "destructive commands blocked, help allowed"))
        val reservedLanguageChord = bindings.none {
            it.stroke == ShortcutStroke(ShortcutKey.L, ctrl = true, shift = true)
        }
        add(ShortcutCheckResult("reserved-language-chord", reservedLanguageChord, "Ctrl+Shift+L is inactive"))
    }
}

data class ShortcutCheckResult(
    val name: String,
    val passed: Boolean,
    val details: String,
)

enum class ShortcutCommand {
    OperationIncome, OperationExpense,
    OperationEdit, OperationDelete, OperationDeleteAll,
    BudgetCreate, BudgetEdit, BudgetDelete,
    MandatoryCreate, MandatoryEdit, MandatoryDelete, MandatoryAddToRecords,
    DebtCreate, DebtPay, DebtWriteOff, DebtDelete,
    DistributionCreate, DistributionEdit, DistributionDelete,
}

class ShortcutController {
    private val modalDepth = mutableStateOf(0)
    private val command = mutableStateOf<ShortcutCommand?>(null)

    val isModalOpen: Boolean get() = modalDepth.value > 0
    val pendingCommand: State<ShortcutCommand?> get() = command

    fun request(command: ShortcutCommand) {
        this.command.value = command
    }

    fun consume(command: ShortcutCommand): Boolean {
        if (this.command.value != command) return false
        this.command.value = null
        return true
    }

    fun clearPending() {
        command.value = null
    }

    fun openModal() { modalDepth.value += 1 }
    fun closeModal() { modalDepth.value = (modalDepth.value - 1).coerceAtLeast(0) }
}

val LocalShortcutController = compositionLocalOf<ShortcutController> { error("ShortcutController is not provided") }

@Composable
fun rememberShortcutController(): ShortcutController = remember { ShortcutController() }

@Composable
fun ProvideShortcutController(controller: ShortcutController, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalShortcutController provides controller, content = content)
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

fun KeyEvent.toShortcutStroke(): ShortcutStroke? {
    val shortcutKey = when {
        key == Key.F1 -> ShortcutKey.F1
        key == Key.F2 -> ShortcutKey.F2
        key == Key.F5 -> ShortcutKey.F5
        key == Key.Slash && isShiftPressed -> ShortcutKey.QUESTION
        key == Key.One -> ShortcutKey.DIGIT1
        key == Key.Two -> ShortcutKey.DIGIT2
        key == Key.Three -> ShortcutKey.DIGIT3
        key == Key.Four -> ShortcutKey.DIGIT4
        key == Key.Five -> ShortcutKey.DIGIT5
        key == Key.Six -> ShortcutKey.DIGIT6
        key == Key.Seven -> ShortcutKey.DIGIT7
        key == Key.Eight -> ShortcutKey.DIGIT8
        key == Key.Nine -> ShortcutKey.DIGIT9
        key == Key.Enter -> ShortcutKey.ENTER
        key == Key.Delete -> ShortcutKey.DELETE
        key == Key.MoveHome -> ShortcutKey.HOME
        key == Key.MoveEnd -> ShortcutKey.END
        key == Key.I -> ShortcutKey.I
        key == Key.E -> ShortcutKey.E
        key == Key.G -> ShortcutKey.G
        key == Key.R -> ShortcutKey.R
        key == Key.T -> ShortcutKey.T
        key == Key.P -> ShortcutKey.P
        key == Key.W -> ShortcutKey.W
        key == Key.C -> ShortcutKey.C
        key == Key.X -> ShortcutKey.X
        key == Key.D -> ShortcutKey.D
        key == Key.L -> ShortcutKey.L
        else -> return null
    }
    return ShortcutStroke(shortcutKey, ctrl = isCtrlPressed, alt = isAltPressed, shift = isShiftPressed)
}

private fun defaultShortcutBindings(): List<ShortcutBinding> = buildList {
    add(ShortcutBinding(ShortcutId.HELP, "Show keyboard shortcuts", ShortcutStroke(ShortcutKey.F1), ShortcutScope.GLOBAL, allowInTextInput = true))
    add(ShortcutBinding(ShortcutId.HELP, "Show keyboard shortcuts", ShortcutStroke(ShortcutKey.QUESTION, shift = true), ShortcutScope.GLOBAL, allowInTextInput = true))
    add(ShortcutBinding(ShortcutId.REFRESH_ALL, "Refresh all data", ShortcutStroke(ShortcutKey.F5), ShortcutScope.GLOBAL, allowInTextInput = true))
    add(ShortcutBinding(ShortcutId.CYCLE_THEME, "Cycle theme mode", ShortcutStroke(ShortcutKey.D, ctrl = true, shift = true), ShortcutScope.GLOBAL, allowInTextInput = true))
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
        add(ShortcutBinding(ShortcutId.SWITCH_TAB, "Switch to ${section.label}", ShortcutStroke(key, alt = true), ShortcutScope.GLOBAL, allowInTextInput = true))
    }
    tab(DesktopSection.Operations, ShortcutId.OPERATION_INCOME, "Create income", ShortcutStroke(ShortcutKey.I, ctrl = true))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_EXPENSE, "Create expense", ShortcutStroke(ShortcutKey.E, ctrl = true))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_FIRST, "Select first operation", ShortcutStroke(ShortcutKey.HOME))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_LAST, "Select last operation", ShortcutStroke(ShortcutKey.END))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_DELETE, "Delete selected operation", ShortcutStroke(ShortcutKey.DELETE))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_DELETE_ALL, "Delete all operations", ShortcutStroke(ShortcutKey.DELETE, ctrl = true))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_EDIT, "Edit selected operation", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Operations, ShortcutId.OPERATION_SAVE, "Save operation", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Reports, ShortcutId.REPORT_GENERATE, "Generate report", ShortcutStroke(ShortcutKey.G, ctrl = true))
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_CSV, "Export CSV", ShortcutStroke(ShortcutKey.C, ctrl = true, shift = true))
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_XLSX, "Export XLSX", ShortcutStroke(ShortcutKey.X, ctrl = true, shift = true))
    tab(DesktopSection.Reports, ShortcutId.REPORT_EXPORT_PDF, "Export PDF", ShortcutStroke(ShortcutKey.P, ctrl = true, shift = true))
    tab(DesktopSection.Analytics, ShortcutId.ANALYTICS_REFRESH, "Refresh analytics", ShortcutStroke(ShortcutKey.R, ctrl = true))
    tab(DesktopSection.Analytics, ShortcutId.ANALYTICS_TAG_MODE, "Toggle tag mode", ShortcutStroke(ShortcutKey.T, ctrl = true))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_CREATE, "Create budget", ShortcutStroke(ShortcutKey.ENTER))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_EDIT, "Edit budget", ShortcutStroke(ShortcutKey.F2))
    tab(DesktopSection.Budget, ShortcutId.BUDGET_DELETE, "Delete budget", ShortcutStroke(ShortcutKey.DELETE))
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
}

private fun MutableList<ShortcutBinding>.tab(section: DesktopSection, id: ShortcutId, label: String, stroke: ShortcutStroke) {
    add(ShortcutBinding(id, label, stroke, ShortcutScope.TAB, section))
}
