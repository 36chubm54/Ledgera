package app.ledgera.profiles

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.LaunchSplash

/** The window while the ledger opens, or when it could not be opened: then another profile can be. */
@Composable
fun LedgerSplash(view: LedgerView, profiles: ProfilesViewModel?) {
    val failed = view as? LedgerView.Failed
    LaunchSplash(
        failed = failed != null,
        failure = if (failed?.tooNew == true) {
            "This ledger was written by a newer version of Ledgera. Install the latest version to open it."
        } else {
            "The ledger database could not be opened"
        },
        actions = {
            profiles?.let {
                Spacer(Modifier.height(LedgeraSpacing.xl))
                OtherProfiles(it, Modifier.widthIn(max = LedgeraDialogWidth.form))
            }
        },
    )
}
