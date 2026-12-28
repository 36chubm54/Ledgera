package app.ledgera.dashboard

import androidx.compose.foundation.ScrollState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import app.ledgera.bridge.DashboardEngine
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardGoal
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.money
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutCommand
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentLedgerDate
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** Deleting and deactivating an asset, deleting a goal: what the windows say and what they send. */
@OptIn(ExperimentalComposeUiApi::class)
class DeleteAssetTest {
    private val today = DateValidation.formatYmd(currentLedgerDate())

    @Test
    fun theSelectedAssetIsDeletedAfterTheConfirmation() {
        val engine = LedgerWithAssets()
        open(engine) {
            assertTrue(!enabled("Удалить"), "nothing is selected yet")
            click("Брокер")
            click("Удалить")
            assertTrue(shown("Актив «Брокер» больше не будет учитываться"))
            assertTrue(shown("На графике капитала останутся месяцы"))
            assertTrue(shown("Уменьшится прогресс целей: Отпуск, Ремонт"))
            click("Отмена")
            assertEquals(emptyList(), engine.calls)

            click("Удалить")
            click("Удалить")
            assertEquals(listOf("delete 1 $today"), engine.calls)
            assertTrue(!shown("Брокер"))
            assertTrue(!enabled("Удалить"))
        }
    }

    @Test
    fun anAssetMadeByMistakeIsErasedWithItsHistory() {
        val engine = LedgerWithAssets()
        open(engine) {
            click("Брокер")
            click("Удалить")
            click("Удалить и из истории")
            assertTrue(shown("Снимки будут стёрты"))
            assertTrue(!shown("На графике капитала останутся месяцы"), "the date does not matter")
            click("Удалить")
        }
        assertEquals(listOf("erase 1"), engine.calls)
    }

    @Test
    fun aDeactivatedAssetTakesNothingFromGoalsAndHasNoDateToChoose() {
        open(LedgerWithAssets()) {
            click("Старый вклад")
            click("Удалить")
            assertTrue(shown("История снимков останется"))
            assertTrue(!shown("На графике капитала останутся месяцы"))
            assertTrue(!shown("Уменьшится прогресс целей"))
        }
    }

    @Test
    fun deactivatingAsksForTheDayAndActivatingDoesNot() {
        val engine = LedgerWithAssets()
        open(engine) {
            click("Брокер")
            click("Деактивировать")
            assertTrue(shown("Актив «Брокер» не будет учитываться"))
            assertTrue(shown("Уменьшится прогресс целей: Отпуск, Ремонт"))
            assertEquals(emptyList(), engine.calls)
            click("Деактивировать")
            click("Старый вклад")
            click("Активировать")
        }
        assertEquals(listOf("deactivate 1 $today", "activate 2"), engine.calls)
    }

    @Test
    fun theDeleteKeyAsksAboutTheRowSelectedLast() {
        val engine = LedgerWithAssets()
        open(engine) {
            click("Отпуск")
            click("Брокер")
            press(ShortcutCommand.DashboardDelete)
            assertTrue(shown("Удалить актив?"))
            click("Отмена")

            click("Отпуск")
            press(ShortcutCommand.DashboardDelete)
            assertTrue(shown("Цель «Отпуск» будет удалена"))
            assertEquals(emptyList(), engine.calls)
            click("Удалить")
        }
        assertEquals(listOf("delete goal 1"), engine.calls)
    }

    private class Screen(private val scene: ImageComposeScene, private val shortcuts: ShortcutController) {
        private var time = 0L

        private fun nodes(): List<SemanticsNode> {
            repeat(30) { time += 20; scene.render(time * 1_000_000).close() }
            return scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
        }

        private fun texts(node: SemanticsNode) = node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }

        /** The last one: hidden buttons of the goals come first, those of an open window last. */
        private fun target(text: String): SemanticsNode {
            val found = nodes().filter { text in texts(it) }
            return generateSequence(found.last()) { it.parent }
                .first { SemanticsActions.OnClick in it.config }
        }

