package app.ledgera.reports

import app.ledgera.ui.SaveTarget

interface ReportsFileActions {
    /** Asks for the place; without one [onChosen] is not called. On Android the answer comes later. */
    fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit)
}

object NoReportsFileActions : ReportsFileActions {
    override fun saveReportPath(extension: String, onChosen: (SaveTarget) -> Unit) = Unit
}
