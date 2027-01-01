package app.ledgera.profiles

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import app.ledgera.ui.Expanding
import app.ledgera.ui.LedgerTextField
import app.ledgera.localization.inputText
import app.ledgera.ui.AmountKeyboard
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.settings.AccountStage
import app.ledgera.settings.BaseCurrencyFields
import app.ledgera.ui.CheckRow
import app.ledgera.settings.ChoiceRow
import app.ledgera.settings.InitialSetupInput
import app.ledgera.settings.InitialSetupValidation
import app.ledgera.settings.LedgerSetupFields
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.ui.OutlinedButton
import app.ledgera.ui.PasswordField
import app.ledgera.validation.MoneyValidation

private enum class Beginning(val title: String, val description: String) {
    Empty("Empty profile", "One wallet with the balance you enter."),
    Carried("Carry over wallets", "Wallets of the open profile with the balances they have now."),
    Backup("From a backup", "A whole ledger from its copy, next to the open one."),
    Joined("Join a sync group", "A ledger from another device, with everything it has."),
}

@Composable
internal fun NewProfileDialog(
    state: ProfilesUiState,
    viewModel: ProfilesViewModel,
    suggestedCurrency: String?,
    pickBackup: (onChosen: (path: String) -> Unit) -> Unit,
) {
    val localization = LocalAppLocalization.current
    var name by remember { mutableStateOf("") }
    var colour by remember { mutableStateOf(viewModel.freeColour()) }
    var beginning by remember { mutableStateOf(Beginning.Empty) }
    var currency by remember { mutableStateOf(InitialSetupValidation.defaultCurrency(suggestedCurrency)) }
    var walletName by remember { mutableStateOf(localization.text("Main Wallet")) }
    var balance by remember { mutableStateOf("") }
    val carried = remember { CarriedForm() }
    var secret by remember { mutableStateOf("") }
    val account = remember { viewModel.account }
    val signedIn = account?.signedIn == true
    var cloud by remember { mutableStateOf(account?.state?.value?.stage == AccountStage.SIGNED_IN) }
    var throughCloud by remember { mutableStateOf(cloud) }
    var address by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    val quickCurrencies = remember(suggestedCurrency) { InitialSetupValidation.quickCurrencies(suggestedCurrency) }

    LaunchedEffect(state.offers) { state.offers?.let(carried::fill) }
    LaunchedEffect(currency) { viewModel.chooseBaseCurrency(currency) }

    val locked = beginning == Beginning.Backup && state.backup?.needsSecret == true
    val submit = {
        when {
            state.busy -> Unit
            locked -> viewModel.openBackup(secret)
            else -> {
                val basics = ProfileBasics(name, colour, cloud)
                when (beginning) {
                    Beginning.Empty -> viewModel.createEmpty(basics, InitialSetupInput(currency, walletName, balance))
                    Beginning.Carried -> viewModel.createCarried(basics, carried.content(currency, state), carried.archiveOpen)
                    Beginning.Backup -> viewModel.createFromBackup(basics)
                    Beginning.Joined ->
                        if (throughCloud) viewModel.joinCloud(basics, code) else viewModel.joinNetwork(basics, address, code)
                }
            }
        }
    }
    ProfileForm(
        title = "New profile",
        name = name,
        onNameChange = { name = it },
        colour = colour,
        onColourChange = { colour = it },
        state = state,
        action = when {
            locked -> if (state.busy) "Checking…" else "Open the copy"
            state.busy && beginning == Beginning.Joined -> "Joining…"
            state.busy -> "Creating the profile…"
            else -> "Create and open"
        },
        onSubmit = submit,
        onCancel = viewModel::closeDialog,
        input = listOf(beginning, currency, walletName, balance, secret, address, code, cloud, throughCloud),
    ) {
        Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            Beginning.entries.forEach { ChoiceRow(it.title, it.description, beginning == it) { beginning = it } }
        }
        HorizontalDivider()
        when (beginning) {
            Beginning.Empty -> LedgerSetupFields(
                quickCurrencies = quickCurrencies,
                currency = currency,
                onCurrencyChange = { currency = it },
                walletName = walletName,
                onWalletNameChange = { walletName = it },
                balance = balance,
                onBalanceChange = { balance = it },
                showErrors = state.error != null,
            )
            Beginning.Carried -> {
                BaseCurrencyFields(quickCurrencies, currency, { currency = it }, showErrors = state.error != null)
                CarriedFields(carried, state, canArchive = !viewModel.host.state.value.current.isArchived)
            }
            Beginning.Backup -> {
                OutlinedButton(onClick = { pickBackup(viewModel::chooseBackup) }, enabled = !state.busy) {
                    LText("Choose a backup file")
                }
                state.backup?.let { backup ->
                    Text(backup.fileName, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    backup.rows?.let { Hint("Rows in the copy: $it") }
                }
                if (locked) {
                    Hint("Enter its password, or the recovery key the ledger had when the copy was made.")
                    PasswordField("Password or recovery key", secret, readOnly = state.busy) { secret = it }
                }
                Hint("The copy gets its own profile, apart from the ledger it was made of. The open profile does not change.")
            }
            Beginning.Joined -> {
                if (signedIn) {
                    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                        ChoiceRow("Through the cloud", "The other device is signed in to the same account.", throughCloud) {
                            throughCloud = true
                        }
                        ChoiceRow("On the local network", "Both devices are on one network.", !throughCloud) { throughCloud = false }
                    }
                }
                Hint(
                    if (throughCloud) {
                        "On the other device open the profile, choose Add a device in the Account card and enter the code here."
                    } else {
                        "On the other device open the profile, choose Add a device in the Sync card and enter its address and the code here."
                    },
                )
                if (!throughCloud) {
                    LedgerTextField(
                        address, { address = it }, Modifier.fillMaxWidth(),
                        label = { LText("Device address") }, singleLine = true, enabled = !state.busy,
                    )
                }
                LedgerTextField(
                    code, { code = it.uppercase() }, Modifier.fillMaxWidth(),
                    label = { LText("Pairing code") }, singleLine = true, enabled = !state.busy,
                )
                state.elsewhere?.let { here ->
                    Hint("It is the profile \"${here.shownName()}\"")
                    OutlinedButton(onClick = viewModel::openElsewhere, enabled = !state.busy) {
                        LText(if (here.isArchived) "Return it from the archive and open" else "Open that profile")
                    }
                }
                Hint("The base currency comes with the ledger.")
            }
        }
        if (signedIn && !(beginning == Beginning.Joined && throughCloud)) {
            HorizontalDivider()
            CheckRow("Sync this profile through the cloud", cloud) { cloud = it }
        }
    }
}