        fun shown(start: String) = nodes().any { node -> texts(node).any { it.startsWith(start) } }
        fun enabled(text: String) = SemanticsProperties.Disabled !in target(text).config
        fun press(command: ShortcutCommand) = shortcuts.request(command)
        fun click(text: String) {
            target(text).config[SemanticsActions.OnClick].action!!.invoke()
        }

        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
    }

    private fun open(engine: DashboardEngine, use: Screen.() -> Unit) {
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val shortcuts = ShortcutController()
        ImageComposeScene(2400, 2600, Density(2f)).use { scene ->
            scene.setContent {
                CompositionLocalProvider(LocalAppLocalization provides russian()) {
                    LedgeraTheme {
                        ProvideShortcutController(shortcuts) {
                            DashboardScreen(viewModel, ScrollState(0))
                        }
                    }
                }
            }
            Screen(scene, shortcuts).use()
        }
    }

    private class LedgerWithAssets : DashboardEngine {
        val calls = mutableListOf<String>()
        private val gone = mutableSetOf<Long>()
        private val assets = listOf(asset(1, "Брокер", active = true), asset(2, "Старый вклад", active = false))

        private val goals = listOf(
            goal(1, "Отпуск"), goal(2, "Ремонт"),
            goal(3, "Выполненная", completed = true), goal(4, "В долларах", currency = "USD"),
        )

        override suspend fun deleteDashboardAsset(assetId: Long, day: String) {
            calls += "delete $assetId $day"
            gone += assetId
        }

        override suspend fun eraseDashboardAsset(assetId: Long) {
            calls += "erase $assetId"
        }

        override suspend fun deactivateDashboardAsset(assetId: Long, day: String): DashboardAsset {
            calls += "deactivate $assetId $day"
            return assets.first { it.id == assetId }
        }

        override suspend fun activateDashboardAsset(assetId: Long): DashboardAsset {
            calls += "activate $assetId"
            return assets.first { it.id == assetId }
        }

        override suspend fun deleteDashboardGoal(goalId: Long) {
            calls += "delete goal $goalId"
        }

        override suspend fun dashboardSnapshot(): DashboardSnapshot {
            val left = assets.filter { it.id !in gone }
            return DashboardSnapshot(
                baseCurrency = "KZT",
                netWorth = money("0.00"),
                totalAssets = money("0.00"),
                activeAssetCount = left.count { it.isActive }.toLong(),
                totalAssetCount = left.size.toLong(),
                completedGoalCount = 0,
                totalGoalCount = 0,
                capital = emptyList(),
                assetBreakdown = emptyList(),
                assets = left,
                goals = goals,
            )
        }

        private fun goal(id: Long, title: String, currency: String = "KZT", completed: Boolean = false) = DashboardGoal(
            id = id, title = title, targetAmount = money("5000.00", currency), currency = currency, targetDate = null,
            isCompleted = completed, createdAt = "2026-01-01", note = "", currentAmount = money("1000.00", currency),
            assetIds = if (currency == "KZT") listOf(1L) else emptyList(),
        )

        private fun asset(id: Long, name: String, active: Boolean) = DashboardAsset(
            id = id, name = name, category = "bank", currency = "KZT", isActive = active,
            createdAt = "2026-01-01", note = "", currentValue = money("1000.00"), currentSnapshotDate = "2026-02-01",
        )
    }

    private fun russian(): AppLocalization {
        val module = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
            .first { File(it, "src/commonMain").isDirectory }
        val (en, ru, kk) = listOf("en", "ru", "kk").map {
            parseLocalizationCatalog(File(module, "src/commonMain/composeResources/files/i18n/$it.tsv").readBytes())
        }
        return AppLocalization(AppLanguage.RUSSIAN, "KZ", buildLocalizationCatalogs(en, ru, kk))
    }
}
