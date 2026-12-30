package app.ledgera.shortcuts

import app.ledgera.localization.AppLanguage
import app.ledgera.shell.DesktopSection
import java.awt.event.KeyEvent as AwtKeyEvent
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ShortcutsTest {
    private val registry = ShortcutRegistry()

    @Test
    fun `alt number follows navigation order`() {
        val section = registry.resolve(
            ShortcutStroke(ShortcutKey.DIGIT7, alt = true),
            ShortcutContext(DesktopSection.Operations),
        )
        assertNotNull(section)
        assertEquals(ShortcutId.SWITCH_TAB, section.id)
        assertEquals("Switch to Distribution", section.label)
    }

    @Test
    fun `tab shortcut is scoped to active section`() {
        assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.G, ctrl = true), ShortcutContext(DesktopSection.Reports, inputKind = ShortcutInputKind.DATE)))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.G, ctrl = true), ShortcutContext(DesktopSection.Analytics)))
    }

    @Test
    fun `enter on a figure is not a command of the tab`() {
        val enter = ShortcutStroke(ShortcutKey.ENTER)
        assertNotNull(registry.resolve(enter, ShortcutContext(DesktopSection.Budget)))
        assertNull(registry.resolve(enter, ShortcutContext(DesktopSection.Budget, inputKind = ShortcutInputKind.LINK)))
        val back = ShortcutStroke(ShortcutKey.LEFT, alt = true)
        assertNotNull(registry.resolve(back, ShortcutContext(DesktopSection.Budget, inputKind = ShortcutInputKind.LINK)))
    }

    @Test
    fun `help rows match the active tab scope`() {
        val rows = registry.activeHelpRows(ShortcutContext(DesktopSection.Operations))

        assertTrue(rows.any { it.id == ShortcutId.HELP })
        assertTrue(rows.any { it.id == ShortcutId.OPERATION_INCOME })
        assertFalse(rows.any { it.section == DesktopSection.Analytics })
    }

    @Test
    fun `help opened from a text field still lists idle commands`() {
        val rows = registry.activeHelpRows(helpShortcutContext(DesktopSection.Operations))

        assertTrue(rows.any { it.id == ShortcutId.OPERATION_DELETE })
        assertTrue(rows.any { it.id == ShortcutId.OPERATION_EDIT })
        assertFalse(rows.any { it.section == DesktopSection.Analytics })
    }

    @Test
    fun `shell focus is restored only when no field owns the keyboard`() {
        assertTrue(shouldRestoreShellFocus(isWindowFocused = true, modalOpen = false, inputKind = ShortcutInputKind.NONE))
        assertFalse(shouldRestoreShellFocus(isWindowFocused = false, modalOpen = false, inputKind = ShortcutInputKind.NONE))
        assertFalse(shouldRestoreShellFocus(isWindowFocused = true, modalOpen = true, inputKind = ShortcutInputKind.NONE))
        assertFalse(shouldRestoreShellFocus(isWindowFocused = true, modalOpen = false, inputKind = ShortcutInputKind.TEXT))
        assertFalse(shouldRestoreShellFocus(isWindowFocused = true, modalOpen = false, inputKind = ShortcutInputKind.DATE))
    }

    @Test
    fun `modal blocks global and tab shortcuts except operation creation`() {
        val context = ShortcutContext(DesktopSection.Operations, modalOpen = true)
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.F5), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.ENTER), context))
        assertEquals(ShortcutId.OPERATION_INCOME, registry.resolve(ShortcutStroke(ShortcutKey.I, ctrl = true), context)?.id)
        assertEquals(ShortcutId.OPERATION_EXPENSE, registry.resolve(ShortcutStroke(ShortcutKey.E, ctrl = true), context)?.id)
    }

    @Test
    fun `text input blocks destructive tab shortcuts but keeps help`() {
        val context = ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.TEXT)
        val date = ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.DATE)
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DELETE), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.ENTER), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.HOME), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.END), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.F2), context))
        assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.F1), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.QUESTION, shift = true), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.QUESTION, shift = true), date))
        assertEquals(
            ShortcutId.HELP,
            registry.resolve(ShortcutStroke(ShortcutKey.QUESTION, shift = true), ShortcutContext(DesktopSection.Operations))?.id,
        )
    }

    @Test
    fun `language chord is global in every input but blocked in dialogs`() {
        val stroke = ShortcutStroke(ShortcutKey.L, ctrl = true, shift = true)
        DesktopSection.entries.forEach { section ->
            ShortcutInputKind.entries.forEach { inputKind ->
                assertEquals(
                    ShortcutId.CYCLE_LANGUAGE,
                    registry.resolve(stroke, ShortcutContext(section, inputKind = inputKind))?.id,
                )
            }
        }
        assertNull(
            registry.resolve(
                stroke,
                ShortcutContext(DesktopSection.Operations, modalOpen = true, activeScope = ShortcutScope.DIALOG),
            ),
        )
        assertTrue(registry.activeHelpRows(helpShortcutContext(DesktopSection.Budget)).any { it.id == ShortcutId.CYCLE_LANGUAGE })
    }

    @Test
    fun `language shortcut cycles through every interface language`() {
        assertEquals(AppLanguage.ENGLISH, AppLanguage.RUSSIAN.next())
        assertEquals(AppLanguage.KAZAKH, AppLanguage.ENGLISH.next())
        assertEquals(AppLanguage.RUSSIAN, AppLanguage.KAZAKH.next())
    }

    @Test
    fun `date input blocks printable and destructive shortcuts`() {
        val operations = ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.DATE)
        val debts = ShortcutContext(DesktopSection.Debts, inputKind = ShortcutInputKind.DATE)
        val reports = ShortcutContext(DesktopSection.Reports, inputKind = ShortcutInputKind.DATE)

        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DELETE), operations))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.ENTER), operations))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.P, ctrl = true), debts))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.W, ctrl = true), debts))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.C, ctrl = true, shift = true), reports))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.X, ctrl = true, shift = true), reports))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.P, ctrl = true, shift = true), reports))
    }

    @Test
    fun `distribution navigation is only active outside inputs and modals`() {
        val none = ShortcutContext(DesktopSection.Distribution)
        val text = ShortcutContext(DesktopSection.Distribution, inputKind = ShortcutInputKind.TEXT)
        val date = ShortcutContext(DesktopSection.Distribution, inputKind = ShortcutInputKind.DATE)
        val modal = ShortcutContext(DesktopSection.Distribution, modalOpen = true)

        assertEquals(ShortcutId.DISTRIBUTION_PREVIOUS, registry.resolve(ShortcutStroke(ShortcutKey.UP), none)?.id)
        assertEquals(ShortcutId.DISTRIBUTION_NEXT, registry.resolve(ShortcutStroke(ShortcutKey.DOWN), none)?.id)
        listOf(text, date, modal).forEach { context ->
            assertNull(registry.resolve(ShortcutStroke(ShortcutKey.UP), context))
            assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DOWN), context))
            assertNull(registry.resolve(ShortcutStroke(ShortcutKey.ENTER), context))
            assertNull(registry.resolve(ShortcutStroke(ShortcutKey.F2), context))
            assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DELETE), context))
        }
    }

    @Test
    fun `report generation works with any focused input`() {
        val stroke = ShortcutStroke(ShortcutKey.G, ctrl = true)
        ShortcutInputKind.entries.forEach { inputKind ->
            assertEquals(
                ShortcutId.REPORT_GENERATE,
                registry.resolve(stroke, ShortcutContext(DesktopSection.Reports, inputKind = inputKind))?.id,
            )
        }
    }

    @Test
    fun `analytics refresh and tag mode work in text and date fields`() {
        listOf(ShortcutInputKind.TEXT, ShortcutInputKind.DATE).forEach { inputKind ->
            val context = ShortcutContext(DesktopSection.Analytics, inputKind = inputKind)
            assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.R, ctrl = true), context))
            assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.T, ctrl = true), context))
        }
    }

    @Test
    fun `on android the tabs have strokes with ctrl as well`() {
        val android = ShortcutRegistry(defaultShortcutBindings(tabsWithCtrl = true))
        assertTrue(android.selfCheck().all { it.passed })
        val typing = ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.TEXT)
        val strokes = mapOf(
            ShortcutStroke(ShortcutKey.LEFT_BRACKET, ctrl = true) to ShortcutId.GO_BACK,
            ShortcutStroke(ShortcutKey.RIGHT_BRACKET, ctrl = true) to ShortcutId.GO_FORWARD,
            ShortcutStroke(ShortcutKey.DIGIT2, ctrl = true) to ShortcutId.SWITCH_TAB,
            ShortcutStroke(ShortcutKey.RIGHT, alt = true) to ShortcutId.GO_FORWARD,
        )
        for ((stroke, id) in strokes) assertEquals(id, android.resolve(stroke, typing)?.id)
        // The desktop keeps its strokes.
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DIGIT2, ctrl = true), typing))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.LEFT_BRACKET, ctrl = true), typing))
    }

    @Test
    fun `alt arrows walk the tab history everywhere except in dialogs`() {
        val registry = ShortcutRegistry()
        val expected = mapOf(ShortcutKey.LEFT to ShortcutId.GO_BACK, ShortcutKey.RIGHT to ShortcutId.GO_FORWARD)
        for ((key, id) in expected) {
            val stroke = ShortcutStroke(key, alt = true)
            for (section in DesktopSection.entries) {
                for (inputKind in ShortcutInputKind.entries) {
                    assertEquals(id, registry.resolve(stroke, ShortcutContext(section, inputKind = inputKind))?.id)
                }
                assertNull(
                    registry.resolve(
                        stroke,
                        ShortcutContext(section, modalOpen = true, activeScope = ShortcutScope.DIALOG),
                    ),
                )
            }
        }
    }

    @Test
    fun `native key mapping handles digits and command keys`() {
        assertEquals(ShortcutKey.DIGIT1, nativeShortcutKey(AwtKeyEvent.VK_1))
        assertEquals(ShortcutKey.DIGIT7, nativeShortcutKey(AwtKeyEvent.VK_NUMPAD7))
        assertEquals(ShortcutKey.ESCAPE, nativeShortcutKey(AwtKeyEvent.VK_ESCAPE))
        assertEquals(ShortcutKey.I, nativeShortcutKey(AwtKeyEvent.VK_I))
        assertEquals(ShortcutKey.QUESTION, nativeShortcutKey(AwtKeyEvent.VK_SLASH))
        assertNull(nativeShortcutKey(AwtKeyEvent.VK_UNDEFINED))
    }

    @Test
    fun `cyrillic characters normalize to latin shortcut keys`() {
        assertEquals(ShortcutKey.I, characterShortcutKey('ш'))
        assertEquals(ShortcutKey.E, characterShortcutKey('У'))
        assertEquals(ShortcutKey.G, characterShortcutKey('п'))
        assertEquals(ShortcutKey.P, characterShortcutKey('З'))
        assertEquals(ShortcutKey.L, characterShortcutKey('Д'))
        assertEquals(ShortcutKey.QUESTION, characterShortcutKey('?'))
        assertNull(characterShortcutKey('ф'))
    }

    @Test
    fun `question mark follows the active layout character`() {
        assertEquals(ShortcutKey.QUESTION, layoutShortcutKey(AwtKeyEvent.VK_7, '?'))
        assertEquals(ShortcutKey.DIGIT7, layoutShortcutKey(AwtKeyEvent.VK_7, '&'))
        assertNull(layoutShortcutKey(AwtKeyEvent.VK_COMMA, ','))
    }

    @Test
    fun `desktop event maps shift seven question mark to help`() {
        val awtEvent = AwtKeyEvent(
            java.awt.Panel(),
            AwtKeyEvent.KEY_PRESSED,
            0L,
            AwtKeyEvent.SHIFT_DOWN_MASK,
            AwtKeyEvent.VK_7,
            '?',
        )
        val composeEvent = Class.forName("androidx.compose.ui.input.key.KeyEvent_desktopKt")
            .getMethod("toComposeEvent", AwtKeyEvent::class.java)
            .invoke(null, awtEvent)
        val mapper = Class.forName("app.ledgera.shortcuts.DesktopShortcutKeyMapperKt")
        val toShortcutKey = mapper.declaredMethods.first { it.name.startsWith("toShortcutKey") }
        val nativeEvent = composeEvent.javaClass.getMethod("getNativeEvent").invoke(composeEvent)

        assertEquals('?', (nativeEvent as AwtKeyEvent).keyChar)
        assertEquals(ShortcutKey.QUESTION, toShortcutKey.invoke(null, composeEvent))
    }


    @Test
    fun `active tab binding takes priority over global binding`() {
        val registry = ShortcutRegistry(
            listOf(
                ShortcutBinding(ShortcutId.HELP, "Global", ShortcutStroke(ShortcutKey.F1), ShortcutScope.GLOBAL),
                ShortcutBinding(
                    ShortcutId.REFRESH_ALL,
                    "Tab",
                    ShortcutStroke(ShortcutKey.F1),
                    ShortcutScope.TAB,
                    DesktopSection.Operations,
                ),
            ),
        )

        assertEquals(
            ShortcutId.REFRESH_ALL,
            registry.resolve(ShortcutStroke(ShortcutKey.F1), ShortcutContext(DesktopSection.Operations))?.id,
        )
        assertEquals(
            ShortcutId.HELP,
            registry.resolve(ShortcutStroke(ShortcutKey.F1), ShortcutContext(DesktopSection.Reports))?.id,
        )
    }

    @Test
    fun `registry self check passes`() {
        val failed = registry.selfCheck().filterNot { it.passed }
        assertTrue(failed.isEmpty(), failed.joinToString { "${it.name}: ${it.details}" })
    }

    @Test
    fun `commands are consumed in request order`() {
        val controller = ShortcutController()
        controller.request(ShortcutCommand.OperationIncome)
        controller.request(ShortcutCommand.OperationExpense)

        assertEquals(ShortcutCommand.OperationIncome, controller.pendingCommand.value)
        assertEquals(listOf(ShortcutCommand.OperationIncome, ShortcutCommand.OperationExpense), controller.queued)
        assertFalse(controller.consume(ShortcutCommand.OperationExpense))
        assertTrue(controller.consume(ShortcutCommand.OperationIncome))
        assertEquals(ShortcutCommand.OperationExpense, controller.pendingCommand.value)
        assertTrue(controller.consume(ShortcutCommand.OperationExpense))
        assertNull(controller.pendingCommand.value)
    }

    @Test
    fun `consecutive duplicate commands are coalesced`() {
        val controller = ShortcutController()
        controller.request(ShortcutCommand.OperationIncome)
        controller.request(ShortcutCommand.OperationIncome)

        assertEquals(listOf(ShortcutCommand.OperationIncome), controller.queued)
        assertTrue(controller.consume(ShortcutCommand.OperationIncome))
        assertNull(controller.pendingCommand.value)
    }

    @Test
    fun `focus tracker prefers date input and clears disposed owners`() {
        val tracker = ShortcutFocusTracker()
        val textOwner = Any()
        val dateOwner = Any()

        tracker.update(textOwner, ShortcutInputKind.TEXT, focused = true)
        assertEquals(ShortcutInputKind.TEXT, tracker.inputKind)
        tracker.update(dateOwner, ShortcutInputKind.DATE, focused = true)
        assertEquals(ShortcutInputKind.DATE, tracker.inputKind)
        tracker.clear(dateOwner)
        assertEquals(ShortcutInputKind.TEXT, tracker.inputKind)
        tracker.clear(textOwner)
        assertEquals(ShortcutInputKind.NONE, tracker.inputKind)
    }

    @Test
    fun `focus tracker blocks form navigation while an overlay is open`() {
        val tracker = ShortcutFocusTracker()
        val owner = Any()

        assertFalse(tracker.hasOpenOverlay)
        tracker.updateOverlay(owner, true)
        assertTrue(tracker.hasOpenOverlay)
        tracker.updateOverlay(owner, false)
        assertFalse(tracker.hasOpenOverlay)
        tracker.updateOverlay(owner, true)
        tracker.clearAll()
        assertFalse(tracker.hasOpenOverlay)
    }

    @Test
    fun `modal lifecycle returns to the global keyboard state`() {
        val controller = ShortcutController()

        controller.openModal()
        assertTrue(controller.isModalOpen)
        controller.closeModal()

        assertFalse(controller.isModalOpen)
        assertTrue(controller.queued.isEmpty())
    }

    @Test
    fun `clearing pending commands drops stale actions after context change`() {
        val controller = ShortcutController()
        controller.request(ShortcutCommand.BudgetCreate)
        controller.clearPending()

        assertNull(controller.pendingCommand.value)
        assertTrue(controller.queued.isEmpty())
    }

    @Test
    fun `dispatcher records resolved and unresolved strokes`() {
        val dispatcher = ShortcutDispatcher(registry)
        val traces = mutableListOf<ShortcutTraceEntry>()

        val handled = dispatcher.dispatch(
            stroke = ShortcutStroke(ShortcutKey.F1),
            context = ShortcutContext(DesktopSection.Operations),
            rawKey = "F1",
            trace = traces::add,
        ) { binding, _ ->
            assertEquals(ShortcutId.HELP, binding.id)
            true
        }
        val ignored = dispatcher.dispatch(
            stroke = ShortcutStroke(ShortcutKey.DELETE),
            context = ShortcutContext(DesktopSection.Operations, inputKind = ShortcutInputKind.TEXT),
            rawKey = "Delete",
            trace = traces::add,
        ) { _, _ -> error("blocked shortcut must not run") }

        assertTrue(handled)
        assertFalse(ignored)
        assertTrue(traces.first().handled)
        assertEquals(ShortcutId.HELP, traces.first().binding?.id)
        assertFalse(traces.last().handled)
        assertNull(traces.last().binding)
    }

    @Test
    fun `dispatcher returns false when resolved action declines`() {
        val dispatcher = ShortcutDispatcher(registry)
        val traces = mutableListOf<ShortcutTraceEntry>()

        val handled = dispatcher.dispatch(
            stroke = ShortcutStroke(ShortcutKey.F1),
            context = ShortcutContext(DesktopSection.Operations),
            rawKey = "F1",
            trace = traces::add,
        ) { _, _ -> false }

        assertFalse(handled)
        assertEquals(ShortcutId.HELP, traces.single().binding?.id)
        assertFalse(traces.single().handled)
        assertNotNull(traces.single().failure)
    }

    @Test
    fun `dialog Enter is handled by the form layer, not a registry binding`() {
        assertNull(
            registry.resolve(
                ShortcutStroke(ShortcutKey.ENTER),
                ShortcutContext(
                    DesktopSection.Operations,
                    modalOpen = true,
                    activeScope = ShortcutScope.DIALOG,
                ),
            ),
        )
    }

    @Test
    fun `dispatcher recovers and traces handler failures`() {
        val dispatcher = ShortcutDispatcher(registry)
        val traces = mutableListOf<ShortcutTraceEntry>()
        var recovery: String? = null

        assertFalse(
            dispatcher.dispatch(
                stroke = ShortcutStroke(ShortcutKey.F1),
                context = ShortcutContext(DesktopSection.Operations),
                rawKey = "F1",
                trace = traces::add,
                onFailure = { recovery = it },
            ) { _, _ -> error("synthetic failure") },
        )

        assertNotNull(recovery)
        assertFalse(traces.single().handled)
        assertNotNull(traces.single().failure)
    }

    @Test
    fun `modal key handler works without focus inside the dialog`() {
        val controller = ShortcutController()
        val handled = mutableListOf<ShortcutKey>()

        assertFalse(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
        controller.setModalKeyHandler { stroke ->
            handled += stroke.key
            stroke.key == ShortcutKey.ESCAPE || stroke.key == ShortcutKey.ENTER
        }

        assertTrue(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
        assertTrue(controller.handleModalKey(ShortcutStroke(ShortcutKey.ENTER)))
        assertFalse(controller.handleModalKey(ShortcutStroke(ShortcutKey.UP)))
        assertEquals(listOf(ShortcutKey.ESCAPE, ShortcutKey.ENTER, ShortcutKey.UP), handled)

        controller.setModalKeyHandler(null)
        assertFalse(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
    }

    @Test
    fun `owned modal key handlers are stacked and popped by owner`() {
        val controller = ShortcutController()
        val first = Any()
        val second = Any()
        val handled = mutableListOf<String>()

        controller.pushModalKeyHandler(first) { stroke ->
            handled += "first:${stroke.key}"
            stroke.key == ShortcutKey.ESCAPE
        }
        controller.pushModalKeyHandler(second) { stroke ->
            handled += "second:${stroke.key}"
            stroke.key == ShortcutKey.ENTER
        }

        assertTrue(controller.handleModalKey(ShortcutStroke(ShortcutKey.ENTER)))
        assertEquals(listOf("second:ENTER"), handled)

        controller.popModalKeyHandler(second)
        assertTrue(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
        assertEquals(listOf("second:ENTER", "first:ESCAPE"), handled)

        controller.popModalKeyHandler(first)
        assertFalse(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
    }

    @Test
    fun `modal fallback is disabled while typing or an overlay is open`() {
        val controller = ShortcutController()
        var invocations = 0
        controller.setModalKeyHandler {
            invocations += 1
            true
        }

        assertFalse(
            controller.handleModalKey(
                stroke = ShortcutStroke(ShortcutKey.ENTER),
                inputKind = ShortcutInputKind.TEXT,
            ),
        )
        assertFalse(
            controller.handleModalKey(
                stroke = ShortcutStroke(ShortcutKey.ESCAPE),
                inputKind = ShortcutInputKind.DATE,
            ),
        )
        assertFalse(
            controller.handleModalKey(
                stroke = ShortcutStroke(ShortcutKey.ESCAPE),
                inputKind = ShortcutInputKind.NONE,
                hasOpenOverlay = true,
            ),
        )
        assertEquals(0, invocations)

        assertTrue(controller.handleModalKey(ShortcutStroke(ShortcutKey.ESCAPE)))
        assertEquals(1, invocations)
    }

    @Test
    fun `controller recovery clears stale commands and exposes feedback`() {
        val controller = ShortcutController()
        controller.request(ShortcutCommand.BudgetCreate)
        controller.recoverFromFailure("IllegalStateException while handling BUDGET_CREATE")

        assertTrue(controller.queued.isEmpty())
        assertNull(controller.pendingCommand.value)
        assertTrue(controller.shortcutFeedback.value.orEmpty().contains("Keyboard shortcut recovered"))
        controller.clearShortcutFeedback()
        assertNull(controller.shortcutFeedback.value)
    }

    @Test
    fun `controller recovery keeps the focused field and open overlay`() {
        val controller = ShortcutController()
        val field = Any()
        val overlay = Any()
        controller.focusTracker.update(field, ShortcutInputKind.TEXT, focused = true)
        controller.focusTracker.updateOverlay(overlay, open = true)

        controller.recoverFromFailure("IllegalStateException while handling OPERATION_EDIT")

        assertEquals(ShortcutInputKind.TEXT, controller.focusTracker.inputKind)
        assertTrue(controller.focusTracker.hasOpenOverlay)
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DELETE), ShortcutContext(DesktopSection.Operations, inputKind = controller.focusTracker.inputKind)))
    }
}
