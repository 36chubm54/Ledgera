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
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.money
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** An asset is deleted from the Assets card only after the confirmation. */
@OptIn(ExperimentalComposeUiApi::class)
class DeleteAssetTest {
    @Test
    fun theSelectedAssetIsDeletedAfterTheConfirmation() {
        val engine = LedgerWithAssets()
        open(engine) {
            assertTrue(!enabled("Удалить"), "nothing is selected yet")
            click("Брокер")
            click("Удалить")
            assertTrue(shown("Актив «Брокер» больше не будет учитываться"))
            assertTrue(shown("История снимков останется"))
            assertEquals(emptyList(), engine.deleted)

            click("Отмена")
            assertEquals(emptyList(), engine.deleted)

            click("Удалить")
            click("Удалить", last = true)
            assertEquals(listOf(1L), engine.deleted)
            assertTrue(!shown("Брокер"))
            assertTrue(!enabled("Удалить"))
        }
    }

    @Test
    fun aDeactivatedAssetIsNotPromisedAPlaceInTheChart() {
        open(LedgerWithAssets()) {
            click("Старый вклад")
            click("Удалить")
            assertTrue(shown("Актив «Старый вклад» больше не будет учитываться"))
            assertTrue(!shown("История снимков останется"))
        }
    }

    private class Screen(private val scene: ImageComposeScene) {
        private var time = 0L

        private fun nodes(): List<SemanticsNode> {
            repeat(30) { time += 20; scene.render(time * 1_000_000) }
            return scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
        }

        private fun texts(node: SemanticsNode) = node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }

        private fun target(text: String, last: Boolean): SemanticsNode {
            val found = nodes().filter { text in texts(it) }
            return generateSequence(if (last) found.last() else found.first()) { it.parent }
                .first { SemanticsActions.OnClick in it.config }
        }

        fun shown(start: String) = nodes().any { node -> texts(node).any { it.startsWith(start) } }
        fun enabled(text: String) = SemanticsProperties.Disabled !in target(text, last = false).config
        fun click(text: String, last: Boolean = false) {
            target(text, last).config[SemanticsActions.OnClick].action!!.invoke()
        }

        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
    }

    private fun open(engine: DashboardEngine, use: Screen.() -> Unit) {
        val viewModel = DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        ImageComposeScene(2400, 2600, Density(2f)).use { scene ->
            scene.setContent {
                CompositionLocalProvider(LocalAppLocalization provides russian()) {
                    LedgeraTheme {
                        ProvideShortcutController(ShortcutController()) {
                            DashboardScreen(viewModel, ScrollState(0))
                        }
                    }
                }
            }
            Screen(scene).use()
        }
    }

    private class LedgerWithAssets : DashboardEngine {
        val deleted = mutableListOf<Long>()
        private val assets = listOf(asset(1, "Брокер", active = true), asset(2, "Старый вклад", active = false))

        override suspend fun deleteDashboardAsset(assetId: Long) {
            deleted += assetId
        }

        override suspend fun dashboardSnapshot(): DashboardSnapshot {
            val left = assets.filter { it.id !in deleted }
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
                goals = emptyList(),
            )
        }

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
