package app.ledgera.ui

import androidx.compose.runtime.Composable
import app.ledgera.dashboard.AssetDialog
import app.ledgera.dashboard.DashboardViewModel
import app.ledgera.dashboard.FakeDashboardEngine
import app.ledgera.dashboard.GoalDialog
import app.ledgera.distribution.DistributionDialog
import app.ledgera.distribution.DistributionDialogHost
import app.ledgera.distribution.DistributionViewModel
import app.ledgera.distribution.FakeDistributionEngine
import app.ledgera.mandatory.AddMandatoryToRecordsDialog
import app.ledgera.mandatory.MandatoryTemplateDialog
import app.ledgera.model.MandatoryAddToRecordsDraft
import app.ledgera.model.MandatoryTemplateDraft
import app.ledgera.model.WalletOption
import app.ledgera.settings.CurrencyRateDialog
import app.ledgera.settings.ExchangeRateCredentialDialog
import app.ledgera.theme.LedgeraDialogWidth
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** Every field of a form is as wide as the form: none ends halfway, beside others that do not. */
class DialogFieldWidthTest {
    private val scope = CoroutineScope(Dispatchers.Unconfined)
    private val dashboard = DashboardViewModel(FakeDashboardEngine(), scope)
    private val wallets = listOf(WalletOption(1, "Kaspi", "KZT"))

    @Test
    fun asset() = fills { AssetDialog(null, dashboard) {} }

    @Test
    fun goal() = fills { GoalDialog(dashboard) {} }

    @Test
    fun distributionItem() = fills {
        DistributionDialogHost(DistributionDialog.NewItem, DistributionViewModel(FakeDistributionEngine(), scope)) {}
    }

    @Test
    fun currencyRate() = fills {
        CurrencyRateDialog("KZT", error = null, submitting = false, onSave = { _, _, _, _, _ -> }, onCancel = {})
    }

    @Test
    fun apiKey() = fills { ExchangeRateCredentialDialog("missing", loading = false, error = null, onSave = {}, onCancel = {}) }

    @Test
    fun mandatoryTemplate() = fills {
        MandatoryTemplateDialog(
            MandatoryTemplateDraft(), wallets, "KZT", emptyList(), engineError = null, submitting = false,
            onDraftChange = {}, onSubmit = {}, onAddToRecords = null, onDelete = null, onCancel = {},
        )
    }

    @Test
    fun mandatoryPayment() = fills {
        AddMandatoryToRecordsDialog(
            MandatoryAddToRecordsDraft(), wallets, engineError = null, submitting = false,
            onDraftChange = {}, onSubmit = {}, onCancel = {},
        )
    }

    private fun fills(dialog: @Composable () -> Unit) = inFormScene(dialog) {
        val widths = fieldWidths()
        assertEquals(1, widths.distinct().size, "$widths")
        assertTrue(widths.first() >= LedgeraDialogWidth.form.value.toInt(), "$widths")
    }
}
