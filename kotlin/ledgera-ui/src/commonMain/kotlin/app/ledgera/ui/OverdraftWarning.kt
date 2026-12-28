package app.ledgera.ui

import androidx.compose.runtime.Composable
import app.ledgera.localization.LText
import app.ledgera.localization.regionAmount
import app.ledgera.localization.systemDisplayName
import app.ledgera.model.WalletOverdraft
import app.ledgera.theme.Ledgera

/** Names the wallets a deletion leaves below zero, with their balances. */
@Composable
fun OverdraftWarning(overdrafts: List<WalletOverdraft>) {
    overdrafts.forEach { overdraft ->
        val amount = "${overdraft.balanceAfter.regionAmount()} ${overdraft.balanceAfter.currency}"
        LText(
            "Wallet \"${overdraft.walletName.systemDisplayName()}\" will go below zero: $amount",
            color = Ledgera.colors.warning,
        )
    }
}
