package app.ledgera.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.use
import app.ledgera.model.WalletOption
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.rememberShortcutController
import app.ledgera.theme.LocalPhoneLayout
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class WalletSelectorTest {
    private val few = listOf(WalletOption(1, "Cash", "KZT"), WalletOption(2, "Card", "USD"))
    private val many = few + (3L..8L).map { WalletOption(it, "Deposit $it", "EUR") }
    private var chosen by mutableStateOf<Long?>(1)

    @Test
    fun aWalletIsFoundByNameOrCurrency() {
        val names = { query: String -> walletsMatching(many, query) { it.name }.map { it.id } }
        assertEquals(many.map { it.id }, names("  "))
        assertEquals(listOf(2L), names(" car"))
        assertEquals(listOf(2L), names("usd"))
        assertEquals(emptyList(), names("gold"))
    }

    @Test
    fun aPhoneChoosesFromTheSheet() = choosesAnother(phone = true)

    @Test
    fun theDesktopChoosesFromTheMenu() = choosesAnother(phone = false)

    private fun choosesAnother(phone: Boolean) = field(few, phone) {
        assertFalse(has("Search"))
        click("Wallet: Cash · KZT")
        click("Card")
        assertEquals(2, chosen)
        assertTrue(has("Wallet: Card · USD"))
        assertFalse(has("Deposit 3"))
    }

    @Test
    fun cancelKeepsTheWallet() = field(few, phone = true) {
        click("Wallet: Cash · KZT")
        click("Cancel")
        assertEquals(1, chosen)
        assertFalse(has("Cancel"))
    }

    @Test
    fun aFilterReturnsToAllWallets() = field(few, phone = true, all = true) {
        click("Wallet: Cash · KZT")
        click("All wallets")
        assertEquals(null, chosen)
        assertTrue(has("Wallet: All wallets"))
    }

    @Test
    fun aFormHasNoAllWallets() = field(few, phone = true) {
        click("Wallet: Cash · KZT")
        assertFalse(has("All wallets"))
    }

    @Test
    fun theSearchLeavesTheMatchingWallets() = field(many, phone = true) {
        click("Wallet: Cash · KZT")
        type("deposit 5")
        assertTrue(has("Deposit 5"))
        assertFalse(has("Deposit 6"))
        type("gold")
        assertTrue(has("Nothing found"))
    }

    private class Page(val scene: ImageComposeScene) {
        private var nanos = 0L

        fun settle() = repeat(60) {
            nanos += 16_000_000
            scene.render(nanos)
        }

        private fun nodes() = scene.semanticsOwners.flatMap { all(it.rootSemanticsNode) }
        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
        private fun SemanticsNode.says(label: String) =
            config.getOrNull(SemanticsProperties.Text)?.any { it.text == label } == true ||
                config.getOrNull(SemanticsProperties.ContentDescription)?.contains(label) == true

        fun has(label: String) = nodes().any { it.says(label) }

        fun click(label: String) {
            nodes().first { it.says(label) && SemanticsActions.OnClick in it.config }
                .config[SemanticsActions.OnClick].action!!.invoke()
            settle()
        }

        fun type(text: String) {
            nodes().first { SemanticsActions.SetText in it.config }
                .config[SemanticsActions.SetText].action!!.invoke(AnnotatedString(text))
            settle()
        }
    }

    private fun field(wallets: List<WalletOption>, phone: Boolean, all: Boolean = false, check: Page.() -> Unit) =
        ImageComposeScene(400, 900) {
            CompositionLocalProvider(LocalPhoneLayout provides phone) {
                ProvideShortcutController(rememberShortcutController()) {
                    WalletSelector(wallets, chosen, { chosen = it.id }, onAll = { chosen = null }.takeIf { all })
                }
            }
        }.use { scene -> Page(scene).apply { settle() }.check() }
}
