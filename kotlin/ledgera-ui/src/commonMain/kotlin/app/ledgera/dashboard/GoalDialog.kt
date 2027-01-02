package app.ledgera.dashboard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.inputText
import app.ledgera.localization.regionAmount
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardGoal
import app.ledgera.model.DashboardSnapshot
import app.ledgera.model.GoalAmount
import app.ledgera.model.GoalMoney
import app.ledgera.model.GoalRequest
import app.ledgera.model.WalletOption
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.AmountKeyboard
import app.ledgera.ui.Caption
import app.ledgera.ui.ChangedElsewhereNotice
import app.ledgera.ui.FormDialog
import app.ledgera.ui.FormField
import app.ledgera.ui.FormProblem
import app.ledgera.ui.FormRefusal
import app.ledgera.ui.LedgerDateField
import app.ledgera.ui.LedgerTextField
import app.ledgera.ui.WalletBadge
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.openFormProperties
import app.ledgera.ui.ratedAmount
import app.ledgera.ui.rememberOpenForm
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation

/** Where the money of the goal is, under its amount: a figure alone does not say what was counted. */
@Composable
internal fun GoalSources(goal: DashboardGoal, snapshot: DashboardSnapshot) {
    val money = goal.money
    if (money == null) {
        Caption("All wallets and assets in ${goal.currency}")
        return
    }
    val names = snapshot.wallets.filter { it.id in money.walletIds }.map { it.name.systemDisplayName() } +
        snapshot.assets.filter { it.isActive && it.id in money.assetIds }.map { it.name }
    if (names.isEmpty()) Caption(MONEY_GONE)
    else Text(names.joinToString(", "), color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
}

private const val MONEY_GONE = "The wallets and assets chosen for this goal are gone. Choose others."

private data class GoalDraft(
    val title: String,
    val target: String,
    val currency: String,
    val date: String,
    val walletIds: Set<Long> = emptySet(),
    val assetIds: Set<Long> = emptySet(),
) {
    /** Nothing marked means that nothing was chosen. */
    val marked get() = GoalMoney(walletIds.sorted(), assetIds.sorted()).takeIf { walletIds.isNotEmpty() || assetIds.isNotEmpty() }

    /**
     * What goes into the goal the form was opened as [before] from. The form shows no wallet that is gone, so
     * marks nobody changed stay as they are in [goal]: saving a new title must not make it count all the money.
     */
    fun money(goal: DashboardGoal?, before: GoalDraft?): GoalMoney? = if (marked == before?.marked) goal?.money else marked
}

private val goalFields = arrayOf(
    FormField<GoalDraft>({ it.title }, { into, from -> into.copy(title = from.title) }),
    // An amount belongs to its currency.
    FormField({ it.target to it.currency }, { into, from -> into.copy(target = from.target, currency = from.currency) }),
    FormField({ it.date }, { into, from -> into.copy(date = from.date) }),
    FormField({ it.walletIds }, { into, from -> into.copy(walletIds = from.walletIds) }),
    FormField({ it.assetIds }, { into, from -> into.copy(assetIds = from.assetIds) }),
)

private val GoalDraftSaver = listSaver<GoalDraft, String>(
    save = { listOf(it.title, it.target, it.currency, it.date, it.walletIds.joinToString(","), it.assetIds.joinToString(",")) },
    restore = { GoalDraft(it[0], it[1], it[2], it[3], keptIds(it[4]), keptIds(it[5])) },
)

private fun keptIds(text: String): Set<Long> = text.split(',').mapNotNullTo(mutableSetOf()) { it.toLongOrNull() }

/** Only what the form can show stays marked: a deleted wallet could not be unmarked. */
private fun DashboardGoal.toDraft(wallets: List<WalletOption>, assets: List<DashboardAsset>) = GoalDraft(
    title = title,
    target = targetAmount.inputText(),
    currency = currency,
    date = targetDate.orEmpty(),
    walletIds = wallets.map { it.id }.filterTo(mutableSetOf()) { it in money?.walletIds.orEmpty() },
    assetIds = assets.map { it.id }.filterTo(mutableSetOf()) { it in money?.assetIds.orEmpty() },
)

/** Creates a goal, or edits [goal]. */
@Composable
internal fun GoalDialog(goal: DashboardGoal?, viewModel: DashboardViewModel, close: () -> Unit) {
    val state by viewModel.state.collectAsState()
    fun cancel() {
        if (!state.saving) close()
    }
    val snapshot = state.snapshot
    val now = goal?.let { opened -> snapshot?.goals?.firstOrNull { it.id == opened.id } ?: opened }
    val wallets = snapshot?.wallets.orEmpty()
    // An asset that was chosen and is inactive now can still be unmarked.
    val assets = snapshot?.assets.orEmpty().filter { it.isActive || it.id in now?.money?.assetIds.orEmpty() }
    val stored = now?.toDraft(wallets, assets)
    val form = rememberOpenForm(
        goal?.id,
        stored ?: GoalDraft("", "", snapshot?.baseCurrency.orEmpty(), ""),
        GoalDraftSaver,
        *goalFields,
    )
    val draft = form.draft
    val money = draft.money(now, stored)
    val initialFocus = rememberInitialFocusRequester()
    val validTarget = MoneyValidation.isPositiveMoneyAmount(draft.target)
    val validCurrency = CurrencyValidation.isValidCurrencyCode(draft.currency)
    val validDate = draft.date.isBlank() || DateValidation.formatGuiDateToYmd(draft.date) != null
    val invalid = draft.title.isBlank() || !validTarget || !validCurrency || !validDate
    val counted by produceState<GoalAmount?>(null, draft.currency, money, snapshot) {
        value = if (validCurrency) viewModel.goalAmount(draft.currency, money) else null
    }
    fun submitGoal() {
        val request = GoalRequest(
            title = draft.title,
            targetAmount = draft.target,
            currency = draft.currency,
            targetDate = DateValidation.formatGuiDateToYmd(draft.date),
            note = now?.note.orEmpty(),
            money = money,
        )
        if (goal == null) viewModel.createGoal(request, close) else viewModel.updateGoal(goal.id, request, close)
    }
    FormDialog(
        onDismissRequest = ::cancel,
        properties = openFormProperties(form.touched),
        title = { LText(if (goal == null) "Create goal" else "Edit goal") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState())
                    .formKeyboardNavigation(::cancel, { if (!invalid) submitGoal() }),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                if (form.changedElsewhere) ChangedElsewhereNotice(form::takeChangedVersion)
                LedgerTextField(draft.title, { form.draft = form.draft.copy(title = it) }, label = { LText("Title") }, singleLine = true, modifier = Modifier.fillMaxWidth().focusOnOpen(initialFocus))
                LedgerTextField(draft.target, { form.draft = form.draft.copy(target = it) }, label = { LText("Target amount") }, keyboardOptions = AmountKeyboard, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerTextField(draft.currency, { form.draft = form.draft.copy(currency = it.uppercase()) }, label = { LText("Currency") }, singleLine = true, modifier = Modifier.fillMaxWidth())
                LedgerDateField(
                    value = draft.date,
                    onValueChange = { form.draft = form.draft.copy(date = it) },
                    label = "Target date",
                    modifier = Modifier.fillMaxWidth(),
                    required = false,
                    allowFuture = true,
                    externalError = if (!validDate) "Date must use the selected regional date format" else null,
                    showErrorOutline = false,
                    showErrorText = false,
                )
                if (draft.title.isBlank()) FormProblem("Title is required")
                if (!validTarget) FormProblem(if (draft.target.isBlank()) "Target amount is required" else "Target amount must be greater than zero")
                if (!validCurrency) FormProblem("Currency must contain 3 letters")
                if (!validDate) FormProblem("Date must use the selected regional date format")
                if (wallets.isNotEmpty() || assets.isNotEmpty()) {
                    GoalMoneyHeading(counted, gone = money != null && draft.marked == null)
                    val otherGoals = snapshot?.goals.orEmpty().filter { it.id != goal?.id && !it.isCompleted }
                    MoneyGroup("Wallets", wallets) { wallet ->
                        MoneyRow(
                            checked = wallet.id in draft.walletIds,
                            onChange = { form.draft = form.draft.copy(walletIds = form.draft.walletIds.with(wallet.id, it)) },
                            name = wallet.name.systemDisplayName(),
                            // A goal in the wallet's own currency counts that amount.
                            amount = wallet.ownBalance?.takeIf { it.currency == draft.currency }?.let { "${it.regionAmount()} ${it.currency}" }
                                ?: ratedAmount(wallet.balance, wallet.missingRates.isNotEmpty()) { "${it.regionAmount()} ${it.currency}" },
                            chosenBy = otherGoals.filter { wallet.id in it.money?.walletIds.orEmpty() },
                            badge = { WalletBadge(wallet, 28.dp) },
                        )
                    }
                    MoneyGroup("Assets", assets) { asset ->
                        MoneyRow(
                            checked = asset.id in draft.assetIds,
                            onChange = { form.draft = form.draft.copy(assetIds = form.draft.assetIds.with(asset.id, it)) },
                            name = asset.name,
                            amount = "${asset.currentValue.regionAmount()} ${asset.currency}",
                            chosenBy = otherGoals.filter { asset.id in it.money?.assetIds.orEmpty() },
                            inactive = !asset.isActive,
                        )
                    }
                }
                FormRefusal(state.formError, draft, viewModel::clearFormError)
            }
        },
        confirmButton = { Button(onClick = ::submitGoal, enabled = !invalid && !state.saving) { LText("Save") } },
        dismissButton = { TextButton(onClick = ::cancel, enabled = !state.saving) { LText("Cancel") } },
    )
}

