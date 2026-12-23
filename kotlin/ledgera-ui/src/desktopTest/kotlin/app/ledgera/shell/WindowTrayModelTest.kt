package app.ledgera.shell

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class WindowTrayModelTest {
    @Test
    fun theFirstCloseAsksAndRemembersHiding() {
        val store = FakeTrayStore()
        val model = WindowTrayModel(store, available = true)
        assertFalse(model.state.value.iconVisible)

        model.requestClose(canHide = true)
        assertEquals(CloseQuestion.HideOrExit, model.state.value.question)
        assertFalse(model.state.value.hidden)
        model.answerFirstClose(hide = true)
        assertTrue(model.state.value.hidden)
        assertTrue(model.state.value.iconVisible)
        assertFalse(model.state.value.exiting)

        val restarted = WindowTrayModel(store, available = true)
        restarted.requestClose(canHide = true)
        assertNull(restarted.state.value.question)
        assertTrue(restarted.state.value.hidden)
    }

    @Test
    fun closingTheAppIsRememberedToo() {
        val store = FakeTrayStore()
        val model = WindowTrayModel(store, available = true)
        model.requestClose(canHide = true)
        model.answerFirstClose(hide = false)
        assertTrue(model.state.value.exiting)

        val restarted = WindowTrayModel(store, available = true)
        restarted.requestClose(canHide = true)
        assertNull(restarted.state.value.question)
        assertTrue(restarted.state.value.exiting)
    }

    @Test
    fun aDismissedQuestionIsAskedAgain() {
        val model = WindowTrayModel(FakeTrayStore(), available = true)
        model.requestClose(canHide = true)
        model.dismissQuestion()
        assertFalse(model.state.value.hidden || model.state.value.exiting)

        model.requestClose(canHide = true)
        assertEquals(CloseQuestion.HideOrExit, model.state.value.question)
    }

    @Test
    fun theSettingAnswersTheQuestion() {
        val model = WindowTrayModel(FakeTrayStore(), available = true)
        model.setHideOnClose(true)
        model.setHideOnClose(false)

        model.requestClose(canHide = true)

        assertNull(model.state.value.question)
        assertTrue(model.state.value.exiting)
    }

    @Test
    fun closeQuitsWithoutATrayOrALedger() {
        val store = FakeTrayStore(hide = true, asked = true)
        val noTray = WindowTrayModel(store, available = false)
        assertFalse(noTray.state.value.iconVisible)
        noTray.requestClose(canHide = true)
        assertTrue(noTray.state.value.exiting)

        val starting = WindowTrayModel(store, available = true)
        starting.requestClose(canHide = false)
        assertTrue(starting.state.value.exiting)
    }

    @Test
    fun exitAsksOnlyAboutUnsavedInput() {
        val model = WindowTrayModel(FakeTrayStore(hide = true, asked = true), available = true)
        model.requestClose(canHide = true)
        model.unsavedInput = true
        model.requestExit()

        // The form comes back on screen, so that the user sees what would be lost.
        assertFalse(model.state.value.hidden)
        assertEquals(CloseQuestion.UnsavedInput, model.state.value.question)
        assertFalse(model.state.value.exiting)
        model.dismissQuestion()
        assertFalse(model.state.value.exiting)

        model.unsavedInput = false
        model.requestExit()
        assertTrue(model.state.value.exiting)
    }

    @Test
    fun aMenuCommandShowsTheWindow() {
        val model = WindowTrayModel(FakeTrayStore(hide = true, asked = true), available = true)
        model.requestClose(canHide = true)

        model.show(TrayCommand.AddExpense)
        // The click that opened the menu item may also count as a click on the icon.
        model.show()

        assertFalse(model.state.value.hidden)
        assertEquals(TrayCommand.AddExpense, model.state.value.command)
        assertEquals(2, model.state.value.shownVersion)
        model.commandHandled()
        assertNull(model.state.value.command)
    }

    @Test
    fun aRefusedIconBringsTheWindowBack() {
        val model = WindowTrayModel(FakeTrayStore(hide = true, asked = true), available = true)
        model.requestClose(canHide = true)

        model.trayUnavailable()

        assertFalse(model.state.value.hidden)
        assertFalse(model.state.value.iconVisible)
        assertEquals(1, model.state.value.shownVersion)
    }
}

private class FakeTrayStore(private var hide: Boolean = false, private var asked: Boolean = false) : TraySettingsStore {
    override fun hideOnClose(): Boolean = hide
    override fun setHideOnClose(enabled: Boolean) { hide = enabled }
    override fun closeAsked(): Boolean = asked
    override fun setCloseAsked() { asked = true }
}
