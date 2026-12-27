package app.ledgera.operations

import app.ledgera.model.OperationFilter
import app.ledgera.validation.DateValidation

/** One condition of the journal's filter, as the strip above the journal shows it. */
enum class OperationCondition { Period, Type, Wallet, Category, Tag, NoTransfers, NoMandatory, Template }

/** The conditions in effect. A date still being typed is not one yet. */
fun OperationFilter.conditions(): List<OperationCondition> = buildList {
    val dates = listOfNotNull(startDate, endDate)
    if (dates.isNotEmpty() && dates.all { DateValidation.validateOptionalDmy(it) == null }) {
        add(OperationCondition.Period)
    }
    if (recordType != null) add(OperationCondition.Type)
    if (walletId != null) add(OperationCondition.Wallet)
    if (category != null) add(OperationCondition.Category)
    if (tag != null) add(OperationCondition.Tag)
    if (withoutTransfers) add(OperationCondition.NoTransfers)
    if (withoutMandatory) add(OperationCondition.NoMandatory)
    if (templateDecisionId != null) add(OperationCondition.Template)
}

/** The filter with one condition removed and the others kept. */
fun OperationFilter.without(condition: OperationCondition): OperationFilter = when (condition) {
    OperationCondition.Period -> copy(startDate = null, endDate = null)
    OperationCondition.Type -> copy(recordType = null)
    OperationCondition.Wallet -> copy(walletId = null)
    OperationCondition.Category -> copy(category = null)
    OperationCondition.Tag -> copy(tag = null, tagAnyCase = false)
    OperationCondition.NoTransfers -> withTransfers(true)
    OperationCondition.NoMandatory -> copy(withoutMandatory = false)
    OperationCondition.Template -> copy(templateDecisionId = null)
}

/** Without transfers the journal lists what Analytics counts, old records of that category included. */
fun OperationFilter.withTransfers(shown: Boolean): OperationFilter =
    copy(withoutTransfers = !shown, withoutTransferCategory = !shown)