/** What the person typed about the wallets to carry over. */
private class CarriedForm {
    val chosen = mutableStateMapOf<Long, Boolean>()
    val balances = mutableStateMapOf<Long, String>()
    /** By currency: so many units of the base currency, so many of this one. */
    val rates = mutableStateMapOf<String, Pair<String, String>>()
    var tags by mutableStateOf(true)
    var archiveOpen by mutableStateOf(false)

    fun fill(offers: List<WalletOffer>) = offers.forEach { offer ->
        chosen[offer.id] = true
        balances[offer.id] = when {
            offer.balance == null -> ""
            offer.balance.isNegative -> "0"
            else -> offer.balance.inputText()
        }
    }

    fun rate(currency: String) = rates[currency] ?: ("1" to "")

    /** The rates the chosen wallets need and the open ledger does not have. */
    fun asked(state: ProfilesUiState): List<String> =
        state.rates?.ask(state.offers.orEmpty().filter { chosen[it.id] == true }.map { it.currency }).orEmpty()

    fun content(currency: String, state: ProfilesUiState) = ProfileContent.Carried(
        baseCurrency = currency,
        wallets = state.offers.orEmpty().filter { chosen[it.id] == true }.map { CarriedWallet(it.id, balances[it.id].orEmpty()) },
        rates = asked(state).map { CarriedRate(it, rate(it).first, rate(it).second) },
        tags = tags,
    )
}

