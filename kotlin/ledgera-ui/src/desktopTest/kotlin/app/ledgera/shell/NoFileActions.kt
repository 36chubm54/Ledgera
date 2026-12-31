package app.ledgera.shell

import app.ledgera.mandatory.MandatoryFileActions
import app.ledgera.operations.OperationsFileActions
import app.ledgera.reports.ReportsFileActions
import app.ledgera.settings.SettingsFileActions
import app.ledgera.ui.SaveTarget

/** File windows that do nothing live here only: in the app each platform has to bring its own. */
internal object NoOperationsFileActions : OperationsFileActions {
    override fun openImportPath(onChosen: (path: String) -> Unit) = Unit
    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = Unit
}

internal object NoMandatoryFileActions : MandatoryFileActions {
    override fun openImportPath(onChosen: (path: String) -> Unit) = Unit
    override fun saveExportPath(onChosen: (SaveTarget) -> Unit) = Unit
}

internal object NoReportsFileActions : ReportsFileActions {
    override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) = Unit
}

internal object NoSettingsFileActions : SettingsFileActions {
    override fun openBackupPath(onChosen: (path: String) -> Unit) = Unit
    override fun saveBackupPath(protectedCopy: Boolean, onChosen: (SaveTarget) -> Unit) = Unit
    override fun saveRecoveryKey(text: String, onResult: (Result<String>) -> Unit) = Unit
    override fun copySecret(text: String) = false
}
