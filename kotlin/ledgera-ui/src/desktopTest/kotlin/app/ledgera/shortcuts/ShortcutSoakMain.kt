package app.ledgera.shortcuts

import app.ledgera.shell.DesktopSection
import java.io.File
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * Exercises the platform-independent dispatcher continuously without opening a second UI window.
 * Use the real desktop trace for end-to-end input; this runner isolates long-lived routing state.
 */
fun main() {
    val seconds = System.getProperty("ledgera.hotkeys.soak.seconds")
        ?.toLongOrNull()
        ?.coerceIn(1, 86_400)
        ?: 3_600L
    val reportPath = System.getProperty("ledgera.hotkeys.soak.report")
        ?.takeIf(String::isNotBlank)
        ?.let(::File)
    val registry = ShortcutRegistry()
    val dispatcher = ShortcutDispatcher(registry)
    val start = TimeSource.Monotonic.markNow()
    val deadline = seconds.seconds
    var iterations = 0L
    var lastProgress = 0L

    while (start.elapsedNow() < deadline) {
        runCycle(dispatcher)
        iterations += 1
        val elapsed = start.elapsedNow().inWholeSeconds
        if (elapsed >= lastProgress + 10) {
            println("hotkey soak: ${elapsed}s, cycles=$iterations")
            lastProgress = elapsed
        }
    }

    val result = "PASS\tdurationSeconds=${start.elapsedNow().inWholeSeconds}\tcycles=$iterations"
    println(result)
    reportPath?.let { report ->
        report.parentFile?.mkdirs()
        report.writeText(result + System.lineSeparator())
    }
}

private fun runCycle(dispatcher: ShortcutDispatcher) {
    val trace = mutableListOf<ShortcutTraceEntry>()
    fun dispatch(
        stroke: ShortcutStroke,
        context: ShortcutContext,
        expected: ShortcutId? = null,
    ) {
        val handled = dispatcher.dispatch(stroke, context, trace = trace::add) { binding, _ ->
            check(expected == null || binding.id == expected) {
                "Expected $expected, got ${binding.id}"
            }
            true
        }
        check(handled) { "Expected handled shortcut for $stroke in $context" }
    }

    val operations = ShortcutContext(DesktopSection.Operations)
    dispatch(ShortcutStroke(ShortcutKey.F1), operations, ShortcutId.HELP)
    dispatch(ShortcutStroke(ShortcutKey.F5), operations, ShortcutId.REFRESH_ALL)
    dispatch(ShortcutStroke(ShortcutKey.DIGIT9, alt = true), operations, ShortcutId.SWITCH_TAB)
    dispatch(ShortcutStroke(ShortcutKey.I, ctrl = true), operations, ShortcutId.OPERATION_INCOME)
    dispatch(ShortcutStroke(ShortcutKey.E, ctrl = true), operations, ShortcutId.OPERATION_EXPENSE)
    dispatch(ShortcutStroke(ShortcutKey.QUESTION, shift = true), operations, ShortcutId.HELP)

    val analyticsText = ShortcutContext(DesktopSection.Analytics, inputKind = ShortcutInputKind.TEXT)
    dispatch(ShortcutStroke(ShortcutKey.R, ctrl = true), analyticsText, ShortcutId.ANALYTICS_REFRESH)
    dispatch(ShortcutStroke(ShortcutKey.T, ctrl = true), analyticsText, ShortcutId.ANALYTICS_TAG_MODE)

    val modal = ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG)
    check(dispatcher.registry.resolve(ShortcutStroke(ShortcutKey.F5), modal) == null)
    dispatch(ShortcutStroke(ShortcutKey.I, ctrl = true), modal, ShortcutId.OPERATION_INCOME)

    val form = modal.copy(activeScope = ShortcutScope.FORM)
    dispatch(ShortcutStroke(ShortcutKey.ENTER), form, ShortcutId.OPERATION_SAVE)
    check(trace.none { it.failure != null }) { "Unexpected failure in soak cycle: $trace" }
}
