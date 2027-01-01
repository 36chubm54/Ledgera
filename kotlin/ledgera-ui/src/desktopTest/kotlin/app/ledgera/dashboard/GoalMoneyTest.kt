package app.ledgera.dashboard

import app.ledgera.model.DashboardGoal
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.model.WalletOption
import app.ledgera.model.money
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** A goal counts the wallets and assets chosen for it, and says which. */
class GoalMoneyTest {
    private val engine = FakeDashboardEngine(
        listOf(asset(1, "Deposit"), asset(2, "Old car").copy(isActive = false)),
        listOf(WalletOption(1, "Card", "KZT"), WalletOption(2, "Dollars", "USD", money("4800.00"), ownBalance = money("10.00", "USD"))),
    )
    private val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

    private fun goalOf(title: String, money: GoalMoney? = null, note: String = ""): DashboardGoal {
        viewModel.createGoal(GoalRequest(title, "100", "KZT", null, note, money))
        return snapshot().goals.last()
    }

    private fun snapshot() = viewModel.state.value.snapshot!!

    @Test
    fun theFormShowsWhatTheMarkedMoneyComesToAndSavesIt() {
        val goal = goalOf("Flat", note = "Mortgage")
        inFormScene({ GoalDialog(goal, viewModel) {} }) {
            assertTrue(shows("Edit goal"))
            assertTrue(shows("Saved up: 0"))
            assertFalse(shows("Old car"))
            click("Card")
            click("Deposit")
            assertTrue(shows("Saved up: 11"))
            click("Card")
            assertTrue(shows("Saved up: 10"))
            click("Dollars")
            click("Save")
        }
        assertEquals(GoalMoney(listOf(2), listOf(1)), engine.updatedGoal?.money)
        // The form has no field for the note: it must not lose it.
        assertEquals("Mortgage", engine.updatedGoal?.note)
    }

    @Test
    fun moneyOfAnotherGoalIsNamedButNotForbidden() {
        goalOf("Car", GoalMoney(listOf(1), emptyList()))
        inFormScene({ GoalDialog(null, viewModel) {} }) {
            assertTrue(shows("Already chosen for \"Car\": both goals will count this money"))
            type("Flat", field = 0)
            type("500", field = 1)
            click("Card")
            click("Save")
        }
        assertEquals(listOf(1L), snapshot().goals.last().money?.walletIds)
    }

    @Test
    fun aGoalDoesNotWarnAboutItself() {
        val goal = goalOf("Car", GoalMoney(listOf(1), emptyList()))
        inFormScene({ GoalDialog(goal, viewModel) {} }) { assertFalse(shows("Already chosen")) }
    }

    @Test
    fun anInactiveAssetThatWasChosenCanBeUnmarked() {
        val goal = goalOf("Car", GoalMoney(emptyList(), listOf(2)))
        inFormScene({ GoalDialog(goal, viewModel) {} }) {
            click("Old car")
            click("Save")
        }
        assertTrue(engine.updatedGoal != null)
        assertNull(engine.updatedGoal?.money)
    }

    @Test
    fun aNewTitleKeepsTheChoiceWhenTheChosenWalletIsGone() {
        val gone = goalOf("Lost", GoalMoney(emptyList(), emptyList()))
        inFormScene({ GoalDialog(gone, viewModel) {} }) {
            assertTrue(shows("Choose others"))
            assertFalse(shows("With nothing marked"))
            type("Found", field = 0)
            click("Save")
        }
        assertEquals(GoalMoney(emptyList(), emptyList()), engine.updatedGoal?.money)
        // One of two is switched off: it counts again once it is back.
        val partly = goalOf("Partly", GoalMoney(listOf(1, 9), emptyList()))
        inFormScene({ GoalDialog(partly, viewModel) {} }) {
            type("Half", field = 0)
            click("Save")
        }
        assertEquals(GoalMoney(listOf(1, 9), emptyList()), engine.updatedGoal?.money)
    }

    @Test
    fun anotherChoiceTakesThePlaceOfAWalletThatIsGone() {
        val gone = goalOf("Lost", GoalMoney(listOf(9), emptyList()))
        inFormScene({ GoalDialog(gone, viewModel) {} }) {
            click("Card")
            assertTrue(shows("With nothing marked"))
            click("Save")
        }
        assertEquals(GoalMoney(listOf(1), emptyList()), engine.updatedGoal?.money)
    }

    @Test
    fun aGoalInTheCurrencyOfAWalletShowsItsOwnAmount() {
        inFormScene({ GoalDialog(null, viewModel) {} }) {
            assertTrue(shows("800.00 KZT") || shows("800,00 KZT"))
            type("USD", field = 2)
            assertTrue(shows("10.00 USD") || shows("10,00 USD"))
        }
    }

    @Test
    fun theCardSaysWhereTheMoneyIs() {
        val all = goalOf("Everything")
        val chosen = goalOf("Flat", GoalMoney(listOf(1), listOf(1)))
        val gone = goalOf("Lost", GoalMoney(listOf(9), emptyList()))
        inFormScene({ GoalSources(all, snapshot()) }) { assertTrue(shows("All wallets and assets in KZT")) }
        inFormScene({ GoalSources(chosen, snapshot()) }) { assertTrue(shows("Card, Deposit")) }
        inFormScene({ GoalSources(gone, snapshot()) }) { assertTrue(shows("Choose others")) }
    }
}
