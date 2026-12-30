package app.ledgera.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.Money

/** What the totals around it leave out: rates do not sync, so a device can lack one. */
@Composable
internal fun MissingRatesNotice(currencies: List<String>, modifier: Modifier = Modifier) {
    if (currencies.isEmpty()) return
    LText(
        "No rate on this device: ${currencies.joinToString(", ")}. These amounts are not in the totals. Add the rate in Settings, Currencies.",
        modifier,
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodySmall,
    )
}

/**
 * A figure that may lack a rate: a dash when nothing of it could be counted, a mark when only a
 * part was. Never a zero, which would read as an amount.
 */
@Composable
internal fun ratedAmount(amount: Money, incomplete: Boolean, text: (Money) -> String): String = when {
    !incomplete -> text(amount)
    amount.isZero -> "—"
    else -> "${text(amount)} (${LocalAppLocalization.current.text("incomplete")})"
}