@Composable
private fun CarriedFields(form: CarriedForm, state: ProfilesUiState, canArchive: Boolean) {
    val showErrors = state.error != null
    LText("Wallets", style = MaterialTheme.typography.labelLarge)
    state.offers.orEmpty().forEach { offer -> OfferRow(offer, form, showErrors) }
    val asked = form.asked(state)
    if (asked.isNotEmpty()) {
        LText("Rate", style = MaterialTheme.typography.labelLarge)
        Hint("Enter the current rate: the open profile does not have it.")
        asked.forEach { currency ->
            val (base, other) = form.rate(currency)
            Row(
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RateField(base, state.rates!!.baseCurrency, showErrors, Modifier.weight(1f)) { form.rates[currency] = it to other }
                Text("=")
                RateField(other, currency, showErrors, Modifier.weight(1f)) { form.rates[currency] = base to it }
            }
        }
    }
    CheckRow("Carry over the tags too", form.tags) { form.tags = it }
    if (canArchive) CheckRow("Move the open profile to the archive", form.archiveOpen) { form.archiveOpen = it }
    Hint("Entries, debts and auto payments stay in the open profile. It does not change.")
}

@Composable
private fun OfferRow(offer: WalletOffer, form: CarriedForm, showErrors: Boolean) {
    val chosen = form.chosen[offer.id] == true
    val phone = LocalPhoneLayout.current
    Column {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(
                chosen,
                { form.chosen[offer.id] = it },
                Modifier.semantics { contentDescription = offer.name },
            )
            Text(offer.name, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!phone) BalanceField(offer, form, showErrors, Modifier.width(190.dp))
        }
        // Next to it the name would be cut off.
        Expanding(phone && chosen) { BalanceField(offer, form, showErrors, Modifier.fillMaxWidth().padding(top = LedgeraSpacing.xs)) }
        Expanding(chosen && (offer.balance == null || offer.balance.isNegative || offer.approximate)) {
            Box(Modifier.padding(top = LedgeraSpacing.xs)) {
                when {
                    offer.balance == null -> Hint("A rate is missing, so the balance is not known. Enter it", warning = true)
                    offer.balance.isNegative -> Hint(
                        "The balance is below zero (${offer.balance.regionAmount()} ${offer.currency}). Enter this debt by hand in the new profile",
                        warning = true,
                    )
                    else -> Hint("≈ Has entries in other currencies, counted at the current rates")
                }
            }
        }
    }
}

@Composable
private fun BalanceField(offer: WalletOffer, form: CarriedForm, showErrors: Boolean, modifier: Modifier) {
    val chosen = form.chosen[offer.id] == true
    val balance = form.balances[offer.id].orEmpty()
    LedgerTextField(
        value = balance,
        onValueChange = { form.balances[offer.id] = it },
        enabled = chosen,
        label = { LText("Balance") },
        keyboardOptions = AmountKeyboard,
        suffix = { Text(offer.currency) },
        singleLine = true,
        modifier = modifier,
        isError = showErrors && chosen && !MoneyValidation.isNonNegativeMoneyAmount(balance),
    )
}

@Composable
private fun RateField(value: String, currency: String, showErrors: Boolean, modifier: Modifier, onChange: (String) -> Unit) =
    LedgerTextField(
        value = value,
        onValueChange = onChange,
        suffix = { Text(currency) },
        keyboardOptions = AmountKeyboard,
        singleLine = true,
        modifier = modifier,
        isError = showErrors && (MoneyValidation.parseFiniteDecimal(value) ?: 0.0) <= 0.0,
    )

@Composable
private fun Hint(text: String, warning: Boolean = false) = LText(
    text,
    style = MaterialTheme.typography.bodySmall,
    color = if (warning) Ledgera.colors.warning else Ledgera.colors.muted,
)
