package app.ledgera.settings

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.model.Money
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.model.WalletSettingsItem
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals

/** The edit window shows whether the wallet may go below zero and saves the change. */
@OptIn(ExperimentalComposeUiApi::class)
class WalletAllowNegativeTest {
    private val zero = Money(0, "KZT")
    private val wallet = WalletSettingsItem(
        id = 7, name = "Kaspi", currency = "KZT", initialBalance = zero, balance = zero,
        system = false, allowNegative = false, active = true,
    )

    @Test
    fun theSwitchOfAnExistingWalletIsSaved() {
        val saved = mutableListOf<UpdateWalletProfileRequest>()
        ImageComposeScene(1200, 1200, Density(2f)).use { scene ->
            scene.setContent {
                CompositionLocalProvider(LocalAppLocalization provides russian()) {
                    LedgeraTheme {
                        ProvideShortcutController(ShortcutController()) {
                            WalletProfileDialog(
                                wallet, listOf("#2acbb9"), listOf("wallet", "card"), engineError = null,
                                submitting = false, onSave = { saved += it }, onCancel = {},
                            )
                        }
                    }
                }
            }
            var time = 0L
            fun nodes(): List<SemanticsNode> {
                repeat(30) { time += 20; scene.render(time * 1_000_000) }
                return scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
            }
            fun click(node: SemanticsNode) = node.config[SemanticsActions.OnClick].action!!.invoke()

            val switch = nodes().first { SemanticsProperties.ToggleableState in it.config }
            assertEquals(ToggleableState.Off, switch.config[SemanticsProperties.ToggleableState])
            click(switch)
            nodes()
            val save = nodes().first { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == "Сохранить" } == true }
            click(generateSequence(save) { it.parent }.first { SemanticsActions.OnClick in it.config })
        }
        assertEquals(listOf(true), saved.map { it.allowNegative })
        assertEquals("Kaspi", saved.single().name)
    }

    private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)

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
