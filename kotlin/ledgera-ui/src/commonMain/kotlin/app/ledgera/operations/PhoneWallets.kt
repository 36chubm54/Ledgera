package app.ledgera.operations

import app.ledgera.ui.expanding
import app.ledgera.ui.Expanding
import app.ledgera.ui.shrinkToFit
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.regionAmount
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.Money
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.WalletOption
import app.ledgera.model.sum
import app.ledgera.resources.Res
import app.ledgera.resources.ic_expand
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.EmptyState
import app.ledgera.ui.LedgeraCard
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.SectionCard
import app.ledgera.ui.WalletBadge
import app.ledgera.ui.WalletSparkline
import org.jetbrains.compose.resources.painterResource

/** So few wallets leave the journal on the screen by themselves. */
internal const val PHONE_WALLETS_IN_VIEW = 3

/** What the wallets hold together, without those that have no rate; null when nothing can be added up. */
internal fun walletsTotal(wallets: List<WalletOption>): Money? {
    val counted = wallets.filter { it.missingRates.isEmpty() }.map { it.balance }
    val currency = counted.firstOrNull()?.currency ?: return null
    return if (counted.all { it.currency.equals(currency, ignoreCase = true) }) counted.sum(currency) else null
}

/** Over the wallets of a computer, which are all in view: one wallet is its own total. */
@Composable
internal fun WalletsTotalRow(wallets: List<WalletOption>) {
    val total = walletsTotal(wallets)
    if (wallets.size < 2 || total == null) return
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm, Alignment.End),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LText("Total balance", Modifier.weight(1f), color = Ledgera.colors.muted)
            AmountText(total, MaterialTheme.typography.titleLarge)
        }
        NoRate(wallets.flatMap { it.missingRates }.distinct())
        HorizontalDivider(Modifier.padding(top = LedgeraSpacing.sm))
    }
}

/** The wallets over the journal of a phone: many of them are one total that opens into the list. */
@Composable
internal fun PhoneWalletsCard(
    wallets: List<WalletOption>,
    series: Map<Long, WalletBalanceSeries>,
    open: Boolean,
    /** Until the wallets are read, nobody knows yet that there are none. */
    loading: Boolean,
    onToggle: () -> Unit,
) {
    val total = walletsTotal(wallets)
    if (wallets.size <= PHONE_WALLETS_IN_VIEW || total == null) {
        SectionCard("Wallets", Modifier.fillMaxWidth()) {
            when {
                wallets.isNotEmpty() -> WalletRows(wallets, series)
                !loading -> EmptyState("No wallets found in the selected database")
            }
        }
        return
    }
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column {
            WalletsTotal(wallets, total, open, onToggle)
            Expanding(open) {
                Column(Modifier.padding(start = LedgeraSpacing.card, end = LedgeraSpacing.card, bottom = LedgeraSpacing.card)) {
                    WalletRows(wallets, series)
                }
            }
        }
    }
}

@Composable
private fun WalletsTotal(wallets: List<WalletOption>, total: Money, open: Boolean, onToggle: () -> Unit) {
    val turn by animateFloatAsState(if (open) 180f else 0f, expanding())
    val action = LocalAppLocalization.current.text(if (open) "Hide the wallets" else "Show the wallets")
    Row(
        Modifier.fillMaxWidth().clickable(onClickLabel = action, role = Role.Button, onClick = onToggle).padding(LedgeraSpacing.card),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            LText("Total balance", color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
            AmountText(total, MaterialTheme.typography.headlineSmall)
            NoRate(wallets.flatMap { it.missingRates }.distinct())
            LText("Wallets: ${wallets.size}", color = Ledgera.colors.muted, style = MaterialTheme.typography.bodySmall)
        }
        Icon(painterResource(Res.drawable.ic_expand), contentDescription = null, Modifier.size(24.dp).rotate(turn))
    }
}

@Composable
private fun WalletRows(wallets: List<WalletOption>, series: Map<Long, WalletBalanceSeries>) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
        wallets.forEach { wallet -> WalletRow(wallet, series[wallet.id]) }
        if (LocalTouchHints.current?.sparklineOpened == false && wallets.any { (series[it.id]?.balances?.size ?: 0) > 1 }) {
            LText(
                "Tap a wallet's chart to see how much changed over 30 days. Underlined amounts open their operations.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    }
}

/** The amount under the name: next to it, a phone leaves the name five letters. */
@Composable
private fun WalletRow(wallet: WalletOption, series: WalletBalanceSeries?) {
    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        WalletBadge(wallet, 36.dp)
        Column(Modifier.weight(1f)) {
            Text(
                wallet.name.systemDisplayName(),
                color = Ledgera.colors.muted,
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            WalletAmounts(wallet, MaterialTheme.typography.titleMedium)
        }
        WalletSparkline(series = series)
    }
}

/** The balance; a wallet in another currency shows its own money first and the base currency under it. */
@Composable
internal fun WalletAmounts(wallet: WalletOption, style: TextStyle) {
    val own = wallet.ownBalance
    if (own != null) AmountText(own, style)
    if (wallet.missingRates.isEmpty()) {
        if (own == null) AmountText(wallet.balance, style)
        else AmountText(wallet.balance, MaterialTheme.typography.bodySmall, Ledgera.colors.muted)
    }
    NoRate(wallet.missingRates)
}

@Composable
private fun AmountText(amount: Money, style: TextStyle, color: Color = Color.Unspecified) {
    Text("${amount.regionAmount()} ${amount.currency}", Modifier.shrinkToFit(), color = color, style = style, maxLines = 1, softWrap = false)
}

@Composable
private fun NoRate(currencies: List<String>) {
    if (currencies.isEmpty()) return
    LText("No rate: ${currencies.joinToString(", ")}", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
}