private fun Set<Long>.with(id: Long, marked: Boolean): Set<Long> = if (marked) this + id else this - id

@Composable
private fun GoalMoneyHeading(counted: GoalAmount?, gone: Boolean) {
    Column {
        LText("Money for this goal", style = MaterialTheme.typography.titleSmall)
        if (gone) Caption(MONEY_GONE)
        else Caption("Mark where it is. With nothing marked, all wallets and assets in the currency of the goal count.")
        if (counted == null) return@Column
        val amount = ratedAmount(counted.amount, counted.missingRates.isNotEmpty()) { "${it.regionAmount()} ${it.currency}" }
        LText("Saved up: $amount", Modifier.padding(top = LedgeraSpacing.sm), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)
        if (counted.missingRates.isNotEmpty()) {
            LText("No rate: ${counted.missingRates.joinToString(", ")}", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun <T> MoneyGroup(title: String, items: List<T>, row: @Composable (T) -> Unit) {
    if (items.isEmpty()) return
    Column {
        LText(title, color = Ledgera.colors.muted, style = MaterialTheme.typography.labelLarge)
        items.forEach { row(it) }
    }
}

@Composable
private fun MoneyRow(
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    name: String,
    amount: String,
    chosenBy: List<DashboardGoal>,
    inactive: Boolean = false,
    badge: (@Composable () -> Unit)? = null,
) {
    Row(
        Modifier.fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .toggleable(checked, role = Role.Checkbox, onValueChange = onChange)
            .heightIn(min = 48.dp)
            .padding(vertical = LedgeraSpacing.xxs),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        Checkbox(checked = checked, onCheckedChange = null)
        badge?.invoke()
        Column(Modifier.weight(1f)) {
            Text(name)
            Text(amount, color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
            if (inactive) Caption("Inactive")
            if (chosenBy.isNotEmpty()) {
                LText(
                    if (chosenBy.size == 1) "Already chosen for \"${chosenBy.single().title}\": both goals will count this money"
                    else "Already chosen for other goals: ${chosenBy.joinToString(", ") { it.title }}. Each will count this money",
                    color = Ledgera.colors.warning,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}
